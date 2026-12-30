//! Routes de l'arrivée enrichie (socle 6, lot P16, PRS-116 à PRS-118). Deux familles :
//!
//! * `/personnels/agents/…`, `/personnels/engagements/…`, `/personnels/dossier-arrivee/…` : gestion des personnels ;
//! * `/personnels/moi/…` : la personne connectée, sur elle-même (et la direction pour sa propre signature). Ces routes restent
//!   ouvertes avant le premier jour (`auth::PREFIXE_ARRIVEE_MOI`).
//!
//! L'autorité est `ent-db` (`personnels_installation.rs`).

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, HeaderName, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_db::documents_signature::HorodatageAucun;
use ent_db::documents_signature_signer::ContexteSignature;
use ent_db::Acteur;
use ent_types::personnels_installation::*;
use ent_types::personnels_prevision::{DefiEtatServiceDto, SignerEtatServiceBody};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::moteur_documents::MoteurDocuments;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    // Le module Documents borne le dépôt à 45 Mo d'octets ; en base64, un tiers de plus.
    let depot = DefaultBodyLimit::max(ent_db::documents_pieces::DEPOT_MAX / 3 * 4 + 64 * 1024);
    Router::new()
        .route("/personnels/engagements/{id}/installation", post(installer))
        .route("/personnels/agents/{id}/dossier-arrivee", get(dossier))
        .route(
            "/personnels/agents/{id}/dossier-arrivee/demandes",
            post(demander),
        )
        .route(
            "/personnels/dossier-arrivee/demandes/{id}/annulation",
            post(annuler),
        )
        .route("/personnels/dossier-arrivee/pieces/{id}", get(piece))
        .route(
            "/personnels/dossier-arrivee/pieces/{id}/controle",
            post(controler),
        )
        .route("/personnels/moi/dossier-arrivee", get(mon_dossier))
        .route(
            "/personnels/moi/dossier-arrivee/demandes/{id}/depot",
            post(deposer).layer(depot),
        )
        .route("/personnels/moi/dossier-arrivee/pieces/{id}", get(piece))
        .route("/personnels/moi/installations/{id}/pdf", get(pv_pdf))
        .route(
            "/personnels/moi/installations/{id}/signature/defi",
            post(pv_defi),
        )
        .route(
            "/personnels/moi/installations/{id}/signature",
            post(pv_signer),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn exiger_la_mienne(
    s: &AppState,
    se: &EntSession,
    piece: Option<Uuid>,
    pv: Option<Uuid>,
) -> Res<()> {
    if se.portee == ent_db::PorteeSession::Arrivee {
        s.ent
            .exiger_mon_arrivee(&acteur(se), piece, pv)
            .await
            .map_err(map_db)?;
    }
    Ok(())
}

fn pdf(octets: Vec<u8>, nom: &'static str) -> impl IntoResponse {
    let entetes: [(HeaderName, &'static str); 4] = [
        (header::CONTENT_TYPE, "application/pdf"),
        (header::CONTENT_DISPOSITION, nom),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
    ];
    (entetes, octets)
}

async fn installer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InstallerBody>,
) -> Res<Json<DossierArriveeDto>> {
    let m = MoteurDocuments::depuis_env();
    let ctx = ContexteSignature {
        moteur: m.moteur(),
        horodatage: &HorodatageAucun,
    };
    s.ent
        .installer_agent_for_actor(&acteur(&se), id, &b, &ctx)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierArriveeDto>> {
    s.ent
        .dossier_arrivee_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mon_dossier(State(s): State<AppState>, se: EntSession) -> Res<Json<DossierArriveeDto>> {
    s.ent
        .mon_dossier_arrivee_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn demander(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemanderPiecesBody>,
) -> Res<Json<DossierArriveeDto>> {
    s.ent
        .demander_pieces_arrivee_for_actor(&acteur(&se), id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .annuler_demande_arrivee_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerPieceArriveeBody>,
) -> Res<StatusCode> {
    let fichiers = b
        .fichiers_base64
        .iter()
        .map(|f| base64::engine::general_purpose::STANDARD.decode(f.trim()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| (StatusCode::BAD_REQUEST, "fichier illisible".to_string()))?;
    s.ent
        .deposer_piece_arrivee_for_actor(&acteur(&se), id, fichiers)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn piece(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    exiger_la_mienne(&s, &se, Some(id), None).await?;
    let p = s
        .ent
        .lire_piece_arrivee_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(pdf(p.octets, "inline; filename=\"piece.pdf\""))
}

async fn controler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ControlerPieceArriveeBody>,
) -> Res<Json<DossierArriveeDto>> {
    s.ent
        .controler_piece_arrivee_for_actor(&acteur(&se), id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn pv_pdf(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    exiger_la_mienne(&s, &se, None, Some(id)).await?;
    let octets = s
        .ent
        .installation_pdf_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(pdf(
        octets,
        "inline; filename=\"proces-verbal-installation.pdf\"",
    ))
}

async fn pv_defi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DefiEtatServiceDto>> {
    let d = s
        .ent
        .installation_defi_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(Json(DefiEtatServiceDto {
        defi_id: d.defi_id,
        intention: d.intention,
        options: d.options,
    }))
}

async fn pv_signer(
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
        .installation_signer_for_actor(&acteur(&se), id, b.defi_id, &credential, &ctx)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
