//! Socle 43, PS5, PS9 et PS10 : transport adapté, export pour l'autorité organisatrice, dernier car, convention et
//! suivi du partenaire, covoiturage, fil d'information, indicateurs. L'autorité est `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::periscolaire_services::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/transports/adaptes", get(adaptes).post(creer_adapte))
        .route("/transports/adaptes/{id}/cloture", post(clore_adapte))
        .route("/transports/export-autorite.csv", get(export_autorite))
        .route(
            "/transports/dernier-car",
            get(dernier_car).post(prevenir_dernier_car),
        )
        .route("/services/infos", get(infos).post(publier_info))
        .route("/services/infos/{id}", delete(retirer_info))
        .route("/services/indicateurs", get(indicateurs))
        .route("/famille/services/infos", get(infos_famille))
        .route(
            "/famille/covoiturage",
            get(covoiturage)
                .post(publier_annonce)
                .delete(retirer_annonce),
        )
        .route("/famille/covoiturage/annonces/{id}/demande", post(demander))
        .route("/famille/covoiturage/contacts/{id}/reponse", post(repondre))
        .route("/partenariats-conventions", get(conventions))
        .route(
            "/partenariats/{id}/convention",
            post(enregistrer_convention),
        )
        .route(
            "/partenariats/{id}/acces",
            post(creer_acces).delete(revoquer_acces),
        )
        // Public : le code est dans le corps, jamais dans l'adresse.
        .route("/offres-partenaires-suivi", post(suivi_partenaire))
}

#[derive(Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct OrganisateurQuery {
    organisateur: String,
}

#[derive(Deserialize)]
struct EtabQuery {
    #[serde(default)]
    etablissement_id: Option<Uuid>,
}

async fn adaptes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<TransportAdapteDto>>> {
    s.ent
        .transports_adaptes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_adapte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<TransportAdapteBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .creer_transport_adapte_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn clore_adapte(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .clore_transport_adapte_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn export_autorite(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<OrganisateurQuery>,
) -> Res<impl IntoResponse> {
    let csv = s
        .ent
        .export_autorite_transport_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &q.organisateur,
        )
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"transports-autorite.csv\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        csv,
    ))
}

async fn dernier_car(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<DernierCarDto>>> {
    s.ent
        .dernier_car_for_actor(se.etablissement_id, se.user_id, &se.role, q.jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn prevenir_dernier_car(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PrevenirDernierCarBody>,
) -> Res<Json<PrevenusDto>> {
    s.ent
        .prevenir_dernier_car_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn infos(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<InfoServiceDto>>> {
    s.ent
        .infos_service_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier_info(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<InfoServiceBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .publier_info_service_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn retirer_info(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_info_service_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn indicateurs(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<IndicateursServicesDto>> {
    s.ent
        .indicateurs_services_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn infos_famille(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<InfoServiceDto>>> {
    s.ent
        .infos_service_famille_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn covoiturage(State(s): State<AppState>, se: EntSession) -> Res<Json<CovoiturageDto>> {
    s.ent
        .covoiturage_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier_annonce(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AnnonceCovoitBody>,
) -> Res<StatusCode> {
    s.ent
        .publier_annonce_covoit_for_actor(se.etablissement_id, se.user_id, &b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn retirer_annonce(State(s): State<AppState>, se: EntSession) -> Res<StatusCode> {
    s.ent
        .retirer_annonce_covoit_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .demander_contact_covoit_for_actor(se.etablissement_id, se.user_id, id)
        .await
        .map(|_| StatusCode::CREATED)
        .map_err(map_db)
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseContactBody>,
) -> Res<StatusCode> {
    s.ent
        .repondre_contact_covoit_for_actor(se.etablissement_id, se.user_id, id, &b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn conventions(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ConventionDto>>> {
    s.ent
        .part_conventions(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn enregistrer_convention(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConventionBody>,
) -> Res<StatusCode> {
    s.ent
        .part_convention_enregistrer(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn creer_acces(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<AccesPartenaireDto>)> {
    s.ent
        .part_acces_creer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn revoquer_acces(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .part_acces_revoquer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn suivi_partenaire(
    State(s): State<AppState>,
    t: TenantHote,
    Query(q): Query<EtabQuery>,
    Json(b): Json<SuiviPartenaireBody>,
) -> Res<Json<SuiviPartenaireDto>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    s.ent
        .part_suivi_partenaire(e, &b.jeton)
        .await
        .map(Json)
        .map_err(map_db)
}
