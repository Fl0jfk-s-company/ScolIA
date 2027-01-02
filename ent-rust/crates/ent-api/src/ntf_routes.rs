//! Socle 8, lots N8 et N14 : la personne connectée voit ses avis, les ouvre, accuse réception, sait pourquoi elle les a reçus.
//!
//! Traduction HTTP ↔ `ent-db/src/ntf/acces.rs` ; aucune règle ici. Chaque personne n'agit que sur **ses** avis : une
//! référence inconnue, annulée ou d'un autre compte répond 404 (même réponse). Jamais le contenu d'un message, jamais une
//! adresse ni un numéro : le contenu se lit dans l'ENT, derrière l'authentification. Les routes sans session (page d'attente
//! d'un lien nominatif, R-N71) relèvent d'un lot à part avec revue de sécurité.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::ntf::acces::{AvisRecuVu, PourquoiVu};
use ent_db::ntf::diffusion_db::{DemandeDiffusion, DiffusionRecue, DiffusionVue, RapportEnvoi, SuiviDiffusion};
use ent_db::ntf::preuves::Accuse;
use ent_db::ntf::reglages_nature::NatureVue;
use ent_db::ntf::urgence_db::{
    ApercuUrgence, DemandeUrgence, ModeleVue, MonAlerte, SuiviUrgence, UrgenceVue,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::comptes_securite::{reponse_confirmation, ConfirmerAlerteBody};
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/notifications/avis", get(mes_avis))
        .route("/notifications/avis/{id}/ouvrir", post(ouvrir))
        .route("/notifications/avis/{id}/accuser", post(accuser))
        .route("/notifications/avis/{id}/pourquoi", get(pourquoi))
        .route("/notifications/tout-lu", post(tout_lu))
        .route("/notifications/natures", get(natures))
        .route("/notifications/natures/{code}", put(regler_nature))
        .route(
            "/notifications/briques/{brique}/bascule",
            post(basculer_brique),
        )
        // Urgence et crise (N10) : la direction prépare puis confirme ; chacun accuse réception de ses alertes.
        .route("/notifications/urgence", get(urgence_liste))
        .route("/notifications/urgence/modeles", get(urgence_modeles))
        .route("/notifications/urgence/modeles/{code}", put(urgence_regler_modele))
        .route("/notifications/urgence/preparer", post(urgence_preparer))
        .route("/notifications/urgence/declencher", post(urgence_declencher))
        .route("/notifications/urgence/mes-alertes", get(urgence_mes_alertes))
        .route("/notifications/urgence/{id}/suivi", get(urgence_suivi))
        .route("/notifications/urgence/{id}/accuser", post(urgence_accuser))
        .route("/notifications/urgence/{id}/confirmer", post(urgence_confirmer))
        // Diffusions (N9) : aperçu, confirmation, quatre yeux, annulation, arrêt, suivi, relance ; réception côté destinataire.
        .route("/notifications/diffusions", get(diffusion_liste))
        .route("/notifications/diffusions/apercu", post(diffusion_apercu))
        .route("/notifications/diffusions/recues", get(diffusions_recues))
        .route("/notifications/diffusions/{id}/confirmer", post(diffusion_confirmer))
        .route("/notifications/diffusions/{id}/corriger", post(diffusion_corriger))
        .route("/notifications/diffusions/{id}/valider", post(diffusion_valider))
        .route("/notifications/diffusions/{id}/annuler", post(diffusion_annuler))
        .route("/notifications/diffusions/{id}/arreter", post(diffusion_arreter))
        .route("/notifications/diffusions/{id}/relancer", post(diffusion_relancer))
        .route("/notifications/diffusions/{id}/suivi", get(diffusion_suivi))
        .route("/notifications/diffusions/{id}/lire", post(diffusion_lire))
        .route("/notifications/diffusions/{id}/rapport", get(diffusion_rapport))
        .merge(crate::ntf_pilotage_routes::routes())
}

#[derive(Deserialize)]
struct Limite {
    limite: Option<i64>,
}

async fn mes_avis(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Limite>,
) -> Res<Json<Vec<AvisRecuVu>>> {
    s.ent
        .ntf_mes_avis(se.etablissement_id, se.user_id, q.limite.unwrap_or(50))
        .await
        .map(Json)
        .map_err(map_db)
}

fn introuvable<T>() -> Res<T> {
    Err((StatusCode::NOT_FOUND, "avis introuvable".into()))
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    if s.ent
        .ntf_ouvrir_avis(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        introuvable()
    }
}

async fn accuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    match s
        .ent
        .ntf_accuser(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Accuse::Enregistre | Accuse::Deja => Ok(StatusCode::NO_CONTENT),
        Accuse::Introuvable => introuvable(),
        Accuse::NonDemande => Err((
            StatusCode::CONFLICT,
            "cet avis ne demande pas d'accusé".into(),
        )),
    }
}

