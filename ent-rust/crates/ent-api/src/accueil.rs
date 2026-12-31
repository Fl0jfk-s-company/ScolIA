//! Routes du socle 14, lot AC0 « registre des visiteurs » : arrivée, départ, visiteurs présents, relecture du registre.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` vérifie les droits
//! (`accueil.visiteurs`, `accueil.registre`). L'heure de chaque commande est celle du serveur. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::accueil::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::comptes_securite::{reponse_confirmation, ConfirmerAlerteBody};
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/accueil/visites", get(registre).post(arrivee))
        .route("/accueil/visites/presents", get(presents))
        .route("/accueil/visites/csv", get(registre_csv))
        .route(
            "/accueil/eleves/{id}/personnes-autorisees",
            get(personnes_autorisees),
        )
        .route("/accueil/remises", get(remises).post(remettre))
        .route("/accueil/visites/{id}/depart", post(depart))
        .route("/accueil/personnes", get(personnes_connues))
        .route("/accueil/visites/{id}/rattacher", post(rattacher))
        .route("/accueil/rapprochements", get(rapprochements))
        .route("/accueil/rapprochements/{id}/decider", post(decider_rapprochement))
        .route("/accueil/livraisons", get(livraisons).post(recevoir_livraison))
        .route("/accueil/livraisons/{id}/retrait", post(retirer_livraison))
        .route("/accueil/acces-refuses", get(refuses).post(refuser_acces))
        .route("/accueil/acces-refuses/{id}/lever", post(lever_refus))
        .route("/accueil/acces-temporaires", get(temporaires).post(creer_temporaire))
        .route("/accueil/acces-temporaires/{id}/clore", post(clore_temporaire))
        .route("/accueil/posture", get(posture).put(regler_posture))
        .route("/accueil/pilotage", get(pilotage))
        .route("/accueil/appelant", get(appelant))
        .route("/accueil/alerte", get(alerte_ouverte).post(declencher_alerte))
        .route("/accueil/alerte/{id}/lever", post(lever_alerte))
        .route("/accueil/alerte/{id}/confirmer", post(confirmer_alerte))
        .route("/accueil/alerte/presents", get(presents_alerte))
        .route("/accueil/alerte/pointages", post(pointer_alerte))
        .route("/accueil/alerte/signalements", get(dangers).post(signaler_danger))
        .route("/accueil/alerte/signalements/{id}/traiter", post(traiter_danger))
        .route("/accueil/alerte/{id}/decisions", get(decisions).post(noter_decision))
        .route("/accueil/alerte/reglage", get(reglage_alerte).put(regler_alerte))
        .route("/accueil/ppms", get(ppms).post(creer_ppms))
        .route("/accueil/ppms/fichiers", get(ppms_fichiers))
        .route("/accueil/ppms/fichiers/{id}", get(ppms_fichier).delete(ppms_retirer_fichier))
        .route("/accueil/ppms/{id}/fichiers", post(ppms_joindre).layer(axum::extract::DefaultBodyLimit::max(15 * 1024 * 1024)))
        .route("/accueil/ppms/{id}/avertir-familles", post(ppms_avertir))
        .route("/accueil/ppms/version", get(ppms_version).post(ppms_publier))
        .route("/accueil/ppms/version/{id}/lu", post(ppms_lu))
        .route("/accueil/ppms/{id}", axum::routing::put(modifier_ppms).delete(supprimer_ppms))
        .route("/accueil/main-courante", get(mc_jour).post(mc_noter))
        .route("/accueil/main-courante/a-suivre", get(mc_a_suivre))
        .route("/accueil/main-courante/historique", get(mc_historique))
        .route("/accueil/main-courante/reglage", get(mc_reglage).put(mc_regler))
        .route("/accueil/main-courante/csv", get(mc_csv))
        .route("/accueil/main-courante/{id}/qualification", post(mc_qualifier))
        .route("/accueil/main-courante/{id}/faits-etablissement", get(mc_recapitulatif))
        .route("/accueil/main-courante/{id}/correction", post(mc_corriger))
        .route("/accueil/main-courante/{id}/eleves", post(mc_designer))
        .route("/eleves/{id}/faits-accueil", get(faits_eleve))
        .route("/accueil/main-courante/{id}/suite", post(mc_suivre))
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

