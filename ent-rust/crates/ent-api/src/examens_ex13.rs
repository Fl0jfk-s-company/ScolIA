//! Routes du lot EX13 du socle 38 (examens) : résultats officiels, publication à la date nationale, diplômes (EXA-340 à 346).
//!
//! L'autorité est `ent-db` (`examens_ex13.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex13::{
    BilanLot, DiplomeVue, LotResultats, MonResultat, RemiseDiplome, ResultatVue,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/examens/resultats", get(liste))
        .route("/examens/resultats/lot", post(importer))
        .route("/examens/resultats/publication", post(publier))
        .route("/examens/mes-resultats", get(miens))
        .route("/examens/diplomes", get(diplomes))
        .route("/examens/diplomes/reception", post(recevoir))
        .route("/examens/diplomes/{id}/remise", post(remettre))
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
struct Session {
    examen_code: String,
    session_libelle: String,
}

#[derive(Debug, Deserialize)]
struct FiltreDiplomes {
    examen_code: String,
    session_libelle: String,
    #[serde(default)]
    non_retires: bool,
}

#[derive(Debug, Serialize)]
struct Nombre {
    nombre: i64,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Session>,
) -> Res<Json<Vec<ResultatVue>>> {
    json(
        st.ent
            .examens_resultats_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &q.examen_code,
                &q.session_libelle,
            )
            .await,
    )
}

async fn importer(
    State(st): State<AppState>,
    s: EntSession,
    Json(lot): Json<LotResultats>,
) -> Res<Json<BilanLot>> {
    json(
        st.ent
            .examens_resultats_importer_for_actor(s.etablissement_id, s.user_id, &s.role, lot)
            .await,
    )
}

async fn publier(
    State(st): State<AppState>,
    s: EntSession,
    Json(q): Json<Session>,
) -> Res<Json<Nombre>> {
    st.ent
        .examens_resultats_publier_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &q.examen_code,
            &q.session_libelle,
        )
        .await
        .map(|nombre| Json(Nombre { nombre }))
        .map_err(map_db)
}

async fn miens(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonResultat>>> {
    json(
        st.ent
            .examens_mes_resultats_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn diplomes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<FiltreDiplomes>,
) -> Res<Json<Vec<DiplomeVue>>> {
    json(
        st.ent
            .examens_diplomes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &q.examen_code,
                &q.session_libelle,
                q.non_retires,
            )
            .await,
    )
}

async fn recevoir(
    State(st): State<AppState>,
    s: EntSession,
    Json(q): Json<Session>,
) -> Res<Json<Nombre>> {
    st.ent
        .examens_diplomes_recevoir_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &q.examen_code,
            &q.session_libelle,
        )
        .await
        .map(|nombre| Json(Nombre { nombre }))
        .map_err(map_db)
}

async fn remettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RemiseDiplome>,
) -> Res<StatusCode> {
    st.ent
        .examens_diplome_remettre_for_actor(s.etablissement_id, s.user_id, &s.role, id, r)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}
