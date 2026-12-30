//! Routes des fils de classe et de délégués animés (préfixe `/messagerie/classes`). Aucune règle ici : droits et
//! cloisonnement sont dans `ent-db` (`msg_groupes.rs`).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::{
    ActeurGroupe, ClasseOuvrable, DetailFilGroupe, FilGroupe, MessageGroupe, OuvrirFilGroupe,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/messagerie/classes", get(fils).post(ouvrir))
        .route("/messagerie/classes/ouvrables", get(ouvrables))
        .route("/messagerie/classes/{id}", get(detail))
        .route(
            "/messagerie/classes/{id}/messages",
            get(messages).post(ecrire),
        )
        .route("/messagerie/classes/{id}/lu", post(lu))
        .route("/messagerie/classes/{id}/sourdine", put(sourdine))
        .route("/messagerie/classes/{id}/presence", put(presence))
        .route("/messagerie/classes/{id}/reponses", put(reponses))
        .route("/messagerie/classes/{id}/cloture", post(clore))
        .route("/messagerie/classes/messages/{id}", delete(retirer))
        .route(
            "/messagerie/classes/messages/{id}/signalement",
            post(signaler).delete(classer),
        )
}

fn moi(s: &EntSession) -> ActeurGroupe<'_> {
    ActeurGroupe {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    }
}

#[derive(Deserialize)]
struct Historique {
    avant: Option<Uuid>,
}
#[derive(Deserialize)]
struct Ecrire {
    /// Choisi par le client : un nouvel essai ne double pas le message.
    #[serde(default)]
    id: Option<Uuid>,
    corps: String,
}
#[derive(Deserialize)]
struct Sourdine {
    muet: bool,
}
#[derive(Deserialize)]
struct Presence {
    quitte: bool,
}
#[derive(Deserialize)]
struct Reponses {
    ouvertes: bool,
}
#[derive(Deserialize)]
struct Signalement {
    motif: String,
}
#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

async fn fils(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<FilGroupe>>> {
    st.ent
        .groupe_fils_for_actor(moi(&s))
        .await
        .map(Json)
        .map_err(map_db)
}
async fn ouvrables(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ClasseOuvrable>>> {
    st.ent
        .groupe_classes_ouvrables_for_actor(moi(&s))
        .await
        .map(Json)
        .map_err(map_db)
}
async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<OuvrirFilGroupe>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .groupe_ouvrir_for_actor(moi(&s), b)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}
async fn detail(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailFilGroupe>> {
    st.ent
        .groupe_detail_for_actor(moi(&s), id)
        .await
        .map(Json)
        .map_err(map_db)
}
async fn messages(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Historique>,
) -> Res<Json<Vec<MessageGroupe>>> {
    st.ent
        .groupe_messages_for_actor(moi(&s), id, q.avant)
        .await
        .map(Json)
        .map_err(map_db)
}
async fn ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Ecrire>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .groupe_ecrire_for_actor(moi(&s), id, b.id, &b.corps)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}
async fn lu(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .groupe_marquer_lu_for_actor(moi(&s), id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn sourdine(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Sourdine>,
) -> Res<StatusCode> {
    st.ent
        .groupe_muet_for_actor(moi(&s), id, b.muet)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn presence(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Presence>,
) -> Res<StatusCode> {
    st.ent
        .groupe_quitter_for_actor(moi(&s), id, b.quitte)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn reponses(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Reponses>,
) -> Res<StatusCode> {
    st.ent
        .groupe_reponses_for_actor(moi(&s), id, b.ouvertes)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn clore(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .groupe_clore_for_actor(moi(&s), id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .groupe_retirer_for_actor(moi(&s), id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Signalement>,
) -> Res<StatusCode> {
    st.ent
        .groupe_signaler_for_actor(moi(&s), id, &b.motif)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
async fn classer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .groupe_classer_signalements_for_actor(moi(&s), id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
