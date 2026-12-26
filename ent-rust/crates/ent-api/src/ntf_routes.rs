//! Socle 8, lots N8 et N14 : la personne connectée voit ses avis, les ouvre, accuse réception, sait pourquoi elle les a reçus.
//!
//! Traduction HTTP ↔ `ent-db/src/ntf/acces.rs` ; aucune règle ici. Chaque personne n'agit que sur **ses** avis : une
//! référence inconnue, annulée ou d'un autre compte répond 404 (même réponse). Jamais le contenu d'un message, jamais une
//! adresse ni un numéro : le contenu se lit dans l'ENT, derrière l'authentification. Les routes sans session (page d'attente
//! d'un lien nominatif, R-N71) relèvent d'un lot à part avec revue de sécurité.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::ntf::acces::{AvisRecuVu, PourquoiVu};
use ent_db::ntf::preuves::Accuse;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/notifications/avis", get(mes_avis))
        .route("/notifications/avis/{id}/ouvrir", post(ouvrir))
        .route("/notifications/avis/{id}/accuser", post(accuser))
        .route("/notifications/avis/{id}/pourquoi", get(pourquoi))
        .route("/notifications/tout-lu", post(tout_lu))
}

#[derive(Deserialize)]
struct Limite {
    limite: Option<i64>,
}

async fn mes_avis(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Limite>,
) -> Res<Json<Vec<AvisRecuVu>>> {
    s.ent
        .ntf_mes_avis(se.etablissement_id, se.user_id, q.limite.unwrap_or(50))
        .await
        .map(Json)
        .map_err(map_db)
}

fn introuvable<T>() -> Res<T> {
    Err((StatusCode::NOT_FOUND, "avis introuvable".into()))
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    if s.ent
        .ntf_ouvrir_avis(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        introuvable()
    }
}

async fn accuser(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    match s
        .ent
        .ntf_accuser(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Accuse::Enregistre | Accuse::Deja => Ok(StatusCode::NO_CONTENT),
        Accuse::Introuvable => introuvable(),
        Accuse::NonDemande => Err((
            StatusCode::CONFLICT,
            "cet avis ne demande pas d'accusé".into(),
        )),
    }
}

async fn pourquoi(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PourquoiVu>> {
    match s
        .ent
        .ntf_pourquoi(se.etablissement_id, se.user_id, id)
        .await
        .map_err(map_db)?
    {
        Some(p) => Ok(Json(p)),
        None => introuvable(),
    }
}

#[derive(Deserialize, Default)]
struct ToutLuBody {
    eleve_id: Option<Uuid>,
}

#[derive(Serialize)]
struct ToutLuRep {
    nombre: u64,
}

async fn tout_lu(
    State(s): State<AppState>,
    se: EntSession,
    body: Option<Json<ToutLuBody>>,
) -> Res<Json<ToutLuRep>> {
    let eleve = body.and_then(|Json(b)| b.eleve_id);
    s.ent
        .ntf_tout_lu(se.etablissement_id, se.user_id, eleve)
        .await
        .map(|nombre| Json(ToutLuRep { nombre }))
        .map_err(map_db)
}
