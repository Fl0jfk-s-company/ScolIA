//! Routes de la vérification et de la file du matin (socle 12, lot AS6) : file classée, appel à la place de
//! l'intervenant, « prévenir maintenant », alertes (« je prends », traitement), drapeau de vigilance.
//!
//! L'autorité est `ent-db` (`appel.verifier` et `absences.lire` pour la file, `appel.faire_tout`,
//! `assiduite.alerter`, `assiduite.suivre`, `absences.qualifier`). **Aucun contrôle de rôle codé en dur ici** :
//! une référence inexistante, d'un autre établissement ou sans droit donne la même réponse (R-AS35). Aucune route
//! n'envoie quoi que ce soit : « prévenir maintenant » émet un avis du moteur de notifications du socle 8 (U3).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::{
    AlerteAsd, FileDuMatin, PrevenirMaintenant, ResultatALaPlace, ResultatPrevenir, VigilanceAsd,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/assiduite/file-du-matin", get(file_du_matin))
        .route("/assiduite/appels/a-la-place", post(appel_a_la_place))
        .route(
            "/assiduite/eleves/{eleve_id}/prevenir-maintenant",
            post(prevenir_maintenant),
        )
        .route("/assiduite/alertes", get(alertes))
        .route("/assiduite/alertes/{id}/prendre", post(prendre))
        .route("/assiduite/alertes/{id}/traiter", post(traiter))
        .route("/assiduite/vigilances", get(vigilances))
        .route(
            "/assiduite/eleves/{eleve_id}/vigilance",
            post(poser_vigilance),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/vigilance/lever",
            post(lever_vigilance),
        )
        .route(
            "/assiduite/retards",
            get(retards_du_jour).post(billet_entree),
        )
        .route("/assiduite/retards/lot", post(retards_en_lot))
        .route("/assiduite/retards/repetes", get(retards_repetes))
        .route("/assiduite/retards/{id}/annulation", post(annuler_retard))
        .route(
            "/assiduite/eleves/{eleve_id}/dossier-annuel",
            get(dossier_annuel).post(dossier_annuel_ouvrir),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/dossier-annuel/evenements",
            post(dossier_evenement),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/dossier-annuel/referent",
            post(dossier_referent),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/dossier-annuel/cloture",
            post(dossier_cloture),
        )
        .route(
            "/assiduite/dossier-annuel/evenements/{id}/annulation",
            post(dossier_evenement_annuler),
        )
        .route(
            "/moi/eleves/{eleve_id}/dossier-assiduite",
            get(dossier_famille),
        )
        .route(
            "/vs/signalements/{id}/transmission",
            get(transmission_lire).post(transmission_noter),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/jours-injustifies",
            get(jours_injustifies),
        )
        .route("/assiduite/export/bourses", get(export_bourses))
        .route("/assiduite/export/bourses.csv", get(export_bourses_csv))
        .route(
            "/assiduite/appels/{appel_id}/lot-hors-ligne",
            post(appel_lot_hors_ligne),
        )
        .route("/assiduite/conflits-hors-ligne", get(conflits_hors_ligne))
        .route(
            "/assiduite/conflits-hors-ligne/{operation_id}/decision",
            post(conflit_trancher),
        )
        .route("/assiduite/registre", get(registre_appel))
        .route("/assiduite/registre.csv", get(registre_appel_csv))
        .route("/assiduite/exports/traces", get(traces_export))
        .route(
            "/assiduite/classes/absences-periode",
            get(absences_periode_classe),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/absences-periode",
            get(absences_periode),
        )
        .route(
            "/assiduite/eleves/{eleve_id}/export-employeur.csv",
            get(export_employeur_csv),
        )
        .route("/assiduite/statistiques", get(statistiques))
        .route("/assiduite/dispenses", get(dispenses).post(dispense_poser))
        .route(
            "/assiduite/dispenses/{id}/terminer",
            post(dispense_terminer),
        )
        .route("/assiduite/dispenses/famille", get(dispenses_famille))
        .route("/assiduite/dispenses/cibles", get(dispense_cibles))
        .route("/assiduite/dispenses/habitude", get(dispense_habitude))
        .route(
            "/assiduite/demandes-dispense",
            get(demandes_dispense).post(dispense_demander),
        )
        .route(
            "/assiduite/demandes-dispense/{id}/decision",
            post(dispense_decider),
        )
        .route("/assiduite/alertes-suivi", get(alertes_suivi))
        .route(
            "/assiduite/alertes-suivi/recalcul",
            post(alertes_suivi_recalcul),
        )
        .route(
            "/assiduite/alertes-suivi/{id}/traitement",
            post(alerte_suivi_traiter),
        )
        .route(
            "/vs/signalements/{id}/export.csv",
            get(signalement_export_csv),
        )
        .route(
            "/vs/signalements/{id}/export.pdf",
            get(signalement_export_pdf),
        )
        .route("/assiduite/eleves/{eleve_id}/retards", get(retards_eleve))
}