async fn pourquoi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PourquoiVu>> {
    match s
        .ent
        .ntf_pourquoi(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Some(p) => Ok(Json(p)),
        None => introuvable(),
    }
}

#[derive(Deserialize, Default)]
struct ToutLuBody {
    eleve_id: Option<Uuid>,
}

#[derive(Serialize)]
struct ToutLuRep {
    nombre: u64,
}

async fn tout_lu(
    State(s): State<AppState>,
    se: EntSession,
    body: Option<Json<ToutLuBody>>,
) -> Res<Json<ToutLuRep>> {
    let eleve = body.and_then(|Json(b)| b.eleve_id);
    s.ent
        .ntf_tout_lu(se.etablissement_id, se.user_id, eleve)
        .await
        .map(|nombre| Json(ToutLuRep { nombre }))
        .map_err(map_db)
}

// ----- Réglage par l'établissement (direction : `notifications.parametrer`) -----------------------------------------------

async fn natures(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<NatureVue>>> {
    s.ent
        .ntf_natures_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ReglerNatureBody {
    via_brique: Option<bool>,
    desactivee: Option<bool>,
}

async fn regler_nature(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ReglerNatureBody>,
) -> Res<Json<NatureVue>> {
    s.ent
        .ntf_regler_nature_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            b.via_brique,
            b.desactivee,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct BasculeBody {
    via_brique: bool,
}

async fn basculer_brique(
    State(s): State<AppState>,
    se: EntSession,
    Path(brique): Path<String>,
    Json(b): Json<BasculeBody>,
) -> Res<Json<Vec<NatureVue>>> {
    s.ent
        .ntf_basculer_brique_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &brique,
            b.via_brique,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ----- Urgence et crise (N10) ------------------------------------------------------------------------------------------
// Droits : `notifications.urgence.declencher` (déclencher, suivre) et `notifications.urgence.modeles.gerer` (modèles) ;
// « mes alertes » et l'accusé de réception n'exigent que la session : chacun n'agit que sur les alertes qu'il a reçues.

async fn urgence_liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<UrgenceVue>>> {
    s.ent
        .ntf_urgence_liste_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn urgence_modeles(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ModeleVue>>> {
    s.ent
        .ntf_urgence_modeles_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ModeleBody {
    texte: String,
    actif: bool,
}

async fn urgence_regler_modele(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ModeleBody>,
) -> Res<Json<ModeleVue>> {
    s.ent
        .ntf_urgence_regler_modele_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            &b.texte,
            b.actif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn urgence_preparer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeUrgence>,
) -> Res<Json<ApercuUrgence>> {
    s.ent
        .ntf_urgence_preparer_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DeclencherBody {
    preparation_id: Uuid,
    /// Mot de passe actuel ou preuve de passkey, facultatif : l'alerte part toujours, avec ou sans.
    #[serde(default)]
    confirmation: Option<String>,
}

async fn urgence_declencher(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeclencherBody>,
) -> Res<Json<UrgenceVue>> {
    let vue = s
        .ent
        .ntf_urgence_declencher_for_actor(se.etablissement_id, se.user_id, &se.role, b.preparation_id)
        .await
        .map_err(map_db)?;
    // L'alerte est partie : la confirmation ne sert plus qu'au journal, elle ne la retarde ni ne la bloque.
    s.ent
        .ntf_urgence_journaliser(se.etablissement_id, se.user_id, &se.role, &vue, b.confirmation.as_deref())
        .await;
    Ok(Json(vue))
}

/// Facultatif, après l'envoi : l'auteur confirme que c'est bien lui. Rien n'est défait en cas d'échec.
async fn urgence_confirmer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmerAlerteBody>,
) -> Res<StatusCode> {
    let confirmee = s
        .ent
        .ntf_urgence_confirmer(se.etablissement_id, se.user_id, &se.role, id, b.confirmation.as_deref(), chrono::Utc::now())
        .await
        .map_err(map_db)?;
    reponse_confirmation(confirmee)
}

async fn urgence_suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SuiviUrgence>> {
    match s
        .ent
        .ntf_urgence_suivi_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?
    {
        Some(v) => Ok(Json(v)),
        None => Err((StatusCode::NOT_FOUND, "alerte introuvable".into())),
    }
}

async fn urgence_mes_alertes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MonAlerte>>> {
    s.ent
        .ntf_urgence_mes_alertes(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize, Default)]
struct AccuserBody {
    canal: Option<String>,
}

async fn urgence_accuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<AccuserBody>>,
) -> Res<StatusCode> {
    let canal = body.and_then(|Json(b)| b.canal).unwrap_or_else(|| "inapp".into());
    match s
        .ent
        .ntf_urgence_accuser(se.etablissement_id, se.user_id, id, &canal)
        .await
        .map_err(map_db)?
    {
        Some(_) => Ok(StatusCode::NO_CONTENT),
        None => Err((StatusCode::NOT_FOUND, "alerte introuvable".into())),
    }
}

// ----- Diffusions (N9) --------------------------------------------------------------------------------------------------
// Droits : `notifications.diffuser` (composer, confirmer, annuler, arrêter, relancer, suivre : ses diffusions) et
// `notifications.diffusion.valider` (quatre yeux, voir toutes les diffusions). « Reçues » et « lire » : la session seule.

async fn diffusion_liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<DiffusionVue>>> {
    s.ent
        .ntf_diffusion_liste_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_apercu(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeDiffusion>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_apercu_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ConfirmerBody {
    /// Empreinte de l'aperçu vu : la confirmation s'applique à cet état exact.
    empreinte: String,
    /// NTF-51 : départ à cette date au lieu des dix minutes ordinaires.
    #[serde(default)]
    programmee_le: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Deserialize)]
struct CorrigerBody {
    texte: String,
}

async fn diffusion_corriger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CorrigerBody>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_corriger_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.texte)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_confirmer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmerBody>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_confirmer_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.empreinte, b.programmee_le)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_valider_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_annuler_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_arreter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_arreter_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_relancer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DiffusionVue>> {
    s.ent
        .ntf_diffusion_relancer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_rapport(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RapportEnvoi>> {
    match s
        .ent
        .ntf_diffusion_rapport_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?
    {
        Some(v) => Ok(Json(v)),
        None => Err((StatusCode::NOT_FOUND, "diffusion introuvable".into())),
    }
}

async fn diffusion_suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SuiviDiffusion>> {
    match s
        .ent
        .ntf_diffusion_suivi_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?
    {
        Some(v) => Ok(Json(v)),
        None => Err((StatusCode::NOT_FOUND, "diffusion introuvable".into())),
    }
}

async fn diffusions_recues(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<DiffusionRecue>>> {
    s.ent
        .ntf_diffusions_recues(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn diffusion_lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    match s
        .ent
        .ntf_diffusion_lire(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Some(_) => Ok(StatusCode::NO_CONTENT),
        None => Err((StatusCode::NOT_FOUND, "diffusion introuvable".into())),
    }
}

#[cfg(test)]
mod tests_contrat_mobile {
    use chrono::TimeZone;
    use ent_db::ntf::diffusion_db::{DiffusionVue, SuiviDiffusion};
    use uuid::Uuid;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/message_a_tous/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}"))).unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_messages_a_tous_identiques_aux_types() {
        let le = chrono::Utc.with_ymd_and_hms(2026, 12, 14, 8, 30, 0).unwrap();
        let d = DiffusionVue {
            id: Uuid::from_u128(1),
            titre: "Car en retard".into(),
            texte: "Le car de 17 h partira à 17 h 30.".into(),
            audience_type: "etablissement".into(),
            audience_ref: None,
            cible: "familles".into(),
            canal_push: true,
            canal_email: true,
            canal_sms: false,
            texte_c0: true,
            statut: "apercu".into(),
            empreinte: "abc123".into(),
            nb_personnes: 240,
            nb_exclus: 2,
            nb_non_joignables: 3,
            nb_sms_segments: 0,
            cout_estime_millimes: 0,
            quatre_yeux: false,
            auteur: Uuid::from_u128(2),
            public_avant: None,
            peut_valider: false,
            valide_par: None,
            apercu_expire_le: le,
            annulable_jusqua: None,
            lancee_le: None,
            terminee_le: None,
            relance_de: None,
            cree_le: le,
            texte_externe: "Le car de 17 h partira à 17 h 30.".into(),
            bloquants: vec![],
            avertissements: vec![],
            remise_simulee: true,
        };
        verifier("liste", "GET /notifications/diffusions", 200, serde_json::to_value(vec![d.clone()]).unwrap());
        verifier("apercu", "POST /notifications/diffusions/apercu", 200, serde_json::to_value(d.clone()).unwrap());
        verifier("confirmer", "POST /notifications/diffusions/{id}/confirmer", 200, serde_json::to_value(d.clone()).unwrap());
        verifier("valider", "POST /notifications/diffusions/{id}/valider", 200, serde_json::to_value(d.clone()).unwrap());
        let suivi = SuiviDiffusion { diffusion: Some(d), transmis: 235, lus: 100, non_lus: 135, exclus: 2, non_joignables: 3, relancable: true };
        verifier("suivi", "GET /notifications/diffusions/{id}/suivi", 200, serde_json::to_value(suivi).unwrap());
        let classe = ent_types::referentiel::ClasseDto {
            id: Uuid::from_u128(5),
            annee_id: Uuid::from_u128(6),
            code: "5B".into(),
            libelle: "5e B".into(),
            niveau: None,
            effectif: 27,
            professeur_principal_id: None,
            professeur_principal_label: None,
        };
        verifier("classes", "GET /referentiel/classes", 200, serde_json::to_value(vec![classe]).unwrap());
    }
}
