//! Mentions légales et informations de confidentialité : lecture publique (sans session) et réglage par la
//! direction. Aucune règle ici : `ent-db` vérifie les droits et ne publie que ce qui doit l'être.

use axum::extract::{FromRequestParts, Query, State};
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use ent_db::Acteur;
use ent_types::mentions::{MentionsPubliquesDto, MentionsReglageDto, MentionsSaisieDto};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/public/mentions", get(publiques))
        .route("/etablissement/mentions", get(reglage).put(definir))
}

#[derive(Deserialize)]
struct Filtre {
    etablissement_id: Option<Uuid>,
}

async fn publiques(
    State(s): State<AppState>,
    Query(f): Query<Filtre>,
    mut parts: Parts,
) -> Res<Json<MentionsPubliquesDto>> {
    // L'adresse décide quand elle est connue ; le paramètre ne sert qu'aux installations à adresse unique.
    let tenant = TenantHote::from_request_parts(&mut parts, &s).await?;
    let Some(etab) = tenant.etablissement_id.or(f.etablissement_id) else {
        return Err((
            StatusCode::NOT_FOUND,
            "établissement non reconnu à cette adresse".into(),
        ));
    };
    s.ent
        .mentions_publiques(etab)
        .await
        .map(Json)
        .map_err(map_db)
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

async fn reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<MentionsReglageDto>> {
    s.ent
        .mentions_reglage(&acteur(&se))
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<MentionsSaisieDto>,
) -> Res<Json<MentionsReglageDto>> {
    s.ent
        .mentions_definir(&acteur(&se), b)
        .await
        .map(Json)
        .map_err(map_db)
}
