//! Routes du socle 41, palier I8 « Rentrée et installation » : campagne d'installation (configuration, créneaux,
//! réservation, déplacement, annulation, `.ics`), vœux de cohabitation, séparations demandées, répartition proposée et
//! acceptation chambre par chambre, reconduction des réinscrits, capacité, tableau de rentrée, clôture d'année.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` vérifie les droits
//! (`internat.gerer`, `internat.lire`) et la qualité de titulaire des familles. L'heure de chaque commande est celle du
//! serveur. **Aucune route sans session** ; toute réservation se fait par POST (DI-07).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::internat_rentree::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/internat/installation/campagnes",
            get(campagne).put(configurer_campagne),
        )
        .route(
            "/internat/installation/campagnes/{id}/creneaux",
            get(creneaux),
        )
        .route(
            "/internat/installation/campagnes/{id}/reservations",
            get(reservations),
        )
        .route("/internat/installation/famille", get(famille))
        .route("/internat/installation/reservations", post(reserver))
        .route(
            "/internat/installation/reservations/{id}/annuler",
            post(annuler),
        )
        .route("/internat/installation/reservations/{id}/ics", get(ics))
        .route("/internat/rentree/voeux", get(voeux).put(saisir_voeux))
        .route(
            "/internat/rentree/voeux/famille/annees",
            get(voeux_annees_famille),
        )
        .route(
            "/internat/rentree/voeux/famille",
            get(voeux_famille).put(saisir_voeux_famille),
        )
        .route(
            "/internat/rentree/separations",
            get(separations).post(demander_separation),
        )
        .route(
            "/internat/rentree/separations/{id}/retirer",
            post(retirer_separation),
        )
        .route("/internat/rentree/repartition", post(repartition))
        .route(
            "/internat/rentree/repartition/chambres/{id}/accepter",
            post(accepter_chambre),
        )
        .route(
            "/internat/rentree/reconductions",
            get(reconductibles).post(reconduire),
        )
        .route("/internat/rentree/capacite", get(capacite))
        .route("/internat/rentree/tableau", get(tableau))
        .route("/internat/rentree/cloture", post(clore))
}

#[derive(Debug, Deserialize)]
struct ParAnnee {
    annee_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct ParDate {
    date: NaiveDate,
}

async fn campagne(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParAnnee>,
) -> Res<Json<Option<CampagneDto>>> {
    Ok(Json(
        s.ent
            .campagne_installation_a(se.etablissement_id, se.user_id, &se.role, q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn configurer_campagne(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CampagneSaisieDto>,
) -> Res<Json<CampagneDto>> {
    Ok(Json(
        s.ent
            .configurer_campagne_installation_a(se.etablissement_id, se.user_id, &se.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn creneaux(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CreneauxDto>> {
    Ok(Json(
        s.ent
            .creneaux_installation_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn reservations(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ReservationDto>>> {
    Ok(Json(
        s.ent
            .reservations_installation_a(se.etablissement_id, se.user_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn famille(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<InstallationFamilleDto>>> {
    Ok(Json(
        s.ent
            .installation_famille_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn reserver(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReservationSaisieDto>,
) -> Res<Json<ReservationDto>> {
    Ok(Json(
        s.ent
            .reserver_installation_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReservationDto>> {
    Ok(Json(
        s.ent
            .annuler_installation_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn ics(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let texte = s
        .ent
        .ics_installation_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"installation-internat.ics\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        texte,
    )
        .into_response())
}

async fn voeux(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParAnnee>,
) -> Res<Json<Vec<VoeuDto>>> {
    Ok(Json(
        s.ent
            .voeux_cohabitation_a(se.etablissement_id, se.user_id, &se.role, q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_voeux(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<VoeuxSaisieDto>,
) -> Res<Json<Vec<VoeuDto>>> {
    Ok(Json(
        s.ent
            .saisir_voeux_cohabitation_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ParAnneeEleve {
    annee_id: Option<Uuid>,
    eleve_id: Uuid,
}

/// Années de répartition ouvertes aux vœux, par enfant interne : l'identifiant d'année que l'API famille ne portait pas.
async fn voeux_annees_famille(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<VoeuxAnneeFamilleDto>>> {
    Ok(Json(
        s.ent
            .voeux_annees_famille_a(se.etablissement_id, se.user_id, &se.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn voeux_famille(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParAnneeEleve>,
) -> Res<Json<VoeuxFamilleDto>> {
    Ok(Json(
        s.ent
            .voeux_famille_a(
                se.etablissement_id,
                se.user_id,
                &se.role,
                q.annee_id,
                q.eleve_id,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_voeux_famille(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<VoeuxSaisieDto>,
) -> Res<Json<VoeuxFamilleDto>> {
    Ok(Json(
        s.ent
            .saisir_voeux_famille_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn separations(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParAnnee>,
) -> Res<Json<Vec<SeparationDto>>> {
    Ok(Json(
        s.ent
            .separations_rentree_a(se.etablissement_id, se.user_id, &se.role, q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn demander_separation(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SeparationSaisieDto>,
) -> Res<Json<SeparationDto>> {
    Ok(Json(
        s.ent
            .demander_separation_a(se.etablissement_id, se.user_id, &se.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn retirer_separation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_separation_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn repartition(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RepartitionDemandeDto>,
) -> Res<Json<RepartitionDto>> {
    Ok(Json(
        s.ent
            .repartition_proposee_a(se.etablissement_id, se.user_id, &se.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn accepter_chambre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AcceptationChambreDto>,
) -> Res<Json<Vec<AffectationRentreeDto>>> {
    Ok(Json(
        s.ent
            .accepter_chambre_repartition_a(
                se.etablissement_id,
                se.user_id,
                &se.role,
                id,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn reconductibles(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParAnnee>,
) -> Res<Json<Vec<ReconductibleDto>>> {
    Ok(Json(
        s.ent
            .reconductibles_a(se.etablissement_id, se.user_id, &se.role, q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn reconduire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReconductionSaisieDto>,
) -> Res<Json<AffectationRentreeDto>> {
    Ok(Json(
        s.ent
            .reconduire_affectation_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn capacite(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParDate>,
) -> Res<Json<CapaciteDto>> {
    let (min, max) = (
        NaiveDate::from_ymd_opt(2000, 1, 1).unwrap_or(NaiveDate::MIN),
        NaiveDate::from_ymd_opt(2100, 12, 31).unwrap_or(NaiveDate::MAX),
    );
    if q.date < min || q.date > max {
        return Err((
            StatusCode::BAD_REQUEST,
            "date hors des bornes raisonnables (2000 à 2100)".into(),
        ));
    }
    Ok(Json(
        s.ent
            .capacite_internat_a(se.etablissement_id, se.user_id, &se.role, q.date)
            .await
            .map_err(map_db)?,
    ))
}

async fn tableau(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParAnnee>,
) -> Res<Json<TableauRentreeDto>> {
    Ok(Json(
        s.ent
            .tableau_rentree_a(se.etablissement_id, se.user_id, &se.role, q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn clore(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ClotureSaisieDto>,
) -> Res<Json<ClotureDto>> {
    Ok(Json(
        s.ent
            .clore_annee_internat_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
