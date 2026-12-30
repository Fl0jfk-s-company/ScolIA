//! Routes du lot T13 du socle 10 : demandes des professeurs (EDT-180 à EDT-185, S-80).
//!
//! L'autorité est `ent-db` (`edt.demande_faire`, `edt.demande_traiter`, `edt.demande_reglage`) : ces routes ne font que traduire
//! HTTP ↔ service. L'établissement et la personne viennent de la session ; un professeur ne voit que ses demandes et les échanges
//! qu'un collègue lui propose, et ne peut viser que ses propres séances (404 sinon).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::edt_demandes::{CmdDecision, CmdDemande, Demande, ResultatDemande};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/edt/demandes", get(mes_demandes).post(deposer))
        .route("/edt/demandes/file", get(file))
        .route(
            "/edt/demandes/reglage",
            get(reglage_lire).put(reglage_ecrire),
        )
        .route("/edt/demandes/{id}/echange", post(repondre_echange))
        .route("/edt/demandes/{id}/annuler", post(annuler))
        .route("/edt/demandes/{id}/decision", post(traiter))
}

async fn mes_demandes(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<Demande>>> {
    Ok(Json(
        s.ent
            .edt_demandes_mes(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn deposer(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdDemande>,
) -> Res<(StatusCode, Json<ResultatDemande>)> {
    let r = s
        .ent
        .edt_demande_deposer(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

#[derive(Debug, Deserialize)]
struct FileQuery {
    #[serde(default)]
    etat: Option<String>,
}

async fn file(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<FileQuery>,
) -> Res<Json<Vec<Demande>>> {
    Ok(Json(
        s.ent
            .edt_demandes_lister(&acteur(&session), q.etat.as_deref())
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct EchangeBody {
    accepte: bool,
}

async fn repondre_echange(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EchangeBody>,
) -> Res<Json<Demande>> {
    Ok(Json(
        s.ent
            .edt_demande_repondre_echange(&acteur(&session), id, b.accepte)
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Demande>> {
    Ok(Json(
        s.ent
            .edt_demande_annuler(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn traiter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<CmdDecision>,
) -> Res<Json<ResultatDemande>> {
    Ok(Json(
        s.ent
            .edt_demande_traiter(&acteur(&session), id, &d)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Serialize, Deserialize)]
struct Reglage {
    salle_auto: bool,
}

async fn reglage_lire(State(s): State<AppState>, session: EntSession) -> Res<Json<Reglage>> {
    let salle_auto = s
        .ent
        .edt_demande_reglage_lire(&acteur(&session))
        .await
        .map_err(map_db)?;
    Ok(Json(Reglage { salle_auto }))
}

async fn reglage_ecrire(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<Reglage>,
) -> Res<Json<Reglage>> {
    let salle_auto = s
        .ent
        .edt_demande_reglage_ecrire(&acteur(&session), b.salle_auto)
        .await
        .map_err(map_db)?;
    Ok(Json(Reglage { salle_auto }))
}
