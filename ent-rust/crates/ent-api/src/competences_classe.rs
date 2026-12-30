//! Routes de la saisie par cours du socle 22 (compétences) : observation rapide et synthèses en lot.
//!
//! L'autorité est `ent-db` (`competences_classe.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise
//! en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use ent_db::EntDbError;
use ent_types::competences_suivi::{
    BilanSynthesesLotDto, CoursCompetencesDto, EleveCoursDto, LigneSyntheseCoursDto,
    SynthesesLotDto,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/competences/cours", get(cours))
        .route("/competences/cours/{id}/eleves", get(eleves))
        .route(
            "/competences/cours/{id}/syntheses",
            get(syntheses).put(enregistrer),
        )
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

#[derive(Deserialize)]
struct Periode {
    periode_id: Uuid,
}

async fn cours(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CoursCompetencesDto>>> {
    json(
        st.ent
            .competences_mes_cours_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn eleves(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EleveCoursDto>>> {
    json(
        st.ent
            .competences_cours_eleves_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn syntheses(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<LigneSyntheseCoursDto>>> {
    json(
        st.ent
            .competences_syntheses_cours_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                p.periode_id,
            )
            .await,
    )
}

async fn enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<SynthesesLotDto>,
) -> Res<Json<BilanSynthesesLotDto>> {
    json(
        st.ent
            .competences_syntheses_lot_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}
