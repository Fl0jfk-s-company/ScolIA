//! Routes `/voyages/*` du lot V8a (suite) : premier degré (taux d'encadrement, délais, suivi de l'IEN) et note d'organisation
//! pour la DSDEN (socle 42, §5.3, §5.6, §8.2).
//!
//! Aucune règle ici : droits, états, journal et calculs sont dans `ent-db` (`voyages_premier_degre*.rs`). Rien n'est envoyé :
//! la note est un PDF produit à la demande de la direction et non conservé ; la transmission à la DSDEN est un geste humain
//! simplement tracé.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::voyages_premier_degre_repo::{
    IenLigne, IenSaisie, PremierDegreEtat, Reglage, TransmissionDsdenLigne, TransmissionDsdenSaisie,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/voyages/premier-degre/reglage",
            get(reglage_lire).put(reglage_ecrire),
        )
        .route("/voyages/{id}/premier-degre", get(etat))
        .route("/voyages/{id}/premier-degre/cycle3", post(cycle3))
        .route("/voyages/{id}/ien-suivi", post(ien_ajouter))
        .route("/voyages/{id}/note-organisation", get(note))
        .route(
            "/voyages/{id}/note-organisation/transmission",
            post(transmission),
        )
}

async fn reglage_lire(State(s): State<AppState>, session: EntSession) -> Res<Json<Reglage>> {
    Ok(Json(
        s.ent
            .voyage_premier_degre_reglage_lire(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn reglage_ecrire(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<Reglage>,
) -> Res<Json<Reglage>> {
    Ok(Json(
        s.ent
            .voyage_premier_degre_reglage_ecrire(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn etat(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PremierDegreEtat>> {
    Ok(Json(
        s.ent
            .voyage_premier_degre_etat(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct Cycle3Body {
    oui: bool,
}

async fn cycle3(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Cycle3Body>,
) -> Res<StatusCode> {
    s.ent
        .voyage_premier_degre_cycle3(&acteur(&session), id, b.oui)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ien_ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<IenSaisie>,
) -> Res<(StatusCode, Json<Vec<IenLigne>>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            s.ent
                .voyage_ien_suivi_ajouter(&acteur(&session), id, b)
                .await
                .map_err(map_db)?,
        ),
    ))
}

async fn note(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_note_organisation(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}

async fn transmission(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TransmissionDsdenSaisie>,
) -> Res<(StatusCode, Json<Vec<TransmissionDsdenLigne>>)> {
    Ok((
        StatusCode::CREATED,
        Json(
            s.ent
                .voyage_dsden_transmission_poser(&acteur(&session), id, b)
                .await
                .map_err(map_db)?,
        ),
    ))
}
