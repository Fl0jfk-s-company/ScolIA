//! Routes du lot RH16 du socle 49 (paie) : les bulletins du salarié, en lecture (« mes bulletins »).
//!
//! L'autorité est `ent-db` (`paie_rh16.rs`) : le salarié est retrouvé par sa session, jamais par le corps ; seuls les bulletins d'un
//! calcul validé sortent ; chaque ouverture du détail est journalisée. **Aucun contrôle de rôle codé en dur ici.**
//! Données de paie : **jamais mises en cache**.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_rh16::{MonBulletinDto, MonBulletinResumeDto};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/rh/moi/bulletins", get(mes_bulletins))
        .route("/rh/moi/bulletins/{id}", get(mon_bulletin))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// `GET /rh/moi/bulletins` : mes bulletins validés, le plus récent d'abord.
async fn mes_bulletins(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonBulletinResumeDto>>> {
    st.ent
        .rh_mes_bulletins_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

/// `GET /rh/moi/bulletins/{id}` : le détail de mon bulletin (journalisé).
async fn mon_bulletin(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MonBulletinDto>> {
    st.ent
        .rh_mon_bulletin_a(s.etablissement_id, s.user_id, id, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}
