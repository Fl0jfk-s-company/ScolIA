//! Routes du socle 40, lot R4 : calendrier des repas d'un élève et réservations. L'établissement et l'acteur
//! viennent de la session ; `ent-db` vérifie le lien à l'élève et les heures limites. **Aucune route sans session.**
//! La prévenance d'un repas du forfait reste `POST /eleves/{id}/repas/dispenses` (lot R0).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::{
    DemandeJoursVue, DuplicationMenus, JourRepas, JoursRepasEleve, ResultatReservation,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::AppState;
use crate::auth::EntSession;
use crate::routes::map_db;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/eleves/{id}/repas/jours", get(jours).post(demander_jours))
        .route("/repas/demandes-jours", get(demandes_jours))
        .route("/repas/demandes-jours/{id}/decision", post(decider_jours))
        .route("/repas/menus-duplication", post(dupliquer_menus))
        .route("/eleves/{id}/repas/calendrier", get(calendrier))
        .route("/eleves/{id}/repas/reservations", post(reserver))
        .route(
            "/eleves/{id}/repas/reservations/{reservation}/annuler",
            post(annuler),
        )
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn calendrier(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<JourRepas>>> {
    Ok(Json(
        s.ent
            .repas_calendrier_for_actor(
                se.etablissement_id,
                se.user_id,
                &se.role,
                eleve,
                p.du,
                p.au,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Reserver {
    activite_id: Uuid,
    jours: Vec<NaiveDate>,
}

async fn reserver(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<Reserver>,
) -> Res<Json<Vec<ResultatReservation>>> {
    Ok(Json(
        s.ent
            .repas_reserver_for_actor(
                se.etablissement_id,
                se.user_id,
                &se.role,
                eleve,
                b.activite_id,
                &b.jours,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path((eleve, reservation)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .repas_reservation_annuler_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            reservation,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn jours(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<JoursRepasEleve>>> {
    Ok(Json(
        s.ent
            .repas_jours_eleve_for_actor(se.etablissement_id, se.user_id, &se.role, eleve)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct DemandeJours {
    activite_id: Uuid,
    /// Lundi à dimanche.
    jours: [bool; 7],
    a_partir_de: NaiveDate,
}

async fn demander_jours(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<DemandeJours>,
) -> Res<StatusCode> {
    s.ent
        .repas_demander_jours_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            b.activite_id,
            b.jours,
            b.a_partir_de,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn demandes_jours(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<DemandeJoursVue>>> {
    Ok(Json(
        s.ent
            .repas_demandes_jours_for_actor(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Decision {
    accepter: bool,
}

async fn decider_jours(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Decision>,
) -> Res<StatusCode> {
    s.ent
        .repas_demande_jours_decider_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.accepter,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Duplication {
    activite_id: Uuid,
    source: NaiveDate,
    cible: NaiveDate,
}

async fn dupliquer_menus(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Duplication>,
) -> Res<Json<DuplicationMenus>> {
    Ok(Json(
        s.ent
            .menu_semaine_dupliquer_for_actor(
                se.etablissement_id,
                &se.role,
                b.activite_id,
                b.source,
                b.cible,
            )
            .await
            .map_err(map_db)?,
    ))
}
