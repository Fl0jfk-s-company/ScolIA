//! Routes du recouvrement et des remboursements (socle 25, lots P6a et P7) : préfixes `/paiements/situations`,
//! `/paiements/alertes-prescription`, `/paiements/credits`, `/paiements/remboursements`, `/paiements/mes-credits`. L'autorité est
//! `ent-db` (`paiements_recouvrement.rs`) : droits (lecture, gestion, N3), cloisonnement par foyer payeur, journal. Aucun IBAN en clair.
//! Types : `ent_types::paiements_recouvrement`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_recouvrement::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/paiements/situations",
            get(situations).post(ouvrir_situation),
        )
        .route("/paiements/situations/{id}/cloture", post(clore_situation))
        .route("/paiements/alertes-prescription", get(alertes))
        .route("/paiements/credits", get(credits).post(creer_credit))
        .route("/paiements/cautions/declarations", post(declarer_caution))
        .route("/paiements/cautions/declarations/{id}/annulation", post(annuler_declaration))
        .route("/paiements/cautions/{foyer}", get(caution_foyer))
        .route("/paiements/credits/reprise", post(reprise))
        .route("/paiements/credits/dormants", post(dormants))
        .route("/paiements/credits/{id}/validation", post(valider_credit))
        .route("/paiements/credits/{id}/remboursement", post(demander))
        .route("/paiements/bourses-a-verser", get(bourses_a_verser).post(verser_bourse))
        .route("/paiements/remboursements", get(remboursements))
        .route("/paiements/remboursements/{id}/validation", post(valider))
        .route("/paiements/remboursements/{id}/remise", post(remettre))
        .route("/paiements/remboursements/{id}/execution", post(executer))
        .route("/paiements/remboursements/{id}/annulation", post(annuler))
        .route("/paiements/remboursements/{id}/rejet", post(rejeter))
        .route("/paiements/mes-credits", get(mes_credits))
        .route("/paiements/mes-credits/{id}/imputation", post(imputer))
        .route(
            "/paiements/mes-credits/{id}/remboursement",
            post(demander_famille),
        )
}

#[derive(Deserialize)]
struct FiltreSituations {
    foyer_id: Option<Uuid>,
    #[serde(default)]
    ouvertes: bool,
}

#[derive(Deserialize)]
struct FiltreCredits {
    foyer_id: Option<Uuid>,
    #[serde(default)]
    avec_reste: bool,
}

#[derive(Deserialize)]
struct FiltreRemb {
    statut: Option<String>,
}

#[derive(Deserialize)]
struct FoyerBody {
    foyer_id: Uuid,
}

async fn situations(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreSituations>,
) -> Res<Json<Vec<SituationDto>>> {
    s.ent
        .situations_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            f.foyer_id,
            f.ouvertes,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ouvrir_situation(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<OuvrirSituationBody>,
) -> Res<(StatusCode, Json<SituationDto>)> {
    s.ent
        .ouvrir_situation_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn clore_situation(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CloreSituationBody>,
) -> Res<Json<SituationDto>> {
    s.ent
        .clore_situation_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn alertes(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<AlertePrescriptionDto>>> {
    s.ent
        .alertes_prescription_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn credits(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreCredits>,
) -> Res<Json<Vec<CreditDto>>> {
    s.ent
        .credits_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            f.foyer_id,
            f.avec_reste,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_credit(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerCreditBody>,
) -> Res<(StatusCode, Json<CreditDto>)> {
    s.ent
        .creer_credit_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn caution_foyer(State(s): State<AppState>, se: EntSession, Path(foyer): Path<Uuid>) -> Res<Json<CautionFoyerDto>> {
    s.ent
        .caution_foyer_for_actor(se.etablissement_id, se.user_id, &se.role, foyer)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_declaration(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerCautionBody>,
) -> Res<Json<CautionFoyerDto>> {
    s.ent
        .annuler_declaration_caution_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer_caution(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeclarerCautionBody>,
) -> Res<(StatusCode, Json<CautionFoyerDto>)> {
    s.ent
        .declarer_caution_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn reprise(State(s): State<AppState>, se: EntSession) -> Res<Json<RapportCreditsDto>> {
    s.ent
        .ouvrir_credits_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dormants(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<FoyerBody>,
) -> Res<Json<Vec<CreditDto>>> {
    s.ent
        .marquer_credits_dormants_for_actor(se.etablissement_id, se.user_id, &se.role, b.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider_credit(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CreditDto>> {
    s.ent
        .valider_credit_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn bourses_a_verser(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<BourseAVerserDto>>> {
    s.ent
        .bourses_a_verser_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn verser_bourse(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<VerserBourseBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    s.ent
        .verser_bourse_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|id| (StatusCode::CREATED, Json(id)))
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderRemboursementBody>,
) -> Res<(StatusCode, Json<RemboursementDto>)> {
    s.ent
        .demander_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn remboursements(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreRemb>,
) -> Res<Json<Vec<RemboursementDto>>> {
    s.ent
        .remboursements_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            f.statut.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RemboursementDto>> {
    s.ent
        .valider_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemettreRemboursementBody>,
) -> Res<Json<RemboursementDto>> {
    s.ent
        .remettre_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn executer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ExecuterRemboursementBody>,
) -> Res<Json<RemboursementDto>> {
    s.ent
        .executer_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerRemboursementBody>,
) -> Res<Json<RemboursementDto>> {
    s.ent
        .annuler_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rejeter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RejeterRemboursementBody>,
) -> Res<Json<RemboursementDto>> {
    s.ent
        .rejeter_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_credits(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<CreditFamilleDto>>> {
    s.ent
        .credits_famille_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn imputer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ImputerCreditBody>,
) -> Res<Json<ImputationDto>> {
    s.ent
        .imputer_credit_famille(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander_famille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderRemboursementBody>,
) -> Res<(StatusCode, Json<RemboursementFamilleDto>)> {
    s.ent
        .demander_remboursement_famille(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}
