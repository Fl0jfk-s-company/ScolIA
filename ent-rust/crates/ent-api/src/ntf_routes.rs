//! Socle 8, lots N8 et N14 : la personne connectée voit ses avis, les ouvre, accuse réception, sait pourquoi elle les a reçus.
//!
//! Traduction HTTP ↔ `ent-db/src/ntf/acces.rs` ; aucune règle ici. Chaque personne n'agit que sur **ses** avis : une
//! référence inconnue, annulée ou d'un autre compte répond 404 (même réponse). Jamais le contenu d'un message, jamais une
//! adresse ni un numéro : le contenu se lit dans l'ENT, derrière l'authentification. Les routes sans session (page d'attente
//! d'un lien nominatif, R-N71) relèvent d'un lot à part avec revue de sécurité.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::ntf::acces::{AvisRecuVu, PourquoiVu};
use ent_db::ntf::preuves::Accuse;
use ent_db::ntf::reglages_nature::NatureVue;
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
        .route("/notifications/natures", get(natures))
        .route("/notifications/natures/{code}", put(regler_nature))
        .route(
            "/notifications/briques/{brique}/bascule",
            post(basculer_brique),
        )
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

// ----- Réglage par l'établissement (direction : `notifications.parametrer`) -----------------------------------------------

async fn natures(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<NatureVue>>> {
    s.ent
        .ntf_natures_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ReglerNatureBody {
    via_brique: Option<bool>,
    desactivee: Option<bool>,
}

async fn regler_nature(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ReglerNatureBody>,
) -> Res<Json<NatureVue>> {
    s.ent
        .ntf_regler_nature_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            b.via_brique,
            b.desactivee,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct BasculeBody {
    via_brique: bool,
}

async fn basculer_brique(
    State(s): State<AppState>,
    se: EntSession,
    Path(brique): Path<String>,
    Json(b): Json<BasculeBody>,
) -> Res<Json<Vec<NatureVue>>> {
    s.ent
        .ntf_basculer_brique_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &brique,
            b.via_brique,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
