//! Espace famille d'une sortie (migration 6939) : page d'information, pièces demandées, panier-repas, téléphone.
//! Droits, types de fichiers et cloisonnement sont dans `ent-db` (`voyages_familles.rs`).

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use base64::Engine;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_types::voyages_familles::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let limite = DefaultBodyLimit::max(
        PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Document),
    );
    Router::new()
        // Organisateur
        .route("/voyages/{id}/espace-famille", get(gestion))
        .route(
            "/voyages/{id}/espace-famille/information",
            put(ecrire_information),
        )
        .route("/voyages/{id}/pieces-demandees", post(demander_piece))
        .route(
            "/voyages/{id}/pieces-demandees/{piece}/retrait",
            post(retirer_piece),
        )
        .route("/voyages/{id}/pieces-deposees/{depot}", get(lire_depot))
        // Famille
        .route("/voyages-familles/{id}", get(page))
        .route(
            "/voyages-familles/{id}/enfants/{participant}/reponse",
            put(repondre),
        )
        .route(
            "/voyages-familles/{id}/enfants/{participant}/pieces/{piece}",
            get(relire_piece).put(deposer).layer(limite),
        )
}

/// Type MIME servi : liste fermée des types acceptés au dépôt.
fn mime_servi(m: &str) -> &'static str {
    match m {
        "application/pdf" => "application/pdf",
        "image/jpeg" => "image/jpeg",
        "image/png" => "image/png",
        _ => "application/octet-stream",
    }
}

async fn gestion(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GestionFamilleDto>> {
    Ok(Json(
        s.ent
            .voyage_familles_gestion(&acteur(&se), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn ecrire_information(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InfoFamilleDto>,
) -> Res<StatusCode> {
    s.ent
        .voyage_info_famille_ecrire(&acteur(&se), id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn demander_piece(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PieceDemandeeSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .voyage_piece_demander(&acteur(&se), id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retirer_piece(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, piece)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .voyage_piece_retirer(&acteur(&se), id, piece)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lire_depot(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, depot)): Path<(Uuid, Uuid)>,
) -> Res<Response> {
    let (nom, mime, octets) = s
        .ent
        .voyage_piece_depot_contenu(&acteur(&se), id, depot)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, mime_servi(&mime))
}

async fn page(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PageFamilleDto>> {
    Ok(Json(
        s.ent
            .voyage_famille_page(&acteur(&se), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn repondre(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, participant)): Path<(Uuid, Uuid)>,
    Json(b): Json<ReponseFamilleDto>,
) -> Res<StatusCode> {
    s.ent
        .voyage_famille_repondre(&acteur(&se), id, participant, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn deposer(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, participant, piece)): Path<(Uuid, Uuid, Uuid)>,
    Json(b): Json<DepotSaisieDto>,
) -> Res<StatusCode> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    s.ent
        .voyage_famille_deposer(&acteur(&se), id, participant, piece, &b.nom, &contenu)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn relire_piece(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, participant, piece)): Path<(Uuid, Uuid, Uuid)>,
) -> Res<Response> {
    let (nom, mime, octets) = s
        .ent
        .voyage_famille_piece_contenu(&acteur(&se), id, participant, piece)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, mime_servi(&mime))
}
