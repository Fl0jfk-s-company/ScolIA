//! Routes du lot OR4 du socle 37 (orientation) : carnet de parcours de l'élève (ORI-180 à 187).
//!
//! L'autorité est `ent-db` (`orientation_or4.rs`) : le carnet appartient à l'élève, le privé n'est lu de personne d'autre.
//! **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::orientation_or4::{EntreeVue, ExportCarnet, ModifEntree, NouvelleEntree};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/orientation/carnet", get(lire).post(ecrire))
        .route("/orientation/carnet/export", get(exporter))
        .route("/orientation/carnet/{id}/modification", post(modifier))
        .route("/orientation/carnet/{id}/suppression", post(supprimer))
        .route("/orientation/carnet/{id}/commentaires", post(commenter))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Cible {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Commentaire {
    texte: String,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn lire(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Vec<EntreeVue>>> {
    json(
        st.ent
            .orientation_carnet_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

async fn ecrire(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouvelleEntree>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_carnet_ecrire_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn exporter(State(st): State<AppState>, s: EntSession) -> Res<Json<ExportCarnet>> {
    json(
        st.ent
            .orientation_carnet_exporter_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn modifier(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifEntree>,
) -> Res<StatusCode> {
    st.ent
        .orientation_carnet_modifier_for_actor(s.etablissement_id, s.user_id, &s.role, id, m)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn supprimer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .orientation_carnet_supprimer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn commenter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Commentaire>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_carnet_commenter_for_actor(s.etablissement_id, s.user_id, &s.role, id, c.texte)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}
