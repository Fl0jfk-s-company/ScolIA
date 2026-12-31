//! Routes HTTP des compléments de la messagerie (socle 16, M2, M3, M4, M6, M9). Aucune règle ici : droits et lecture
//! sont jugés par `ent-db/src/msg_suite_a.rs`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::{
    AttenteRetour, CollegueAjoutable, DelaisBoite, EchangeFamille, EnvoiDiffere, MaRedirection,
    SuiviFil,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/messagerie/etat", get(etat))
        .route("/messagerie/fils/{fil_id}/suivi", get(suivi))
        .route("/messagerie/fils/{fil_id}/collegues", get(collegues))
        .route("/messagerie/fils/{fil_id}/participants", post(ajouter))
        .route(
            "/messagerie/fils/{fil_id}/participants/{participant_id}",
            delete(retirer),
        )
        .route("/messagerie/fils/{fil_id}/passer", post(passer))
        .route("/messagerie/fils/{fil_id}/sensible", put(sensible))
        .route("/messagerie/fils/{fil_id}/clore", post(clore))
        .route("/messagerie/fils/{fil_id}/regle", post(regle))
        .route("/messagerie/fils/{fil_id}/relance", post(relance))
        .route("/messagerie/eleves/{eleve_id}/historique", get(historique))
        .route("/messagerie/envois-differes", get(envois_differes))
        .route("/messagerie/modeles/{id}", delete(retirer_modele))
        .route("/messagerie/boites/{id}/delais", get(delais))
        .route(
            "/messagerie/redirection",
            get(redirection)
                .put(redirection_poser)
                .delete(redirection_annuler),
        )
        .route("/messagerie/retour", get(retour))
}

#[derive(Debug, Serialize)]
struct EtatDto {
    crise: bool,
}

#[derive(Debug, Deserialize)]
struct PersonneBody {
    personne_id: Uuid,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SensibleBody {
    sensible: bool,
}

#[derive(Debug, Serialize)]
struct RelanceDto {
    relances: usize,
}

#[derive(Debug, Deserialize)]
struct RedirectionBody {
    du: NaiveDate,
    au: NaiveDate,
    personne_id: Option<Uuid>,
    boite_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct RetourQuery {
    depuis: NaiveDate,
}

async fn etat(State(s): State<AppState>, session: EntSession) -> Res<Json<EtatDto>> {
    s.ent
        .messagerie_en_crise(session.etablissement_id)
        .await
        .map(|crise| Json(EtatDto { crise }))
        .map_err(map_db)
}

async fn suivi(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
) -> Res<Json<SuiviFil>> {
    s.ent
        .suivi_du_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn collegues(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
) -> Res<Json<Vec<CollegueAjoutable>>> {
    s.ent
        .collegues_ajoutables_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
    Json(b): Json<PersonneBody>,
) -> Res<StatusCode> {
    s.ent
        .ajouter_collegue_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
            b.personne_id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path((fil, participant)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .retirer_participant_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
            participant,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn passer(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
    Json(b): Json<PersonneBody>,
) -> Res<StatusCode> {
    s.ent
        .passer_la_main_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
            b.personne_id,
            b.note.as_deref(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn sensible(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
    Json(b): Json<SensibleBody>,
) -> Res<StatusCode> {
    s.ent
        .marquer_fil_sensible_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
            b.sensible,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn clore(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .clore_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn regle(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .dire_regle_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn relance(
    State(s): State<AppState>,
    session: EntSession,
    Path(fil): Path<Uuid>,
) -> Res<Json<RelanceDto>> {
    s.ent
        .relancer_fil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            fil,
        )
        .await
        .map(|relances| Json(RelanceDto { relances }))
        .map_err(map_db)
}

async fn historique(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<EchangeFamille>>> {
    s.ent
        .historique_familles_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn envois_differes(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<EnvoiDiffere>>> {
    s.ent
        .mes_envois_differes_for_actor(session.etablissement_id, session.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_modele(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_modele_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn delais(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DelaisBoite>> {
    s.ent
        .delais_boite_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn redirection(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Option<MaRedirection>>> {
    s.ent
        .ma_redirection_for_actor(session.etablissement_id, session.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn redirection_poser(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RedirectionBody>,
) -> Res<StatusCode> {
    s.ent
        .poser_redirection_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            b.du,
            b.au,
            b.personne_id,
            b.boite_id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn redirection_annuler(State(s): State<AppState>, session: EntSession) -> Res<StatusCode> {
    s.ent
        .annuler_redirection_for_actor(session.etablissement_id, session.user_id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retour(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<RetourQuery>,
) -> Res<Json<Vec<AttenteRetour>>> {
    s.ent
        .resume_retour_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.depuis,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
