//! Routes des mandats SEPA (socle 25, lot P2). Préfixe `/paiements/mandats`. L'autorité est `ent-db`
//! (`paiements_mandats.rs`) : création par le payeur seulement, signature par le signataire, droits de la comptabilité
//! (`facturation.gerer`), cloisonnement par établissement, journal. Aucun IBAN complet n'est rendu.
//! Types : `ent_types::paiements_mandats`.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_mandats::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let up = ent_db::upload::PolitiqueFichiers::depuis_env();
    let corps_fichier =
        DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    Router::new()
        .route(
            "/paiements/mandats/scan",
            post(deposer_scan).layer(corps_fichier),
        )
        .route("/paiements/mandats/payeurs", get(payeurs))
        .route("/paiements/mandats", get(lister).post(creer))
        .route("/paiements/mandats/papier", post(papier))
        .route("/paiements/mandats/caducite", post(caducite))
        .route("/paiements/mandats/{id}/avenant", post(avenant))
        .route(
            "/paiements/mandats/{id}/signature/demarrage",
            post(demarrer),
        )
        .route("/paiements/mandats/{id}/signature", post(signer))
        .route("/paiements/mandats/{id}/controle", post(controler))
        .route("/paiements/mandats/{id}/suspension", post(suspendre))
        .route("/paiements/mandats/{id}/reactivation", post(reactiver))
        .route("/paiements/mandats/{id}/revocation", post(revoquer))
        .route("/paiements/mandats/{id}/invitation", post(inviter))
        .route("/paiements/mandats/{id}/preuve", get(preuve))
}

#[derive(Deserialize)]
struct Filtre {
    foyer_id: Option<Uuid>,
}

#[derive(Deserialize, Default)]
struct MotifFacultatif {
    #[serde(default)]
    motif: Option<String>,
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<Json<Vec<MandatDto>>> {
    s.ent
        .mandats_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerMandatBody>,
) -> Res<(StatusCode, Json<MandatDto>)> {
    s.ent
        .creer_mandat_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn papier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SaisirMandatPapierBody>,
) -> Res<(StatusCode, Json<MandatDto>)> {
    s.ent
        .saisir_mandat_papier_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FoyerRequis {
    foyer_id: Uuid,
}

async fn payeurs(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FoyerRequis>,
) -> Res<Json<Vec<PayeurFoyerDto>>> {
    s.ent
        .payeurs_du_foyer_for_actor(se.etablissement_id, se.user_id, &se.role, f.foyer_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deposer_scan(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ScanMandatBody>,
) -> Res<(StatusCode, Json<ScanMandatDto>)> {
    use base64::Engine;
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let fichier = ent_db::cahier::FichierDepot {
        nom: b.nom,
        mime_type: b.mime_type,
        contenu,
    };
    s.ent
        .deposer_scan_mandat_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.foyer_id,
            fichier,
        )
        .await
        .map(|document_id| (StatusCode::CREATED, Json(ScanMandatDto { document_id })))
        .map_err(map_db)
}

async fn caducite(State(s): State<AppState>, se: EntSession) -> Res<Json<CaducitesDto>> {
    s.ent
        .rendre_mandats_caducs_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn avenant(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvenantBody>,
) -> Res<(StatusCode, Json<MandatDto>)> {
    s.ent
        .avenant_mandat_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn demarrer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DefiMandatDto>> {
    s.ent
        .demarrer_signature_mandat_for_actor(se.etablissement_id, se.user_id, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SignerMandatBody>,
) -> Res<Json<MandatDto>> {
    let cred: ent_auth::PublicKeyCredential =
        serde_json::from_value(b.credential).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "assertion de passkey invalide".to_string(),
            )
        })?;
    s.ent
        .signer_mandat_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.defi_id,
            &cred,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn controler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MandatDto>> {
    s.ent
        .controler_mandat_papier_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suspendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<MandatDto>> {
    s.ent
        .suspendre_mandat_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reactiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<Json<MandatDto>> {
    s.ent
        .reactiver_mandat_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifFacultatif>,
) -> Res<Json<MandatDto>> {
    s.ent
        .revoquer_mandat_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.motif.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn inviter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MandatDto>> {
    s.ent
        .inviter_a_resigner_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preuve(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PreuveMandatDto>> {
    s.ent
        .preuve_mandat_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
