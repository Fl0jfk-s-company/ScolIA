//! Routes des obligations légales : contrôle d'honorabilité (`/obligations/honorabilite…`, migration 7930) et listes
//! des élèves aux mairies (`/obligations/mairie…`, migration 7931). L'autorité est `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::EntDbError;
use ent_types::obligations::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/obligations/honorabilite", get(lister).post(verifier))
        .route(
            "/obligations/honorabilite/reglages",
            get(reglage).post(regler),
        )
        .route("/obligations/honorabilite/adultes", post(ajouter))
        .route(
            "/obligations/honorabilite/adultes/{id}/retrait",
            post(retirer),
        )
        .route(
            "/obligations/comptes-ddfip/{exercice}",
            get(ddfip).post(ddfip_noter),
        )
        .route("/obligations/mairie", get(liste))
        .route("/obligations/mairie/envois", post(envoi))
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn lister(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AdulteHonorabiliteDto>>> {
    json(
        st.ent
            .hono_lister_for_actor(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await,
    )
}

async fn verifier(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<VerificationHonorabiliteBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .hono_verifier_for_actor(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await,
    )
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ReglageHonorabiliteDto>> {
    json(
        st.ent
            .hono_reglage_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(r): Json<ReglageHonorabiliteDto>,
) -> Res<Json<ReglageHonorabiliteDto>> {
    json(
        st.ent
            .hono_regler_for_actor(s.etablissement_id, s.user_id, &s.role, &r)
            .await,
    )
}

async fn ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<NouvelAdulteBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .hono_ajouter_adulte_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map(|_| ()),
    )
}

async fn retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .hono_retirer_adulte_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn ddfip(
    State(st): State<AppState>,
    s: EntSession,
    Path(exercice): Path<Uuid>,
) -> Res<Json<EnvoiDdfipDto>> {
    json(
        st.ent
            .ddfip_envoi_for_actor(s.etablissement_id, s.user_id, &s.role, exercice)
            .await,
    )
}

async fn ddfip_noter(
    State(st): State<AppState>,
    s: EntSession,
    Path(exercice): Path<Uuid>,
    Json(b): Json<NoterEnvoiDdfipBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .ddfip_noter_envoi_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                exercice,
                &b,
                Utc::now(),
            )
            .await,
    )
}

#[derive(Deserialize)]
struct DemandeListe {
    nature: String,
    periode: NaiveDate,
}

async fn liste(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<DemandeListe>,
) -> Res<Json<ListeMairieDto>> {
    json(
        st.ent
            .mairie_liste_for_actor(s.etablissement_id, s.user_id, &s.role, &q.nature, q.periode)
            .await,
    )
}

async fn envoi(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EnvoiMairieBody>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .mairie_noter_envoi_for_actor(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await,
    )
}