#[derive(Deserialize)]
struct FiltreJour {
    jour: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct ALaPlace {
    creneau_id: Uuid,
    jour: NaiveDate,
    raison_code: String,
}

#[derive(Deserialize)]
struct Raison {
    raison_code: String,
}

#[derive(Deserialize)]
struct Cloture {
    code: String,
}

async fn file_du_matin(
    State(state): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreJour>,
) -> Res<Json<FileDuMatin>> {
    state
        .ent
        .file_du_matin_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            f.jour,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn appel_a_la_place(
    State(state): State<AppState>,
    session: EntSession,
    Json(c): Json<ALaPlace>,
) -> Res<(StatusCode, Json<ResultatALaPlace>)> {
    state
        .ent
        .appel_a_la_place_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            c.creneau_id,
            c.jour,
            &c.raison_code,
        )
        .await
        .map(|r| (StatusCode::OK, Json(r)))
        .map_err(map_db)
}

async fn prevenir_maintenant(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(r): Json<Raison>,
) -> Res<Json<ResultatPrevenir>> {
    state
        .ent
        .prevenir_maintenant_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            PrevenirMaintenant {
                eleve_id,
                raison_code: r.raison_code,
            },
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn alertes(
    State(state): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreJour>,
) -> Res<Json<Vec<AlerteAsd>>> {
    let jour = match f.jour {
        Some(j) => j,
        None => state
            .ent
            .aujourdhui_etablissement(session.etablissement_id)
            .await
            .map_err(map_db)?,
    };
    state
        .ent
        .alertes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            jour,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn prendre(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AlerteAsd>> {
    state
        .ent
        .alerte_prendre_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn traiter(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Cloture>,
) -> Res<Json<AlerteAsd>> {
    state
        .ent
        .alerte_traiter_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &c.code,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn vigilances(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<VigilanceAsd>>> {
    state
        .ent
        .vigilances_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_vigilance(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .vigilance_poser_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn lever_vigilance(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .vigilance_lever_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ── Lot AS7a : retards, billets d'entrée, retards en lot ────────────────────────────────────────────
// `localisation.poser` pour enregistrer (AED, accueil), `appel.verifier` pour lire et annuler.

async fn billet_entree(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<ent_db::assiduite_as7::BilletEntree>,
) -> Res<(StatusCode, Json<ent_db::assiduite_as7::RetardVue>)> {
    st.ent
        .retard_billet_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retards_en_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<ent_db::assiduite_as7::RetardsEnLot>,
) -> Res<(StatusCode, Json<ent_db::assiduite_as7::LotVue>)> {
    st.ent
        .retards_lot_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retards_du_jour(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreJour>,
) -> Res<Json<Vec<ent_db::assiduite_as7::RetardVue>>> {
    st.ent
        .retards_du_jour_for_actor(s.etablissement_id, s.user_id, &s.role, f.jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retards_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::assiduite_as7::RetardVue>>> {
    st.ent
        .retards_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FiltreRepetes {
    seuil: Option<i64>,
    jours: Option<i64>,
}

async fn retards_repetes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRepetes>,
) -> Res<Json<Vec<ent_db::assiduite_as7::EleveRetardsRepetes>>> {
    st.ent
        .retards_repetes_for_actor(s.etablissement_id, s.user_id, &s.role, f.seuil, f.jours)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_retard(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::assiduite_as7::AnnulerRetard>,
) -> Res<Json<ent_db::assiduite_as7::RetardVue>> {
    st.ent
        .retard_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(Json)
        .map_err(map_db)
}

// ── Lot AS9a : dossier annuel d'assiduité et trace de transmission d'un signalement ──────────────────

async fn dossier_annuel(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Option<ent_db::assiduite_as9::DossierVue>>> {
    st.ent
        .dossier_annuel_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_annuel_ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ent_db::assiduite_as9::DossierVue>> {
    st.ent
        .dossier_annuel_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_evenement(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(c): Json<ent_db::assiduite_as9::AjouterEvenement>,
) -> Res<(StatusCode, Json<ent_db::assiduite_as9::EvenementVue>)> {
    st.ent
        .dossier_evenement_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn dossier_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(c): Json<ent_db::assiduite_as9::DesignerReferent>,
) -> Res<Json<ent_db::assiduite_as9::DossierVue>> {
    st.ent
        .dossier_referent_designer_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id, c)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_cloture(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ent_db::assiduite_as9::DossierVue>> {
    st.ent
        .dossier_annuel_clore_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_evenement_annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::assiduite_as9::AnnulerEvenement>,
) -> Res<Json<ent_db::assiduite_as9::EvenementVue>> {
    st.ent
        .dossier_evenement_annuler_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<ent_db::assiduite_as9::DossierFamilleVue>> {
    st.ent
        .dossier_annuel_famille_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn transmission_lire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<ent_db::assiduite_as9::TransmissionVue>>> {
    st.ent
        .signalement_transmission_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn transmission_noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ent_db::assiduite_as9::NoterTransmission>,
) -> Res<(StatusCode, Json<ent_db::assiduite_as9::TransmissionVue>)> {
    st.ent
        .signalement_transmission_noter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

// ── Lot AS9b : alertes de suivi et export d'un signalement ───────────────────────────────────────────
#[derive(Deserialize)]
struct MoisQ {
    mois: Option<NaiveDate>,
    #[serde(default)]
    ouvertes: bool,
}

async fn alertes_suivi(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<MoisQ>,
) -> Res<Json<Vec<ent_db::assiduite_as9b::AlerteSuiviVue>>> {
    let jour = q.mois.unwrap_or_else(|| Utc::now().date_naive());
    st.ent
        .alertes_suivi_for_actor(s.etablissement_id, s.user_id, &s.role, jour, q.ouvertes)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn alertes_suivi_recalcul(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<MoisQ>,
) -> Res<Json<ent_db::assiduite_as9b::BilanRecalcul>> {
    let jour = q.mois.unwrap_or_else(|| Utc::now().date_naive());
    st.ent
        .alertes_suivi_recalculer_for_actor(s.etablissement_id, s.user_id, &s.role, jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn alerte_suivi_traiter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<ent_db::assiduite_as9b::TraiterAlerte>,
) -> Res<StatusCode> {
    st.ent
        .alerte_suivi_traiter_for_actor(s.etablissement_id, s.user_id, &s.role, id, t)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn signalement_export_csv(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let e = st
        .ent
        .signalement_export_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"signalement-{}.csv\"",
                    e.mois.format("%Y-%m")
                ),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        e.csv(),
    ))
}

async fn signalement_export_pdf(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let e = st
        .ent
        .signalement_export_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!(
                    "attachment; filename=\"signalement-{}.pdf\"",
                    e.mois.format("%Y-%m")
                ),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        e.pdf(),
    ))
}

// ── Lot AS11a : décompte en jours pour la retenue de bourse ──────────────────────────────────────────
#[derive(Deserialize)]
struct PeriodeQ {
    annee: Option<String>,
    jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    depassement: bool,
}

async fn jours_injustifies(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
    Query(q): Query<PeriodeQ>,
) -> Res<Json<ent_db::assiduite_as11::JoursInjustifies>> {
    st.ent
        .jours_injustifies_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            eleve_id,
            q.annee,
            q.jusqu_au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export_bourses(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeQ>,
) -> Res<Json<Vec<ent_db::assiduite_as11::JoursInjustifies>>> {
    st.ent
        .export_bourses_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.annee,
            q.jusqu_au,
            q.depassement,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export_bourses_csv(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeQ>,
) -> Res<impl IntoResponse> {
    let l = st
        .ent
        .export_bourses_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.annee,
            q.jusqu_au,
            q.depassement,
        )
        .await
        .map_err(map_db)?;
    st.ent
        .tracer_export_assiduite(
            s.etablissement_id,
            s.user_id,
            "boursiers",
            (None, q.jusqu_au),
            None,
            None,
            l.len(),
        )
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"absences-boursiers.csv\"".to_string(),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        ent_db::assiduite_as11::csv(&l),
    ))
}

// ── Lot AS10 : appel hors ligne (lot d'opérations, conflits) ─────────────────────────────────────────
async fn appel_lot_hors_ligne(
    State(st): State<AppState>,
    s: EntSession,
    Path(appel_id): Path<Uuid>,
    Json(lot): Json<ent_db::assiduite_as10::LotHorsLigne>,
) -> Res<Json<ent_db::assiduite_as10::ReponseLot>> {
    st.ent
        .appel_lot_hors_ligne_for_actor(s.etablissement_id, appel_id, s.user_id, &s.role, lot)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn conflits_hors_ligne(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::assiduite_as10::ConflitVue>>> {
    st.ent
        .appel_conflits_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn conflit_trancher(
    State(st): State<AppState>,
    s: EntSession,
    Path(operation_id): Path<Uuid>,
    Json(t): Json<ent_db::assiduite_as10::TrancherConflit>,
) -> Res<StatusCode> {
    st.ent
        .appel_conflit_trancher_for_actor(s.etablissement_id, s.user_id, &s.role, operation_id, t)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ── Socle 12, lot AS8 : dispenses de présence et demandes de dispense ───────────────────────────────

#[derive(Deserialize)]
struct FiltreDispenses {
    eleve_id: Option<Uuid>,
    actives: Option<bool>,
}

async fn dispenses(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDispenses>,
) -> Res<Json<Vec<ent_db::assiduite_as8::DispenseVue>>> {
    st.ent
        .dispenses_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            f.eleve_id,
            f.actives.unwrap_or(false),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dispenses_famille(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDispenses>,
) -> Res<Json<Vec<ent_db::assiduite_as8::DispenseVue>>> {
    let Some(eleve) = f.eleve_id else {
        return Err(map_db(ent_db::EntDbError::SaisieInvalide(
            "eleve_id obligatoire",
        )));
    };
    st.ent
        .dispenses_famille_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dispense_poser(
    State(st): State<AppState>,
    s: EntSession,
    Json(p): Json<ent_db::assiduite_as8::PoserDispense>,
) -> Res<(StatusCode, Json<ent_db::assiduite_as8::DispenseVue>)> {
    st.ent
        .dispense_poser_for_actor(s.etablissement_id, s.user_id, &s.role, p)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn dispense_terminer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<ent_db::assiduite_as8::TerminerDispense>,
) -> Res<Json<ent_db::assiduite_as8::DispenseVue>> {
    st.ent
        .dispense_terminer_for_actor(s.etablissement_id, s.user_id, &s.role, id, t)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demandes_dispense(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDispenses>,
) -> Res<Json<Vec<ent_db::assiduite_as8::DemandeDispenseVue>>> {
    st.ent
        .demandes_dispense_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dispense_demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<ent_db::assiduite_as8::DemandeDispense>,
) -> Res<(StatusCode, Json<ent_db::assiduite_as8::DemandeDispenseVue>)> {
    st.ent
        .dispense_demander_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn dispense_decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<ent_db::assiduite_as8::DecisionDispense>,
) -> Res<Json<ent_db::assiduite_as8::DemandeDispenseVue>> {
    st.ent
        .dispense_decider_for_actor(s.etablissement_id, s.user_id, &s.role, id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dispense_habitude(State(st): State<AppState>, s: EntSession) -> Res<Json<i64>> {
    st.ent
        .dispense_habitude_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dispense_cibles(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreDispenses>,
) -> Res<Json<Vec<ent_db::assiduite_as8::CibleDispense>>> {
    let Some(eleve) = f.eleve_id else {
        return Err(map_db(ent_db::EntDbError::SaisieInvalide(
            "eleve_id obligatoire",
        )));
    };
    st.ent
        .dispense_cibles_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
        .await
        .map(Json)
        .map_err(map_db)
}

// ── Socle 12, lot AS11b : registre d'appel, absences d'une période, employeur, statistiques ─────────────

#[derive(Deserialize)]
struct PeriodeClasseQ {
    classe: Option<String>,
    du: NaiveDate,
    au: NaiveDate,
}

fn csv_reponse(nom: &'static str, corps: String) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{nom}\""),
            ),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        corps,
    )
}

async fn registre_appel(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeClasseQ>,
) -> Res<Json<Vec<ent_db::assiduite_as11b::LigneRegistre>>> {
    st.ent
        .registre_appel_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.classe.as_deref().unwrap_or(""),
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn registre_appel_csv(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeClasseQ>,
) -> Res<impl IntoResponse> {
    let l = st
        .ent
        .registre_appel_export_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.classe.as_deref().unwrap_or(""),
            q.du,
            q.au,
        )
        .await
        .map_err(map_db)?;
    st.ent
        .tracer_export_assiduite(
            s.etablissement_id,
            s.user_id,
            "registre",
            (Some(q.du), Some(q.au)),
            None,
            q.classe.as_deref(),
            l.len(),
        )
        .await
        .map_err(map_db)?;
    Ok(csv_reponse(
        "registre-appel.csv",
        ent_db::assiduite_as11b::registre_csv(&l),
    ))
}

async fn traces_export(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::assiduite_as11b::TraceExport>>> {
    st.ent
        .traces_export_assiduite_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn absences_periode_classe(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeClasseQ>,
) -> Res<Json<Vec<ent_db::assiduite_as11b::AbsencesPeriode>>> {
    st.ent
        .absences_periode_classe_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            q.classe.as_deref().unwrap_or(""),
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn absences_periode(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
    Query(q): Query<PeriodeClasseQ>,
) -> Res<Json<ent_db::assiduite_as11b::AbsencesPeriode>> {
    st.ent
        .absences_periode_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id, q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn export_employeur_csv(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve_id): Path<Uuid>,
    Query(q): Query<PeriodeClasseQ>,
) -> Res<impl IntoResponse> {
    let (nom, l) = st
        .ent
        .employeur_export_for_actor(s.etablissement_id, s.user_id, &s.role, eleve_id, q.du, q.au)
        .await
        .map_err(map_db)?;
    st.ent
        .tracer_export_assiduite(
            s.etablissement_id,
            s.user_id,
            "employeur",
            (Some(q.du), Some(q.au)),
            Some(eleve_id),
            None,
            l.len(),
        )
        .await
        .map_err(map_db)?;
    Ok(csv_reponse(
        "absences-apprenti.csv",
        ent_db::assiduite_as11b::employeur_csv(&nom, &l),
    ))
}

async fn statistiques(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeClasseQ>,
) -> Res<Json<ent_db::assiduite_as11b::Statistiques>> {
    st.ent
        .statistiques_assiduite_for_actor(s.etablissement_id, s.user_id, &s.role, q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}
