//! Routes des remboursements et crédits (socle 25, lot P7). Préfixe `/paiements/remboursements`. L'autorité est `ent-db`
//! (`paiements_remboursements.rs`) : propositions jamais virées seules, choix du payeur seul, IBAN saisi signé par passkey,
//! lot sortant en double validation (même moteur que le socle 48), cloisonnement par établissement, journal. Aucun IBAN complet
//! n'est rendu. Types : `ent_types::paiements_remboursements` ; corps du lot : `ent_types::comptabilite_achats`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::comptabilite_achats::{AnnulerLotBody, FichierVirementDto, RemettreLotBody, ValiderLotBody};
use ent_types::paiements_recouvrement::{DefiSignatureDto, SignerBody};
use ent_types::paiements_remboursements::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/remboursements", get(lister))
        .route("/paiements/remboursements/balayage", post(balayage))
        .route("/paiements/remboursements/credit", post(credit))
        .route("/paiements/remboursements/lots", get(lots).post(preparer_lot))
        .route("/paiements/remboursements/lots/{id}", get(lot))
        .route("/paiements/remboursements/lots/{id}/soumission", post(soumettre_lot))
        .route("/paiements/remboursements/lots/{id}/validation", post(valider_lot))
        .route("/paiements/remboursements/lots/{id}/fichier", get(fichier_lot))
        .route("/paiements/remboursements/lots/{id}/remise", post(remettre_lot))
        .route("/paiements/remboursements/lots/{id}/annulation", post(annuler_lot))
        .route("/paiements/remboursements/{id}/choix", post(choisir))
        .route("/paiements/remboursements/{id}/refus", post(refuser))
        .route("/paiements/remboursements/{id}/annulation", post(annuler))
        .route("/paiements/remboursements/{id}/cheque", post(cheque))
        .route("/paiements/remboursements/{id}/signature/demarrage", post(demarrer))
        .route("/paiements/remboursements/{id}/signature", post(signer))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Option<Uuid>,
    etat: Option<String>,
}

#[derive(Deserialize, Default)]
struct MotifFacultatif {
    #[serde(default)]
    motif: Option<String>,
}

#[derive(Deserialize, Default)]
struct ReferenceFacultative {
    #[serde(default)]
    reference: Option<String>,
}

async fn lister(State(s): State<AppState>, se: EntSession, Query(f): Query<Filtre>) -> Res<Json<Vec<RemboursementDto>>> {
    s.ent.remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id, f.etat.as_deref()).await.map(Json).map_err(map_db)
}

async fn balayage(State(s): State<AppState>, se: EntSession) -> Res<Json<BalayageRemboursementsDto>> {
    s.ent.proposer_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn credit(State(s): State<AppState>, se: EntSession, Json(b): Json<ProposerCreditBody>) -> Res<(StatusCode, Json<RemboursementDto>)> {
    s.ent.proposer_credit_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn choisir(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<ChoisirRemboursementBody>) -> Res<Json<RemboursementDto>> {
    s.ent.choisir_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn refuser(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<MotifFacultatif>>) -> Res<Json<RemboursementDto>> {
    let m = b.map(|b| b.0).unwrap_or_default();
    s.ent.refuser_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, m.motif.as_deref()).await.map(Json).map_err(map_db)
}

async fn annuler(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<MotifFacultatif>) -> Res<Json<RemboursementDto>> {
    s.ent.annuler_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.motif.as_deref()).await.map(Json).map_err(map_db)
}

async fn cheque(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<ReferenceFacultative>>) -> Res<Json<RemboursementDto>> {
    let r = b.map(|b| b.0).unwrap_or_default();
    s.ent.remettre_cheque_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, r.reference.as_deref()).await.map(Json).map_err(map_db)
}

async fn demarrer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<DefiSignatureDto>> {
    s.ent.demarrer_signature_remboursement_for_actor(se.etablissement_id, se.user_id, id).await.map(Json).map_err(map_db)
}

async fn signer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<SignerBody>) -> Res<Json<RemboursementDto>> {
    let cred: ent_auth::PublicKeyCredential =
        serde_json::from_value(b.credential.clone()).map_err(|_| (StatusCode::BAD_REQUEST, "assertion de passkey invalide".to_string()))?;
    s.ent.signer_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b, &cred).await.map(Json).map_err(map_db)
}

async fn lots(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LotRemboursementDto>>> {
    s.ent.lots_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<LotRemboursementDto>> {
    s.ent.lot_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn preparer_lot(State(s): State<AppState>, se: EntSession, Json(b): Json<PreparerLotRemboursementBody>) -> Res<(StatusCode, Json<LotRemboursementDto>)> {
    s.ent.preparer_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn soumettre_lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<LotRemboursementDto>> {
    s.ent.soumettre_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn valider_lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<ValiderLotBody>) -> Res<Json<LotRemboursementDto>> {
    s.ent.valider_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn fichier_lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<FichierVirementDto>> {
    s.ent.fichier_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn remettre_lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, b: Option<Json<RemettreLotBody>>) -> Res<Json<LotRemboursementDto>> {
    let b = b.map(|b| b.0).unwrap_or_default();
    s.ent.remettre_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn annuler_lot(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<AnnulerLotBody>) -> Res<Json<LotRemboursementDto>> {
    s.ent.annuler_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}