/// Noms d'adultes : jamais gardés dans un cache de navigateur ou de mandataire.
fn sans_cache<T: serde::Serialize>(j: T) -> axum::response::Response {
    let mut r = axum::response::IntoResponse::into_response(Json(j));
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn arrivee(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<VisiteSaisieDto>,
) -> Res<(StatusCode, Json<VisiteDto>)> {
    let v = s
        .ent
        .enregistrer_visite_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn depart(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<VisiteDepartDto>>,
) -> Res<Json<VisiteDto>> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    Ok(Json(
        s.ent
            .enregistrer_depart_visite_a(
                se.etablissement_id,
                se.user_id,
                &se.role,
                id,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn presents(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let p = s
        .ent
        .visiteurs_presents_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(p))
}

async fn registre(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<axum::response::Response> {
    let (min, max) = (
        NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(NaiveDate::MIN),
        NaiveDate::from_ymd_opt(2100, 12, 31).unwrap_or(NaiveDate::MAX),
    );
    if p.du < min || p.au > max {
        return Err((
            StatusCode::BAD_REQUEST,
            "date hors des bornes raisonnables (2000 à 2100)".into(),
        ));
    }
    let v = s
        .ent
        .lister_visites_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.du,
            p.au,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn registre_csv(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<axum::response::Response> {
    let csv = s
        .ent
        .registre_visites_csv_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.du,
            p.au,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"registre-visiteurs.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}

async fn personnes_autorisees(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let p = s
        .ent
        .personnes_autorisees_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(p))
}

async fn remettre(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RemiseSaisieDto>,
) -> Res<(StatusCode, Json<RemiseDto>)> {
    let r = s
        .ent
        .remettre_eleve_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn remises(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<axum::response::Response> {
    let r = s
        .ent
        .lister_remises_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.du,
            p.au,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn declencher_alerte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AlerteSaisieDto>,
) -> Res<(StatusCode, Json<AlerteDto>)> {
    let a = s
        .ent
        .declencher_alerte_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(a)))
}

/// Facultatif, après l'envoi : l'auteur confirme que c'est bien lui. Rien n'est défait en cas d'échec.
async fn confirmer_alerte(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmerAlerteBody>,
) -> Res<StatusCode> {
    let confirmee = s
        .ent
        .confirmer_alerte_a(se.etablissement_id, se.user_id, &se.role, id, b.confirmation.as_deref(), Utc::now())
        .await
        .map_err(map_db)?;
    reponse_confirmation(confirmee)
}

async fn lever_alerte(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<AlerteDto>> {
    Ok(Json(
        s.ent
            .lever_alerte_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn alerte_ouverte(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let a = s
        .ent
        .alerte_ouverte_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(a))
}

async fn signaler_danger(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DangerSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .signaler_danger_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn dangers(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .dangers_ouverts_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn traiter_danger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .traiter_danger_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or((StatusCode::NOT_FOUND, "signal introuvable".into()))
}

async fn decisions(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let l = s
        .ent
        .decisions_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn noter_decision(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .noter_decision_a(se.etablissement_id, se.user_id, &se.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn reglage_alerte(State(s): State<AppState>, se: EntSession) -> Res<Json<AlerteReglageDto>> {
    Ok(Json(
        s.ent
            .alerte_reglage_a(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_alerte(
    State(s): State<AppState>,
    se: EntSession,
    Json(r): Json<AlerteReglageDto>,
) -> Res<StatusCode> {
    s.ent
        .alerte_regler_a(se.etablissement_id, se.user_id, &se.role, r, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ppms(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .ppms_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l))
}

async fn refuses(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let v = s
        .ent
        .acces_refuses_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn refuser_acces(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AccesRefuseSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .refuser_acces_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn lever_refus(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeveeAccesDto>,
) -> Res<StatusCode> {
    s.ent
        .lever_acces_refuse_a(se.etablissement_id, se.user_id, &se.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn temporaires(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let v = s
        .ent
        .acces_temporaires_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn creer_temporaire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AccesTemporaireSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .creer_acces_temporaire_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn clore_temporaire(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .clore_acces_temporaire_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn posture(State(s): State<AppState>, se: EntSession) -> Res<Json<PostureDto>> {
    s.ent
        .posture_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler_posture(State(s): State<AppState>, se: EntSession, Json(b): Json<PostureDto>) -> Res<StatusCode> {
    s.ent
        .regler_posture_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Numero {
    numero: String,
}

async fn appelant(State(s): State<AppState>, se: EntSession, Query(q): Query<Numero>) -> Res<axum::response::Response> {
    let v = s
        .ent
        .reconnaitre_appelant_a(se.etablissement_id, se.user_id, &se.role, &q.numero, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn pilotage(State(s): State<AppState>, se: EntSession, Query(p): Query<Periode>) -> Res<Json<Vec<PilotageLigneDto>>> {
    s.ent
        .pilotage_accueil_a(se.etablissement_id, se.user_id, &se.role, p.du, p.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_ppms(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PpmsSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .ppms_enregistrer_a(se.etablissement_id, se.user_id, &se.role, None, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn modifier_ppms(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PpmsSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .ppms_enregistrer_a(se.etablissement_id, se.user_id, &se.role, Some(id), &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn supprimer_ppms(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .ppms_supprimer_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or((StatusCode::NOT_FOUND, "élément introuvable".into()))
}

async fn presents_alerte(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let p = s
        .ent
        .presents_alerte_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(p))
}

async fn pointer_alerte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PointageSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .pointer_eleve_alerte_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

// ───────────────────────── Lot AC6 : main courante ─────────────────────────

async fn mc_jour(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let j = s
        .ent
        .main_courante_jour_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(j))
}

async fn mc_noter(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<McSaisieDto>,
) -> Res<(StatusCode, Json<McEntreeDto>)> {
    let e = s
        .ent
        .noter_main_courante_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn mc_corriger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<McSaisieDto>,
) -> Res<(StatusCode, Json<McEntreeDto>)> {
    let e = s
        .ent
        .corriger_main_courante_a(se.etablissement_id, se.user_id, &se.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn mc_suivre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<McSuiteSaisieDto>,
) -> Res<(StatusCode, Json<McEntreeDto>)> {
    let e = s
        .ent
        .suivre_main_courante_a(se.etablissement_id, se.user_id, &se.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn mc_a_suivre(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let e = s
        .ent
        .main_courante_a_suivre_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(e))
}

async fn mc_historique(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<axum::response::Response> {
    let e = s
        .ent
        .main_courante_historique_a(
            se.etablissement_id,
            se.user_id,
            &se.role,
            p.du,
            p.au,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(sans_cache(e))
}

async fn mc_csv(State(s): State<AppState>, se: EntSession, Query(p): Query<Periode>) -> Res<axum::response::Response> {
    let csv = s
        .ent
        .main_courante_csv_a(se.etablissement_id, se.user_id, &se.role, p.du, p.au, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"main-courante.csv\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}

async fn mc_qualifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<McQualificationDto>,
) -> Res<StatusCode> {
    s.ent
        .qualifier_main_courante_a(se.etablissement_id, se.user_id, &se.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mc_recapitulatif(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let r = s
        .ent
        .recapitulatif_main_courante_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(r))
}

async fn mc_reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<McReglageDto>> {
    Ok(Json(
        s.ent
            .main_courante_reglage(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn mc_regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<McReglageDto>,
) -> Res<Json<McReglageDto>> {
    Ok(Json(
        s.ent
            .regler_main_courante_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn personnes_connues(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<RechercheQ>,
) -> Res<axum::response::Response> {
    let v = s
        .ent
        .personnes_connues_a(se.etablissement_id, se.user_id, &se.role, &q.q)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

#[derive(Deserialize)]
struct RechercheQ {
    q: String,
}

async fn rattacher(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RattachementDto>,
) -> Res<StatusCode> {
    s.ent
        .rattacher_visiteur_a(se.etablissement_id, se.user_id, &se.role, id, b.user_id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rapprochements(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let v = s
        .ent
        .rapprochements_a_verifier_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn decider_rapprochement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionRapprochementDto>,
) -> Res<StatusCode> {
    s.ent
        .decider_rapprochement_a(se.etablissement_id, se.user_id, &se.role, id, b.meme_personne, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn livraisons(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let v = s
        .ent
        .livraisons_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn recevoir_livraison(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<LivraisonSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .recevoir_livraison_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retirer_livraison(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetraitLivraisonDto>,
) -> Res<StatusCode> {
    s.ent
        .retirer_livraison_a(se.etablissement_id, se.user_id, &se.role, id, &b.nom, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mc_designer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DesignerEleveDto>,
) -> Res<StatusCode> {
    s.ent
        .designer_eleve_main_courante_a(se.etablissement_id, se.user_id, &se.role, id, b.eleve_id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn faits_eleve(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<axum::response::Response> {
    let v = s
        .ent
        .faits_accueil_eleve_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn ppms_fichiers(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let v = s
        .ent
        .ppms_fichiers_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn ppms_fichier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, mime, octets) = s
        .ent
        .ppms_fichier_contenu_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response_dyn(octets, &nom, &mime)
}

async fn ppms_joindre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PpmsFichierSaisieDto>,
) -> Res<StatusCode> {
    use base64::Engine;
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| (StatusCode::BAD_REQUEST, "contenu_base64 invalide".into()))?;
    s.ent
        .ppms_joindre_a(se.etablissement_id, se.user_id, &se.role, id, &b.nom, &b.mime_type, octets, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn ppms_retirer_fichier(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .ppms_retirer_fichier_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ppms_version(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let v = s
        .ent
        .ppms_version_a(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(v))
}

async fn ppms_publier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PpmsPublicationDto>,
) -> Res<StatusCode> {
    s.ent
        .ppms_publier_version_a(se.etablissement_id, se.user_id, &se.role, &b.note, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn ppms_lu(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .ppms_accuser_lecture_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ppms_avertir(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .ppms_avertir_familles_a(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
