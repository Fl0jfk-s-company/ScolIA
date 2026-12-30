//! Routes du lot EX14 du socle 38 (examens) : passages de certification et attestations (EXA-360 à 364).
//!
//! L'autorité est `ent-db` (`examens_ex14.rs`). **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::examens_ex14::{MonPassage, NouveauPassage, NouvelleAttestation, PassageVue};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/examens/certification-passages",
            get(liste).post(enregistrer),
        )
        .route(
            "/examens/certification-passages/{id}/annulation",
            post(annuler),
        )
        .route(
            "/examens/certification-passages/{id}/attestation",
            post(attestation),
        )
        .route(
            "/examens/eleves/{id}/certifications",
            get(mes_certifications),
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

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Filtre {
    certification_id: Option<Uuid>,
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Motif {
    motif: String,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<PassageVue>>> {
    json(
        st.ent
            .examens_certification_passages_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.certification_id,
                f.eleve_id,
            )
            .await,
    )
}

async fn enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(n): Json<NouveauPassage>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_certification_passage_enregistrer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            n,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<Motif>,
) -> Res<StatusCode> {
    st.ent
        .examens_certification_passage_annuler_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            m.motif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn attestation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<NouvelleAttestation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .examens_certification_attestation_generer_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            a,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn mes_certifications(
    State(st): State<AppState>,
    s: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<MonPassage>>> {
    json(
        st.ent
            .examens_mes_certifications_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await,
    )
}
