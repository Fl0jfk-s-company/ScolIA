//! Routes de l'IBAN de remboursement saisi et des lots de virements sortants (socle 25, lot P7b) : préfixes
//! `/paiements/mes-ibans`, `/paiements/mes-credits/{id}/remboursement-iban` et `/paiements/lots-remboursement`. L'autorité est
//! `ent-db` (`paiements_virements.rs`) : payeur seul pour l'IBAN, signature par passkey, lot en double validation (même moteur que
//! le socle 48), cloisonnement par établissement, journal. Aucun IBAN complet n'est rendu. Types : `ent_types::paiements_virements`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::comptabilite_achats::{FichierVirementDto, RemettreLotBody, ValiderLotBody};
use ent_types::paiements_recouvrement::RemboursementFamilleDto;
use ent_types::paiements_virements::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/mes-ibans", get(ibans).post(declarer))
        .route(
            "/paiements/mes-ibans/{id}/signature/demarrage",
            post(demarrer),
        )
        .route("/paiements/mes-ibans/{id}/signature", post(signer))
        .route("/paiements/mes-ibans/{id}/retrait", post(retirer))
        .route(
            "/paiements/mes-credits/{id}/remboursement-iban",
            post(demander),
        )
        .route("/paiements/lots-remboursement", get(lots).post(preparer))
        .route("/paiements/lots-remboursement/{id}", get(lot))
        .route(
            "/paiements/lots-remboursement/{id}/soumission",
            post(soumettre),
        )
        .route(
            "/paiements/lots-remboursement/{id}/validation",
            post(valider),
        )
        .route("/paiements/lots-remboursement/{id}/fichier", get(fichier))
        .route("/paiements/lots-remboursement/{id}/remise", post(remettre))
        .route(
            "/paiements/lots-remboursement/{id}/annulation",
            post(annuler),
        )
}

async fn ibans(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<IbanSaisiDto>>> {
    s.ent
        .ibans_famille_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn declarer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeclarerIbanBody>,
) -> Res<(StatusCode, Json<IbanSaisiDto>)> {
    s.ent
        .declarer_iban_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn demarrer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DefiSignatureDto>> {
    s.ent
        .demarrer_signature_iban_for_actor(se.etablissement_id, se.user_id, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerBody>,
) -> Res<Json<IbanSaisiDto>> {
    let cred: ent_auth::PublicKeyCredential = serde_json::from_value(b.credential.clone())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "assertion de passkey invalide".to_string(),
            )
        })?;
    s.ent
        .signer_iban_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b, &cred)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .retirer_iban_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderRemboursementIbanBody>,
) -> Res<(StatusCode, Json<RemboursementFamilleDto>)> {
    s.ent
        .demander_remboursement_iban_famille(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn lots(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LotRemboursementDto>>> {
    s.ent
        .lots_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotRemboursementDto>> {
    s.ent
        .lot_remboursement_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PreparerLotRemboursementBody>,
) -> Res<(StatusCode, Json<LotRemboursementDto>)> {
    s.ent
        .preparer_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn soumettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LotRemboursementDto>> {
    s.ent
        .soumettre_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ValiderLotBody>,
) -> Res<Json<LotRemboursementDto>> {
    s.ent
        .valider_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fichier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichierVirementDto>> {
    s.ent
        .fichier_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remettre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    b: Option<Json<RemettreLotBody>>,
) -> Res<Json<LotRemboursementDto>> {
    let b = b.map(|b| b.0).unwrap_or_default();
    s.ent
        .remettre_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerLotRemboursementsBody>,
) -> Res<Json<LotRemboursementDto>> {
    s.ent
        .annuler_lot_remboursements_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}
