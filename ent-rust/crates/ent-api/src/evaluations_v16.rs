//! Routes `/eva/v16/*` du lot V16 « enseignements externes et contrôle du baccalauréat » (socle 21).
//!
//! L'autorité est `ent-db` (`evaluations_v16.rs`) : droits, élève visible, classe et période, traces. Ces routes ne font
//! que traduire HTTP ↔ service. **Personnel seulement** : la famille et l'élève reçoivent 403 partout. Le jour de
//! référence est celui de l'établissement. ScolIA n'écrit jamais à l'organisme externe : `relance-preparee` rend un
//! message à relire, `relances` trace la relance faite par la personne.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::evaluations_v16::{
    ControleBacDto, JournalEnseignementExterneDto, ModifierEnseignementExterneBody, MoyennesAttenduesDto,
    RelanceExterneDto, RelancePrepareeDto, TracerRelanceBody,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/eva/v16/externes-attendus", get(attendues))
        .route(
            "/eva/v16/enseignements-externes/{id}/relance-preparee",
            get(relance_preparee),
        )
        .route(
            "/eva/v16/enseignements-externes/{id}/relances",
            get(relances).post(tracer_relance),
        )
        .route(
            "/eva/v16/enseignements-externes/{id}/modifier",
            post(modifier),
        )
        .route(
            "/eva/v16/enseignements-externes/{id}/journal",
            get(journal),
        )
        .route("/eva/v16/controle-bac", get(controle_bac))
}

#[derive(Debug, Deserialize)]
struct ClassePeriodeQ {
    periode_id: Uuid,
    classe_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct PeriodeQ {
    periode_id: Uuid,
}

async fn jour(s: &AppState, session: &EntSession) -> Res<chrono::NaiveDate> {
    s.ent
        .aujourdhui_etablissement(session.etablissement_id)
        .await
        .map_err(map_db)
}

async fn attendues(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ClassePeriodeQ>,
) -> Res<Json<MoyennesAttenduesDto>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v16_moyennes_attendues_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            q.periode_id,
            q.classe_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relance_preparee(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PeriodeQ>,
) -> Res<Json<RelancePrepareeDto>> {
    s.ent
        .eva_v16_preparer_relance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            q.periode_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tracer_relance(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TracerRelanceBody>,
) -> Res<(StatusCode, Json<RelanceExterneDto>)> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v16_tracer_relance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
            &b,
        )
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn relances(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RelanceExterneDto>>> {
    s.ent
        .eva_v16_relances_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierEnseignementExterneBody>,
) -> Res<Json<Vec<JournalEnseignementExterneDto>>> {
    s.ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn journal(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<JournalEnseignementExterneDto>>> {
    s.ent
        .eva_v16_journal_enseignement_externe_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn controle_bac(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ClassePeriodeQ>,
) -> Res<Json<ControleBacDto>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v16_controle_bac_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            q.periode_id,
            q.classe_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
