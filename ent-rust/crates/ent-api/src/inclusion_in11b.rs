//! Routes du lot IN11b du socle 35 (inclusion) : mes mesures expliquées et retour de l'élève (INC-282, 283).
//!
//! L'autorité est `ent-db` (`inclusion_in11b.rs`). **Aucun contrôle de rôle codé en dur ici** (R-INC29). Aucune réponse
//! n'est mise en cache.

use axum::extract::{Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::inclusion_in11b::{DonnerRetour, EleveParMesure, MaMesure, RetourMesure};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/inclusion/mes-mesures", get(mes_mesures))
        .route("/inclusion/mesures/retour", post(donner))
        .route("/inclusion/retours-eleve", get(retours))
        .route("/inclusion/eleves-par-mesure", get(par_mesure))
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

async fn mes_mesures(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<MaMesure>>> {
    json(
        st.ent
            .inclusion_mes_mesures_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}

async fn donner(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DonnerRetour>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .inclusion_retour_eleve_donner_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn retours(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEleve>,
) -> Res<Json<Vec<RetourMesure>>> {
    json(
        st.ent
            .inclusion_retours_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, f.eleve)
            .await,
    )
}

#[derive(Debug, Deserialize)]
struct FiltreMesure {
    code: String,
}

/// Élèves à qui une mesure est diffusée (INC-317) : référent et direction (contrôle côté `ent-db`).
async fn par_mesure(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreMesure>,
) -> Res<Json<Vec<EleveParMesure>>> {
    json(
        st.ent
            .inclusion_eleves_par_mesure_for_actor(s.etablissement_id, s.user_id, &s.role, &f.code)
            .await,
    )
}
