//! Échéances du bâtiment : routes JSON, pièces et registre PDF ; les droits sont tenus par `ent-db`.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::middleware::map_response;
use axum::response::Response;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use chrono::NaiveDate;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_db::Acteur;
use ent_types::batiment::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<Json<T>, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let limite = DefaultBodyLimit::max(
        PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::Document),
    );
    Router::new()
        .route("/batiment/controles", get(tableau).post(creer))
        .route("/batiment/controles/{id}", get(detail).put(modifier))
        .route("/batiment/controles/{id}/passages", post(passage))
        .route(
            "/batiment/controles/{id}/pieces",
            post(piece_ajouter).layer(limite),
        )
        .route("/batiment/modeles", get(modeles))
        .route("/batiment/modeles/appliquer", post(appliquer))
        .route("/batiment/reserves/{id}/lever", post(lever))
        .route("/batiment/reserves/{id}/intervention", post(intervention))
        .route(
            "/batiment/pieces/{id}",
            get(piece_lire).delete(piece_retirer),
        )
        .route("/batiment/registre.pdf", get(registre))
        .layer(map_response(sans_cache))
}

async fn sans_cache(mut r: Response) -> Response {
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn acteur(s: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: s.etablissement_id,
        user_id: s.user_id,
        role: &s.role,
    }
}

#[derive(Deserialize)]
struct Filtre {
    etat: Option<String>,
    batiment: Option<Uuid>,
}

async fn tableau(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<Filtre>,
) -> Res<BatimentTableauDto> {
    s.ent
        .batiment_tableau_for_actor(&acteur(&se), f.etat.as_deref(), f.batiment)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn detail(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ControleDetailDto> {
    s.ent
        .batiment_controle_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ControleBody>,
) -> Res<ControleDto> {
    s.ent
        .batiment_creer_for_actor(&acteur(&se), &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ControleBody>,
) -> Res<ControleDto> {
    s.ent
        .batiment_modifier_for_actor(&acteur(&se), id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modeles(State(s): State<AppState>, se: EntSession) -> Res<Vec<ModeleControleDto>> {
    s.ent
        .batiment_modeles_for_actor(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn appliquer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AppliquerModelesControleBody>,
) -> Res<Vec<ModeleControleDto>> {
    s.ent
        .batiment_appliquer_modeles_for_actor(&acteur(&se), &b.codes)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn passage(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PassageBody>,
) -> Res<ControleDetailDto> {
    s.ent
        .batiment_passage_for_actor(&acteur(&se), id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lever(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ControleDetailDto> {
    s.ent
        .batiment_lever_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn intervention(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ControleDetailDto> {
    s.ent
        .batiment_intervention_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn piece_ajouter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PieceBody>,
) -> Res<ControleDetailDto> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    s.ent
        .batiment_piece_ajouter_for_actor(
            &acteur(&se),
            id,
            b.passage_id,
            &b.nom,
            b.mime.as_deref(),
            &contenu,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn piece_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<ControleDetailDto> {
    s.ent
        .batiment_piece_retirer_for_actor(&acteur(&se), id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Serialize)]
struct Fichier {
    nom: String,
    mime: String,
    contenu_base64: String,
}

async fn piece_lire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Fichier> {
    let (nom, mime, octets) = s
        .ent
        .batiment_piece_lire_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(Json(Fichier {
        nom,
        mime,
        contenu_base64: base64::engine::general_purpose::STANDARD.encode(octets),
    }))
}

#[derive(Deserialize)]
struct Periode {
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
}

async fn registre(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<Periode>,
) -> Res<Fichier> {
    let octets = s
        .ent
        .batiment_registre_pdf_for_actor(&acteur(&se), p.du, p.au)
        .await
        .map_err(map_db)?;
    Ok(Json(Fichier {
        nom: "registre-batiment.pdf".into(),
        mime: "application/pdf".into(),
        contenu_base64: base64::engine::general_purpose::STANDARD.encode(octets),
    }))
}
