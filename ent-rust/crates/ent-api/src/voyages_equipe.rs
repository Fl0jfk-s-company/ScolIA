//! Routes côté équipe d'une sortie : fichiers joints au dossier, export du suivi des signatures et message
//! libre au transporteur. Aucune règle ici : droits, états et journal sont dans `ent-db`.

use axum::extract::{DefaultBodyLimit, Path, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_db::voyages_equipe::{CarteAssistance, PiecesJointes};
use ent_db::voyages_prestataires_repo::{MessageTransporteurApercu, MessageTransporteurSaisie};
use serde::Deserialize;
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
        .route(
            "/voyages/{id}/pieces-jointes",
            get(lister).post(ajouter).layer(limite),
        )
        .route(
            "/voyages/{id}/pieces-jointes/{pid}",
            delete(retirer).get(lire),
        )
        .route("/voyages/{id}/dossier.zip", get(dossier_zip))
        .route(
            "/voyages/{id}/carte-assistance",
            get(carte).put(carte_deposer).layer(DefaultBodyLimit::max(
                PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Document),
            )),
        )
        .route("/voyages/{id}/carte-assistance/fichier", get(carte_lire))
        .route("/voyages/{id}/suivi-signatures.csv", get(suivi_csv))
        .route(
            "/voyages/{id}/message-transporteur/apercu",
            post(message_apercu),
        )
        .route("/voyages/{id}/message-transporteur", post(message_envoyer))
}

async fn lister(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PiecesJointes>> {
    Ok(Json(
        s.ent
            .voyage_pieces_jointes(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct PieceBody {
    categorie: String,
    nom: String,
    #[serde(default)]
    mime_type: Option<String>,
    contenu_base64: String,
}

async fn ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PieceBody>,
) -> Res<(StatusCode, Json<PiecesJointes>)> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let v = s
        .ent
        .voyage_piece_jointe_ajouter(
            &acteur(&session),
            id,
            &b.categorie,
            &b.nom,
            b.mime_type.as_deref(),
            &contenu,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<PiecesJointes>> {
    Ok(Json(
        s.ent
            .voyage_piece_jointe_retirer(&acteur(&session), id, pid)
            .await
            .map_err(map_db)?,
    ))
}

async fn lire(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_piece_jointe_lire(&acteur(&session), id, pid)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/octet-stream")
}

async fn dossier_zip(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_dossier_zip(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/zip")
}

async fn carte(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CarteAssistance>> {
    Ok(Json(
        s.ent
            .voyage_carte_assistance(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct CarteBody {
    nom: String,
    #[serde(default)]
    mime_type: Option<String>,
    contenu_base64: String,
}

async fn carte_deposer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CarteBody>,
) -> Res<Json<CarteAssistance>> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let v = s
        .ent
        .voyage_carte_assistance_deposer(
            &acteur(&session),
            id,
            &b.nom,
            b.mime_type.as_deref(),
            &contenu,
        )
        .await
        .map_err(map_db)?;
    Ok(Json(v))
}

async fn carte_lire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_carte_assistance_lire(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/octet-stream")
}

async fn suivi_csv(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let csv = s
        .ent
        .voyage_suivi_signatures_csv(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"suivi-signatures.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}

async fn message_apercu(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MessageTransporteurSaisie>,
) -> Res<Json<MessageTransporteurApercu>> {
    Ok(Json(
        s.ent
            .voyage_message_transporteur_apercu(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn message_envoyer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MessageTransporteurSaisie>,
) -> Res<Json<MessageTransporteurApercu>> {
    Ok(Json(
        s.ent
            .voyage_message_transporteur_envoyer(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}
