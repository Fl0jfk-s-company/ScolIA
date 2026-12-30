//! Socle 7 : « Identité des documents ». L'établissement choisit une fois son style, sa couleur, son logo et ses
//! mentions ; tous les documents suivent. Droit `documents.modeles.parametrer` relu par `ent-db` à chaque appel.

use axum::extract::{DefaultBodyLimit, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, put};
use axum::{Json, Router};
use base64::Engine;
use ent_db::documents_habillage::LOGO_OCTETS_MAX;
use ent_db::Acteur;
use ent_types::documents_identite::{IdentiteDocumentsBody, IdentiteDocumentsDto, LogoBody};
use serde::Deserialize;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/identite", get(lire).put(enregistrer))
        .route(
            "/documents/identite/logo",
            put(deposer_logo)
                .delete(retirer_logo)
                // Base64 : 4 octets pour 3, plus l'enveloppe JSON.
                .layer(DefaultBodyLimit::max(LOGO_OCTETS_MAX / 3 * 4 + 4096)),
        )
        .route("/documents/identite/apercu", get(apercu))
        .route(
            "/documents/elimination",
            get(elimination_lire).put(elimination_regler),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn lire(State(s): State<AppState>, se: EntSession) -> Res<Json<IdentiteDocumentsDto>> {
    // L'aperçu et le réglage sont réservés à qui paramètre les modèles : la lecture aussi.
    s.ent
        .exiger_parametrage_documents(&acteur(&se))
        .await
        .map_err(map_db)?;
    dto(&s, &se).await.map(Json)
}

async fn dto(s: &AppState, se: &EntSession) -> Res<IdentiteDocumentsDto> {
    let i = s
        .ent
        .identite_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let h = s
        .ent
        .habillage_documents(se.etablissement_id)
        .await
        .map_err(map_db)?;
    Ok(IdentiteDocumentsDto {
        style_code: i.style_code,
        couleur: i.couleur_principale,
        mentions_pied: i.mentions_pied,
        fenetre_enveloppe: i.fenetre_enveloppe,
        logo_depose: h.logo.is_some(),
        etablissement: h.etablissement,
        coordonnees: h.coordonnees,
    })
}

async fn enregistrer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<IdentiteDocumentsBody>,
) -> Res<Json<IdentiteDocumentsDto>> {
    s.ent
        .parametrer_identite_for_actor(
            &acteur(&se),
            &b.style_code,
            b.couleur.as_deref(),
            b.mentions_pied.as_deref(),
            &b.fenetre_enveloppe,
        )
        .await
        .map_err(map_db)?;
    dto(&s, &se).await.map(Json)
}

async fn deposer_logo(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<LogoBody>,
) -> Res<Json<IdentiteDocumentsDto>> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    s.ent
        .logo_documents_deposer_for_actor(&acteur(&se), &octets)
        .await
        .map_err(map_db)?;
    dto(&s, &se).await.map(Json)
}

async fn retirer_logo(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<IdentiteDocumentsDto>> {
    s.ent
        .logo_documents_retirer_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    dto(&s, &se).await.map(Json)
}

#[derive(Debug, Deserialize)]
struct ParamApercu {
    style: Option<String>,
    couleur: Option<String>,
}

async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Query(p): Query<ParamApercu>,
) -> Res<Response> {
    let pdf = s
        .ent
        .apercu_identite_for_actor(&acteur(&se), p.style.as_deref(), p.couleur.as_deref())
        .await
        .map_err(map_db)?;
    let mut r = pdf.into_response();
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"apercu.pdf\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}

/// Lot D9 : l'effacement des fichiers en fin de conservation (éteint par défaut).
#[derive(Debug, Deserialize, serde::Serialize)]
struct EliminationCorps {
    actif: bool,
}

async fn elimination_lire(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<EliminationCorps>> {
    let actif = s
        .ent
        .documents_elimination_active(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(Json(EliminationCorps { actif }))
}

async fn elimination_regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EliminationCorps>,
) -> Res<Json<EliminationCorps>> {
    s.ent
        .documents_elimination_regler(se.etablissement_id, se.user_id, &se.role, b.actif)
        .await
        .map_err(map_db)?;
    Ok(Json(b))
}
