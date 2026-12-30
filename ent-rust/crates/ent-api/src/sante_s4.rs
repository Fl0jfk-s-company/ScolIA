//! Routes du lot S4 du socle 34 (santé) : inaptitudes à l'EPS (`34_SANTE.md` §10.8, §14.10 ; SAN-237, SAN-240 à 246).
//!
//! L'autorité est `ent-db` (`sante_s3/inaptitudes.rs` : cercle de soins, professeur d'EPS de l'élève, vue
//! d'organisation de la direction). **Aucun contrôle de rôle codé en dur ici.** Chemins de santé : fermés en N-0.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::sante_s3::{EnregistrerInaptitude, InaptitudeVue, ResultatInaptitude};
use ent_db::EntDbError;
use serde::Serialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/sante/inaptitudes", post(enregistrer))
        .route("/sante/inaptitudes/annee", get(annee))
        .route("/sante/inaptitudes/avis", get(avis_a_donner))
        .route("/sante/inaptitudes/{id}/levee", post(lever))
        .route("/sante/inaptitudes/{id}/avis", post(donner_avis))
        .route("/sante/eleves/{id}/inaptitudes", get(eleve))
        // Réponses nominatives de santé : jamais mises en cache (navigateur, proxy).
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

async fn enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<EnregistrerInaptitude>,
) -> Res<(StatusCode, Json<ResultatInaptitude>)> {
    st.ent
        .sante_inaptitude_enregistrer_for_actor(s.etablissement_id, s.user_id, &s.role, e)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn annee(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<InaptitudeVue>>> {
    json(
        st.ent
            .sante_inaptitudes_annee_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn avis_a_donner(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<InaptitudeVue>>> {
    json(
        st.ent
            .sante_inaptitudes_avis_a_donner_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn eleve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<InaptitudeVue>>> {
    json(
        st.ent
            .sante_inaptitudes_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn lever(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<InaptitudeVue>> {
    json(
        st.ent
            .sante_inaptitude_lever_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn donner_avis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<InaptitudeVue>> {
    json(
        st.ent
            .sante_inaptitude_avis_donner_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
