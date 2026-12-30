//! `/repartitions` : répartition des élèves dans les classes de l'an prochain. Les droits sont jugés par le service
//! (`ent-db/repartition.rs`).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::repartition::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

async fn lire(State(s): State<AppState>, se: EntSession) -> Res<Json<EcranRepDto>> {
    s.ent
        .repartitions_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CampagneRepBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_repartition_for_actor(se.etablissement_id, se.user_id, &se.role, None, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CampagneRepBody>,
) -> Res<StatusCode> {
    s.ent
        .enregistrer_repartition_for_actor(se.etablissement_id, se.user_id, &se.role, Some(id), &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn avis(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
    Json(b): Json<AvisRepBody>,
) -> Res<StatusCode> {
    s.ent
        .avis_repartition_for_actor(se.etablissement_id, se.user_id, &se.role, id, eleve, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn souhaits(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
    Json(b): Json<SouhaitsRepBody>,
) -> Res<StatusCode> {
    s.ent
        .souhaits_repartition_for_actor(se.etablissement_id, se.user_id, &se.role, id, eleve, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn placer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
    Json(b): Json<PlacerRepBody>,
) -> Res<StatusCode> {
    s.ent
        .placer_repartition_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            eleve,
            b.classe_id,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn prete(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, classe)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .classe_prete_repartition_for_actor(se.etablissement_id, se.user_id, &se.role, id, classe)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn calculer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .calculer_repartition_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PublierRepBody>,
) -> Res<StatusCode> {
    s.ent
        .publier_repartition_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.confirmer,
            b.date,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/repartitions", get(lire).post(creer))
        .route("/repartitions/{id}", put(modifier))
        .route("/repartitions/{id}/eleves/{eleve}/avis", put(avis))
        .route("/repartitions/{id}/eleves/{eleve}/souhaits", put(souhaits))
        .route("/repartitions/{id}/eleves/{eleve}/classe", put(placer))
        .route("/repartitions/{id}/classes/{classe}/prete", post(prete))
        .route("/repartitions/{id}/calculer", post(calculer))
        .route("/repartitions/{id}/publier", post(publier))
}
