//! Routes du lot IN7a du socle 35 (inclusion) : PPRE, objectifs et bilan (INC-150, INC-153).
//!
//! L'autorité est `ent-db` (`inclusion_in7a.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use ent_db::inclusion_in7a::{BilanObjectif, NouvelObjectif, OuvrirPpre, PpreVue};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/ppre", post(ouvrir))
        .route(
            "/inclusion/ppre/{dossier}/objectifs",
            get(objectifs).post(ajouter),
        )
        .route("/inclusion/ppre/objectifs/{id}", delete(retirer))
        .route("/inclusion/ppre/objectifs/{id}/bilan", post(bilan))
        .route("/inclusion/mon-ppre", get(mon_ppre))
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct FiltreEleve {
    eleve: Uuid,
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(o): Json<OuvrirPpre>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_ppre_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, o)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(dossier): Path<Uuid>,
    Json(n): Json<NouvelObjectif>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_ppre_objectif_ajouter_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            dossier,
            n,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn objectifs(
    State(st): State<AppState>,
    s: EntSession,
    Path(dossier): Path<Uuid>,
) -> Res<Json<PpreVue>> {
    json(
        st.ent
            .inclusion_ppre_objectifs_for_actor(s.etablissement_id, s.user_id, &s.role, dossier)
            .await,
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_ppre_objectif_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn bilan(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<BilanObjectif>,
) -> Res<StatusCode> {
    st.ent
        .inclusion_ppre_bilan_for_actor(s.etablissement_id, s.user_id, &s.role, id, b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mon_ppre(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<PpreVue>>> {
    json(
        st.ent
            .inclusion_mon_ppre_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}
