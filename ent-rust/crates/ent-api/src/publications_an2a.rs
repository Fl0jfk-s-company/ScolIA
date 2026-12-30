//! Socle 17, lot AN2a : cycle de vie des publications (validation, programmation, épingle, corrections).
//! Les droits et la portée sont jugés par `ent-db` ; ces routes ne font que traduire HTTP ↔ service.

use axum::extract::{Path, State};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::publications::{ConfirmationPublication, PublicationVue};
use ent_db::publications_an2a::{
    CorrectionPublication, HistoriquePublication, ProgrammerPublication,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (axum::http::StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/publications/a-valider", get(a_valider))
        .route("/publications/{id}/soumettre", post(soumettre))
        .route("/publications/{id}/valider", post(valider))
        .route("/publications/{id}/renvoyer", post(renvoyer))
        .route("/publications/{id}/programmer", post(programmer))
        .route(
            "/publications/{id}/annuler-programmation",
            post(annuler_programmation),
        )
        .route("/publications/{id}/affichage", put(affichage))
        .route("/publications/{id}/epingle", put(epingle))
        .route("/publications/{id}/corriger", post(corriger))
        .route("/publications/{id}/historique", get(historique))
}

#[derive(Deserialize)]
struct CommentaireBody {
    commentaire: String,
}

#[derive(Deserialize)]
struct JusquAuBody {
    #[serde(default)]
    jusqu_au: Option<NaiveDate>,
}

async fn a_valider(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PublicationVue>>> {
    s.ent
        .pub_a_valider_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn soumettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_soumettre_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationPublication>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_valider_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn renvoyer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CommentaireBody>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_renvoyer_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            &b.commentaire,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn programmer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ProgrammerPublication>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_programmer_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_programmation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_annuler_programmation_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn affichage(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JusquAuBody>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_regler_affichage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.jusqu_au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn epingle(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JusquAuBody>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_epingler_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.jusqu_au)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn corriger(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CorrectionPublication>,
) -> Res<Json<PublicationVue>> {
    s.ent
        .pub_corriger_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn historique(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<HistoriquePublication>> {
    s.ent
        .pub_historique_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
