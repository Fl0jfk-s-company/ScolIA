//! Routes du lot EX8 du socle 38 (examens) : copies, répartition, anonymat (EXA-234, 251, 253, 255, 257).
//!
//! L'autorité est `ent-db` (`examens_ex8.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.
//! Aucune note ne passe par ces routes (socle 21).

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex8::{ComptageSalle, CopieVue};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/mes-copies", get(mes_epreuves))
        .route("/examens/epreuves/{id}/copies", get(liste).post(ouvrir))
        .route("/examens/epreuves/{id}/copies/comptage", get(comptage))
        .route("/examens/epreuves/{id}/copies/repartition", post(repartir))
        .route("/examens/epreuves/{id}/copies/mes-copies", get(mes_copies))
        .route("/examens/epreuves/{id}/anonymat/levee", post(lever))
        .route("/examens/epreuves/{id}/evaluations", post(evaluations))
        .route("/examens/copies/{id}/correcteur", post(reaffecter))
        .route("/examens/copies/{id}/corrigee", post(corrigee))
        .route("/examens/copies/{id}/perdue", post(perdue))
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

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Nombre {
    nombre: i64,
}

#[derive(Debug, Deserialize)]
struct Correcteurs {
    correcteurs: Vec<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Correcteur {
    correcteur_id: Uuid,
}

async fn mes_epreuves(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ent_db::examens_ex8::MesCopiesEpreuve>>> {
    json(
        st.ent
            .examens_mes_copies_epreuves_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CopieVue>>> {
    json(
        st.ent
            .examens_copies_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Nombre>> {
    st.ent
        .examens_copies_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(|nombre| Json(Nombre { nombre }))
        .map_err(map_db)
}

async fn comptage(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ComptageSalle>>> {
    json(
        st.ent
            .examens_copies_comptage_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn repartir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Correcteurs>,
) -> Res<Json<Nombre>> {
    st.ent
        .examens_copies_repartir_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            c.correcteurs,
        )
        .await
        .map(|nombre| Json(Nombre { nombre }))
        .map_err(map_db)
}

async fn mes_copies(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<CopieVue>>> {
    json(
        st.ent
            .examens_mes_copies_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn lever(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_anonymat_lever_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn reaffecter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<Correcteur>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_copie_reaffecter_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                c.correcteur_id,
            )
            .await,
    )
}

async fn corrigee(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_copie_corrigee_for_actor(s.etablissement_id, s.user_id, id)
            .await,
    )
}

async fn perdue(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .examens_copie_perdue_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct Bareme {
    /// Barème en millièmes de point (20 000 = sur 20).
    bareme_m: i64,
}

/// EXA-250 : évaluation commune et évaluations par cours au 21.
async fn evaluations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Bareme>,
) -> Result<Json<ent_db::examens_ex8b::EvaluationsEpreuve>, (StatusCode, String)> {
    st.ent
        .examens_epreuve_evaluations_creer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.bareme_m,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
