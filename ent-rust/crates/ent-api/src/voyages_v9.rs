//! Routes `/voyages/*` du lot V9 « sorties à l'étranger » (socle 42) : opposition ou interdiction de sortie du territoire,
//! pièces d'identité « vues », AST pré-remplie, dossier préfecture des élèves de pays tiers.
//!
//! Aucune règle ici : droits, états, cloisonnement, journal et signalements sont dans `ent-db` (`voyages_v9.rs`).
//! Aucune route n'envoie quoi que ce soit : la transmission à la préfecture est un geste humain tracé.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use base64::Engine;
use chrono::NaiveDate;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_db::voyages_v9::{
    CopieSaisie, DossierPrefecture, OppositionLevee, OppositionSaisie, OppositionVue,
    PieceVueSaisie, PiecesVuesEtat, PrefectureSaisie,
};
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
            "/voyages/{id}/participants/{pid}/opposition",
            get(oppositions).post(opposition_poser),
        )
        .route(
            "/voyages/{id}/participants/{pid}/opposition/levee",
            post(opposition_lever),
        )
        .route("/voyages/{id}/pieces-vues", get(pieces_vues))
        .route(
            "/voyages/{id}/participants/{pid}/copie-identite",
            get(copie_identite),
        )
        .route(
            "/voyages/{id}/participants/{pid}/pieces-vues",
            post(piece_vue_noter).layer(limite),
        )
        .route("/voyages/{id}/participants/{pid}/ast", get(ast_preparee))
        .route(
            "/voyages/famille/{id}/participants/{pid}/ast",
            get(ast_famille),
        )
        .route("/voyages/{id}/prefecture", get(prefecture))
        .route("/voyages/{id}/prefecture/pdf", get(prefecture_pdf))
        .route(
            "/voyages/{id}/prefecture/transmission",
            post(prefecture_transmettre),
        )
        .route(
            "/voyages/{id}/participants/{pid}/prefecture",
            put(prefecture_saisir).delete(prefecture_effacer),
        )
}

async fn oppositions(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<OppositionVue>>> {
    Ok(Json(
        s.ent
            .voyage_oppositions(&acteur(&session), id, pid)
            .await
            .map_err(map_db)?,
    ))
}

async fn opposition_poser(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<OppositionSaisie>,
) -> Res<(StatusCode, Json<Vec<OppositionVue>>)> {
    let v = s
        .ent
        .voyage_opposition_poser(&acteur(&session), id, pid, b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn opposition_lever(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<OppositionLevee>,
) -> Res<Json<Vec<OppositionVue>>> {
    Ok(Json(
        s.ent
            .voyage_opposition_lever(&acteur(&session), id, pid, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn pieces_vues(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PiecesVuesEtat>> {
    Ok(Json(
        s.ent
            .voyage_pieces_vues(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

/// Type de la pièce dont la copie est relue (`cni`, `passeport`, `titre_sejour`, `ast`, `piece_signataire`).
#[derive(Deserialize)]
struct CopieQuery {
    type_piece: String,
}

/// Relecture de la copie d'une pièce d'identité conservée : direction seulement, lecture tracée côté serveur.
async fn copie_identite(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Query(q): Query<CopieQuery>,
) -> Res<axum::response::Response> {
    let (nom, mime, octets) = s
        .ent
        .voyage_copie_identite_contenu(&acteur(&session), id, pid, &q.type_piece)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response_dyn(octets, &nom, &mime)
}

#[derive(Deserialize)]
struct PieceVueBody {
    type_piece: String,
    #[serde(default)]
    vue_le: Option<NaiveDate>,
    #[serde(default)]
    valable_jusqu_au: Option<NaiveDate>,
    /// Copie à conserver : refusée si l'établissement n'a pas coché le réglage. Absente par défaut.
    #[serde(default)]
    copie_nom: Option<String>,
    #[serde(default)]
    copie_base64: Option<String>,
}

async fn piece_vue_noter(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<PieceVueBody>,
) -> Res<(StatusCode, Json<PiecesVuesEtat>)> {
    let copie = match b.copie_base64.as_deref() {
        None => None,
        Some(b64) => {
            let contenu = base64::engine::general_purpose::STANDARD
                .decode(b64.trim())
                .map_err(|_| (StatusCode::BAD_REQUEST, "copie_base64 invalide".to_string()))?;
            Some(CopieSaisie {
                nom: b.copie_nom.unwrap_or_else(|| "piece.pdf".to_string()),
                contenu,
            })
        }
    };
    let saisie = PieceVueSaisie {
        type_piece: b.type_piece,
        vue_le: b.vue_le,
        valable_jusqu_au: b.valable_jusqu_au,
    };
    let v = s
        .ent
        .voyage_piece_vue_noter(&acteur(&session), id, pid, saisie, copie)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn ast_preparee(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_ast_preparee(&acteur(&session), id, pid)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}

async fn ast_famille(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_famille_ast(&acteur(&session), id, pid)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}

async fn prefecture(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierPrefecture>> {
    Ok(Json(
        s.ent
            .voyage_prefecture(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn prefecture_pdf(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_prefecture_pdf(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}

#[derive(Deserialize)]
struct TransmissionBody {
    /// Jour de la transmission ; aujourd'hui par défaut.
    #[serde(default)]
    transmis_le: Option<NaiveDate>,
}

async fn prefecture_transmettre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TransmissionBody>,
) -> Res<(StatusCode, Json<DossierPrefecture>)> {
    let d = s
        .ent
        .voyage_prefecture_transmettre(&acteur(&session), id, b.transmis_le)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn prefecture_saisir(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<PrefectureSaisie>,
) -> Res<Json<DossierPrefecture>> {
    Ok(Json(
        s.ent
            .voyage_prefecture_saisir(&acteur(&session), id, pid, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn prefecture_effacer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<DossierPrefecture>> {
    Ok(Json(
        s.ent
            .voyage_prefecture_effacer(&acteur(&session), id, pid)
            .await
            .map_err(map_db)?,
    ))
}
