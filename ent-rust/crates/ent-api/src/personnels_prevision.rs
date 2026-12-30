//! Routes de la préparation de l'année suivante (socle 6, lot P8, PRS-51, PRS-127 à PRS-132). Deux familles :
//!
//! * `/personnels/…` : direction, coordinateur de discipline (vœux et propositions), secrétariat (service dû, états) ;
//! * `/mes-voeux`, `/ma-prevision`, `/mon-service` : la personne connectée, sur elle-même seulement.
//!
//! L'autorité est `ent-db` (`personnels_prevision.rs`, `personnels_prevision_service.rs`).

use axum::extract::{Path, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::documents_signature::HorodatageAucun;
use ent_db::documents_signature_signer::ContexteSignature;
use ent_db::Acteur;
use ent_types::personnels_prevision::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::moteur_documents::MoteurDocuments;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/personnels/voeux/{annee}", get(voeux))
        .route("/personnels/voeux/{annee}/campagne", put(campagne))
        .route("/mes-voeux", get(mes_voeux))
        .route("/mes-voeux/{annee}", put(deposer))
        .route(
            "/personnels/scenarios/{annee}",
            get(scenarios).post(scenario_creer),
        )
        .route(
            "/personnels/scenarios/detail/{id}",
            get(scenario)
                .put(scenario_modifier)
                .delete(scenario_supprimer),
        )
        .route(
            "/personnels/scenarios/detail/{id}/proposition",
            post(scenario_proposer),
        )
        .route(
            "/personnels/scenarios/detail/{id}/arbitrage",
            post(scenario_arbitrer),
        )
        .route(
            "/personnels/prevision/{annee}",
            get(publication).post(publier),
        )
        .route("/ma-prevision", get(ma_prevision))
        .route("/personnels/service-du/{annee}", get(services_dus))
        .route(
            "/personnels/service-du/{annee}/{agent}",
            put(service_du_modifier),
        )
        .route(
            "/personnels/service-du/{annee}/{agent}/etat",
            post(etat_preparer),
        )
        .route("/mon-service", get(mon_service))
        .route("/mon-service/etats/{id}/pdf", get(etat_pdf))
        .route("/mon-service/etats/{id}/reserves", post(etat_reserves))
        .route("/mon-service/etats/{id}/signature/defi", post(etat_defi))
        .route("/mon-service/etats/{id}/signature", post(etat_signer))
        .route("/personnels/missions-remunerees/{annee}", get(missions))
        .route("/personnels/missions/{id}/remuneration", put(remuneration))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn voeux(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<VoeuxDto>> {
    s.ent
        .voeux_for_actor(se.etablissement_id, se.user_id, &se.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
    Json(b): Json<OuvrirCampagneBody>,
) -> Res<Json<CampagneVoeuxDto>> {
    s.ent
        .voeux_ouvrir_campagne_for_actor(se.etablissement_id, se.user_id, &se.role, annee, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_voeux(State(s): State<AppState>, se: EntSession) -> Res<Json<MesVoeuxDto>> {
    s.ent
        .mes_voeux_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
    Json(b): Json<DeposerVoeuxBody>,
) -> Res<Json<VoeuDto>> {
    s.ent
        .deposer_voeux_for_actor(se.etablissement_id, se.user_id, annee, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn scenarios(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<ScenariosDto>> {
    s.ent
        .scenarios_for_actor(se.etablissement_id, se.user_id, &se.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn scenario_creer(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
    Json(b): Json<CreerScenarioBody>,
) -> Res<(StatusCode, Json<ScenarioCreeDto>)> {
    let id = s
        .ent
        .scenario_creer_for_actor(se.etablissement_id, se.user_id, &se.role, annee, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(ScenarioCreeDto { id })))
}

async fn scenario(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ScenarioDto>> {
    s.ent
        .scenario_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn scenario_modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierScenarioBody>,
) -> Res<StatusCode> {
    s.ent
        .scenario_modifier_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn scenario_supprimer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .scenario_supprimer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn scenario_proposer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .scenario_proposer_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn scenario_arbitrer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArbitrerScenarioBody>,
) -> Res<Json<ArbitrageDto>> {
    s.ent
        .scenario_arbitrer_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publication(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<PublicationPrevisionDto>> {
    s.ent
        .publication_prevision_for_actor(se.etablissement_id, se.user_id, &se.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<PublicationPrevisionDto>> {
    s.ent
        .publier_prevision_for_actor(se.etablissement_id, se.user_id, &se.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ma_prevision(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MaPrevisionDto>>> {
    s.ent
        .ma_prevision_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn services_dus(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<ServicesDusDto>> {
    s.ent
        .services_dus_for_actor(se.etablissement_id, se.user_id, &se.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn service_du_modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path((annee, agent)): Path<(Uuid, Uuid)>,
    Json(b): Json<ServiceDuBody>,
) -> Res<Json<ServiceDuDto>> {
    s.ent
        .service_du_modifier_for_actor(se.etablissement_id, se.user_id, &se.role, annee, agent, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn etat_preparer(
    State(s): State<AppState>,
    se: EntSession,
    Path((annee, agent)): Path<(Uuid, Uuid)>,
) -> Res<Json<EtatServiceDto>> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .etat_service_preparer_for_actor(&acteur(&se), annee, agent, &ctx)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_service(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MonServiceDto>>> {
    s.ent
        .mon_service_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn etat_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let octets = s
        .ent
        .etat_service_pdf_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    let entetes: [(HeaderName, &'static str); 4] = [
        (header::CONTENT_TYPE, "application/pdf"),
        (
            header::CONTENT_DISPOSITION,
            "inline; filename=\"etat-de-service.pdf\"",
        ),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    Ok((entetes, octets))
}

async fn etat_reserves(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReservesBody>,
) -> Res<StatusCode> {
    s.ent
        .etat_service_reserves_for_actor(&acteur(&se), id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn etat_defi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DefiEtatServiceDto>> {
    let d = s
        .ent
        .etat_service_defi_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(Json(DefiEtatServiceDto {
        defi_id: d.defi_id,
        intention: d.intention,
        options: d.options,
    }))
}

async fn etat_signer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerEtatServiceBody>,
) -> Res<StatusCode> {
    let credential: ent_auth::PublicKeyCredential =
        serde_json::from_value(b.credential).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "réponse de passkey illisible".to_string(),
            )
        })?;
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .etat_service_signer_for_actor(&acteur(&se), id, b.defi_id, &credential, &ctx)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn missions(
    State(s): State<AppState>,
    se: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<MissionRemunereeDto>>> {
    s.ent
        .missions_remunerees_for_actor(se.etablissement_id, se.user_id, &se.role, annee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remuneration(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemunerationMissionBody>,
) -> Res<StatusCode> {
    s.ent
        .mission_remuneration_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
