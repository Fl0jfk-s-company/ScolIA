//! Routes de l'IN8b suite du socle 35 (inclusion) : modèles de documents traduits (INC-237).
//!
//! L'autorité est `ent-db` (`inclusion_in8d.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::inclusion_in8d::{FiltreModeles, ModeleVue, NouveauModele};

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/modeles-traduits", get(lister).post(creer))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

async fn lister(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreModeles>,
) -> Res<Json<Vec<ModeleVue>>> {
    st.ent
        .inclusion_modeles_traduits_for_actor(s.etablissement_id, s.user_id, &s.role, f)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauModele>,
) -> Res<(StatusCode, Json<ModeleVue>)> {
    st.ent
        .inclusion_modele_traduit_creer_for_actor(s.etablissement_id, s.user_id, &s.role, n)
        .await
        .map(|m| (StatusCode::CREATED, Json(m)))
        .map_err(map_db)
}
