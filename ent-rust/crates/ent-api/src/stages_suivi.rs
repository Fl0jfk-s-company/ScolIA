//! Routes du **suivi pendant le stage** (socle 39). L'autorité est `ent-db` (`stages_suivi.rs`). Trois familles :
//!
//! * référent et établissement : `/stages/suivis`, `/stages/dossiers/{id}/suivi/*`, `…/competences`, `…/evaluation/*` ;
//! * élève et responsables : `/stages/mes-conventions/{id}/alerte` ;
//! * mise à l'abri (référent et direction, lot ST3a) : `/stages/dossiers/{id}/abri*`, `/stages/abri/reglages` ;
//! * **publiques sans session** : `/suivi-stage/{jeton}/*` (lien du tuteur). Le jeton (256 bits, haché en base) tient
//!   lieu d'identité, l'établissement vient de l'adresse, le débit est limité par adresse IP (`anti_abus::regle`).
//!   Toute nouvelle route publique de ce fichier doit rester dans la liste `PUBLIQUES`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::stages::*;
use ent_types::stages_abri::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{base_url_publique, map_db};
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/suivis", get(suivis))
        .route("/stages/periodes/{id}/message-tuteurs", post(message_tuteurs))
        .route("/stages/periodes/{id}/referent", post(affecter_referent))
        .route("/stages/dossiers/{id}/suivi", get(suivi))
        .route("/stages/dossiers/{id}/suivi/lien", post(envoyer_lien))
        .route(
            "/stages/dossiers/{id}/suivi/signalements/{signalement}/traitement",
            post(traiter),
        )
        .route("/stages/dossiers/{id}/competences", get(competences))
        .route("/stages/dossiers/{id}/evaluation/demande", post(demander))
        .route("/stages/dossiers/{id}/evaluation/validation", post(valider))
        .route("/stages/dossiers/{id}/note-proposee", axum::routing::get(note_lire).post(note_proposer))
        .route("/stages/notes-proposees", axum::routing::get(notes_proposees))
        .route("/stages/mes-conventions/{id}/alerte", post(alerter))
        .route("/stages/dossiers/{id}/abri", get(abri).post(abri_declencher))
        .route("/stages/dossiers/{id}/abri/message", post(abri_prevenir))
        .route("/stages/dossiers/{id}/abri/levee", post(abri_lever))
        .route("/stages/abri/reglages", get(abri_reglages).put(abri_regler))
        .route("/suivi-stage/{jeton}", get(lien))
        .route("/suivi-stage/{jeton}/signalements", post(lien_signaler))
        .route("/suivi-stage/{jeton}/evaluation", post(lien_evaluer))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn suivis(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<StageSuiviDto>>> {
    s.ent
        .stages_suivis_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suivi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SuiviStageDto>> {
    s.ent
        .suivi_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn envoyer_lien(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .envoyer_lien_tuteur_for_actor(&acteur(&se), id, &base_url_publique())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, signalement)): Path<(Uuid, Uuid)>,
    Json(b): Json<TraiterSignalementStageBody>,
) -> Res<StatusCode> {
    s.ent
        .traiter_signalement_stage_for_actor(&acteur(&se), id, signalement, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn competences(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ReferentielStageDto>>> {
    s.ent
        .competences_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderEvaluationStageBody>,
) -> Res<StatusCode> {
    s.ent
        .demander_evaluation_stage_for_actor(&acteur(&se), id, b, &base_url_publique())
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EvaluerStageBody>,
) -> Res<StatusCode> {
    s.ent
        .valider_evaluation_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn alerter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignalerStageBody>,
) -> Res<StatusCode> {
    s.ent
        .alerter_mon_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ───────────────────────── Mise à l'abri ─────────────────────────

async fn abri(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AbriStageDto>> {
    s.ent
        .abri_stage_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn abri_declencher(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .declencher_abri_stage_for_actor(&acteur(&se), id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn abri_prevenir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PrevenirOrganismeBody>,
) -> Res<StatusCode> {
    s.ent
        .prevenir_organisme_abri_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn abri_lever(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeverAbriBody>,
) -> Res<StatusCode> {
    s.ent
        .lever_abri_stage_for_actor(&acteur(&se), id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn abri_reglages(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglagesAbriDto>> {
    s.ent
        .reglages_abri_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn abri_regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglagesAbriDto>,
) -> Res<Json<ReglagesAbriDto>> {
    s.ent
        .modifier_reglages_abri_for_actor(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}

// ───────────────────────── Lien du tuteur (public) ─────────────────────────

/// `?e=` : établissement, lu seulement quand l'adresse n'en désigne aucun (labo, démonstration).
#[derive(Deserialize)]
struct Etab {
    e: Option<Uuid>,
}

async fn lien(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
) -> Res<Json<LienTuteurDto>> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_tuteur_lire(etab, &jeton)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lien_signaler(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
    Json(b): Json<SignalerStageBody>,
) -> Res<StatusCode> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_tuteur_signaler(etab, &jeton, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn lien_evaluer(
    State(s): State<AppState>,
    tenant: TenantHote,
    Query(q): Query<Etab>,
    Path(jeton): Path<String>,
    Json(b): Json<EvaluerStageBody>,
) -> Res<StatusCode> {
    let etab = tenant.etablissement_effectif(q.e)?;
    s.ent
        .lien_tuteur_evaluer(etab, &jeton, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, serde::Deserialize)]
struct MessageTuteurs {
    objet: String,
    texte: String,
}

/// STG-232 : le même message à tous les tuteurs d'une période (confirmation à l'écran avant envoi).
async fn message_tuteurs(
    axum::extract::State(s): axum::extract::State<crate::AppState>,
    se: crate::auth::EntSession,
    axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
    axum::Json(m): axum::Json<MessageTuteurs>,
) -> Result<axum::Json<ent_db::stages_message::EnvoiGroupe>, (axum::http::StatusCode, String)> {
    s.ent
        .stages_message_tuteurs_for_actor(&acteur(&se), id, &m.objet, &m.texte)
        .await
        .map(axum::Json)
        .map_err(crate::routes::map_db)
}

#[derive(Debug, serde::Deserialize)]
struct Referent {
    referent_personne_id: uuid::Uuid,
}

/// STG-133 : un référent pour tous les dossiers d'une période qui n'en ont pas.
async fn affecter_referent(
    axum::extract::State(s): axum::extract::State<crate::AppState>,
    se: crate::auth::EntSession,
    axum::extract::Path(id): axum::extract::Path<uuid::Uuid>,
    axum::Json(r): axum::Json<Referent>,
) -> Result<axum::Json<ent_db::stages_alertes::ReferentsAffectes>, (axum::http::StatusCode, String)> {
    s.ent
        .stages_affecter_referent_for_actor(&acteur(&se), id, r.referent_personne_id)
        .await
        .map(axum::Json)
        .map_err(crate::routes::map_db)
}

async fn note_lire(State(st): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Result<Json<Option<f64>>, (StatusCode, String)> {
    st.ent.stage_note_proposee_for_actor(&acteur(&se), id).await.map(Json).map_err(map_db)
}

async fn note_proposer(State(st): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(p): Json<ent_db::stages_note::PropositionNote>) -> Result<StatusCode, (StatusCode, String)> {
    st.ent.stage_note_proposer_for_actor(&acteur(&se), id, p).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn notes_proposees(State(st): State<AppState>, se: EntSession) -> Result<Json<Vec<ent_db::stages_note::NoteStageProposee>>, (StatusCode, String)> {
    st.ent.stage_notes_proposees_for_actor(&acteur(&se)).await.map(Json).map_err(map_db)
}
