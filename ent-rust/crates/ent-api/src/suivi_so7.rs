//! Routes du lot SO7 du socle 36 : cellule de veille et GPDS (niveau 1, derrière l'attestation du DPO).
//!
//! L'autorité est `ent-db` (`suivi_so7.rs`) : droit, niveau 1 actif, appartenance au cercle « veille ». **Aucun contrôle de rôle codé
//! en dur ici.** Tout est codé, aucun texte libre. Aucune réponse n'est mise en cache.

use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::routing::post;
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::suivi_so7::{ActionLigne, PointReunion, ReunionLigne, SituationLigne};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/suivi/veille/situations", post(inscrire).get(tableau))
        .route("/suivi/veille/situations/{id}/referent", post(referent))
        .route(
            "/suivi/veille/situations/{id}/actions",
            post(action).get(actions),
        )
        .route(
            "/suivi/veille/situations/{id}/famille",
            post(famille).get(titulaires),
        )
        .route("/suivi/veille/situations/{id}/cloture", post(clore))
        .route("/suivi/veille/actions/{id}/faite", post(action_faite))
        .route("/suivi/veille/famille/{id}/opposition", post(opposition))
        .route("/suivi/veille/reunions", post(reunion).get(reunions))
        .route(
            "/suivi/veille/reunions/{id}/points",
            post(point).get(releve),
        )
        .route("/suivi/veille/reunions/{id}/tenue", post(tenir))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

#[derive(Debug, Serialize)]
struct Cree {
    id: Uuid,
}

fn cree(r: Result<Uuid, EntDbError>) -> Res<(StatusCode, Json<Cree>)> {
    r.map(|id| (StatusCode::CREATED, Json(Cree { id })))
        .map_err(map_db)
}

fn sans_contenu(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Inscription {
    eleve_id: Uuid,
    motif_code: String,
    referent_user_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct Referent {
    referent_user_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct NouvelleAction {
    action_code: String,
    responsable_user_id: Uuid,
    echeance: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Titulaire {
    titulaire_user_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct Cloture {
    motif_cloture_code: String,
}

#[derive(Debug, Deserialize)]
struct NouvelleReunion {
    prevue_le: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct Point {
    situation_id: Uuid,
    decision_code: String,
}

async fn inscrire(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<Inscription>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so7_inscrire(
                s.etablissement_id,
                s.user_id,
                &s.role,
                d.eleve_id,
                &d.motif_code,
                d.referent_user_id,
            )
            .await,
    )
}

async fn tableau(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SituationLigne>>> {
    st.ent
        .so7_tableau(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn titulaires(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::suivi_so5::TitulaireLigne>>> {
    st.ent
        .so7_titulaires(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn actions(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ActionLigne>>> {
    st.ent
        .so7_actions(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reunions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ReunionLigne>>> {
    st.ent
        .so7_reunions(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Referent>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so7_referent_designer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d.referent_user_id,
            )
            .await,
    )
}

async fn action(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<NouvelleAction>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so7_action_ajouter(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &d.action_code,
                d.responsable_user_id,
                d.echeance,
            )
            .await,
    )
}

async fn famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Titulaire>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so7_famille_informer(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d.titulaire_user_id,
            )
            .await,
    )
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Cloture>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so7_clore(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &d.motif_cloture_code,
            )
            .await,
    )
}

async fn action_faite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so7_action_faite(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn opposition(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so7_famille_opposition(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn reunion(
    State(st): State<AppState>,
    s: EntSession,
    Json(d): Json<NouvelleReunion>,
) -> Res<(StatusCode, Json<Cree>)> {
    cree(
        st.ent
            .so7_reunion_creer(s.etablissement_id, s.user_id, &s.role, d.prevue_le)
            .await,
    )
}

async fn point(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<Point>,
) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so7_reunion_point(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                d.situation_id,
                &d.decision_code,
            )
            .await,
    )
}

async fn releve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PointReunion>>> {
    st.ent
        .so7_reunion_releve(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn tenir(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    sans_contenu(
        st.ent
            .so7_reunion_tenir(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}
