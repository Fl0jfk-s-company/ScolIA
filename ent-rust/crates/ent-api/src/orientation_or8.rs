//! Routes du lot OR8 du socle 37 (orientation) : admission, élèves sans solution, réorientation (ORI-257 à 322).
//!
//! L'autorité est `ent-db` (`orientation_or8.rs`) : l'élève déclare sa situation, la direction calcule les élèves sans solution à la date
//! de contrôle, l'équipe instruit et la direction décide. **Aucun contrôle de rôle codé en dur ici.** Aucune réponse n'est mise en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::orientation_or8::{
    ActionSuivi, ActionVue, AdmissionVue, CalculSansSolution, ClotureSuivi, DecisionReorientation,
    DemandeReorientation, LigneAdmission, ReorientationVue, SuiviVue,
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
        .route(
            "/orientation/admission",
            get(admission).put(admission_declarer),
        )
        .route(
            "/orientation/admission/voeux-confirmes",
            post(voeux_confirmes),
        )
        .route("/orientation/admissions", get(admissions))
        .route("/orientation/sans-solution/calcul", post(calculer))
        .route("/orientation/suivis", get(suivis))
        .route("/orientation/suivis/{id}/responsable", post(responsable))
        .route(
            "/orientation/suivis/{id}/actions",
            get(actions).post(action_ajouter),
        )
        .route("/orientation/suivis/{id}/cloture", post(clore))
        .route(
            "/orientation/reorientations",
            get(reorientations).post(reorientation_demander),
        )
        .route(
            "/orientation/reorientations/{id}/instruction",
            post(instruire),
        )
        .route("/orientation/reorientations/{id}/decision", post(decider))
        .route("/orientation/reorientations/{id}/abandon", post(abandonner))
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

#[derive(Debug, Deserialize)]
struct Cible {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Etat {
    etat: Option<String>,
}

#[derive(Debug, Deserialize)]
struct Declaration {
    etat: String,
}

#[derive(Debug, Deserialize)]
struct Confirmation {
    le: Option<NaiveDate>,
}

#[derive(Debug, Deserialize)]
struct Responsable {
    user_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Avis {
    avis: String,
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

async fn admission(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Option<AdmissionVue>>> {
    json(
        st.ent
            .orientation_admission_for_actor(s.etablissement_id, s.user_id, &s.role, q.eleve_id)
            .await,
    )
}

async fn admission_declarer(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Declaration>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_admission_declarer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                d.etat,
            )
            .await,
    )
}

async fn voeux_confirmes(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<Confirmation>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_admission_voeux_confirmes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                c.le,
            )
            .await,
    )
}

async fn admissions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<LigneAdmission>>> {
    json(
        st.ent
            .orientation_admissions_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn calculer(State(st): State<AppState>, s: EntSession) -> Res<Json<CalculSansSolution>> {
    json(
        st.ent
            .orientation_sans_solution_calculer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn suivis(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Etat>,
) -> Res<Json<Vec<SuiviVue>>> {
    json(
        st.ent
            .orientation_suivis_for_actor(s.etablissement_id, s.user_id, &s.role, q.etat)
            .await,
    )
}

async fn responsable(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<Responsable>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_suivi_responsable_designer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                r.user_id,
            )
            .await,
    )
}

async fn actions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ActionVue>>> {
    json(
        st.ent
            .orientation_suivi_actions_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn action_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<ActionSuivi>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_suivi_action_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, id, a)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(c): Json<ClotureSuivi>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_suivi_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

async fn reorientations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Cible>,
) -> Res<Json<Vec<ReorientationVue>>> {
    json(
        st.ent
            .orientation_reorientations_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.eleve_id,
            )
            .await,
    )
}

async fn reorientation_demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<DemandeReorientation>,
) -> Res<(StatusCode, Json<Cree>)> {
    st.ent
        .orientation_reorientation_demander_for_actor(s.etablissement_id, s.user_id, &s.role, d)
        .await
        .map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

async fn instruire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<Avis>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_reorientation_instruire_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                a.avis,
            )
            .await,
    )
}

async fn decider(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionReorientation>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_reorientation_decider_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d,
            )
            .await,
    )
}

async fn abandonner(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .orientation_reorientation_abandonner_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}
