//! Routes des compléments de la messagerie (socle 16) : charte et écriture discrète (M8), droits et conservation (M11),
//! flux en SSE (M12), résumé de boîte et analyse déterministe (M13). Aucune règle ici : tout est jugé dans `ent-db`.

use std::convert::Infallible;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Durée de vie d'une connexion SSE : au-delà, le client se reconnecte et la session est revérifiée.
const SSE_DUREE: Duration = Duration::from_secs(120);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/messagerie/charte", get(charte).post(publier_charte))
        .route("/messagerie/charte/accepter", post(accepter_charte))
        .route("/messagerie/discret/boites", get(boites_discretes))
        .route("/messagerie/discret", post(ecrire_discretement))
        .route("/messagerie/droits/exporter", post(exporter_personne))
        .route("/messagerie/messages/{id}/rectification", post(rectifier))
        .route("/messagerie/messages/{id}/effacement", post(effacer))
        .route(
            "/messagerie/elimination/lots/{id}/executer",
            post(executer_lot),
        )
        .route("/messagerie/clore-sortis", post(clore_sortis))
        .route("/messagerie/boites/{id}/resume", get(resume_boite))
        .route("/messagerie/fils/{id}/analyse", get(analyse_fil))
        .route("/messages/flux/sse", get(flux_sse))
}

#[derive(Deserialize)]
struct TexteBody {
    texte: String,
}

#[derive(Deserialize)]
struct VersionBody {
    version: i32,
}

#[derive(Deserialize)]
struct DiscretBody {
    boite_id: Uuid,
    message: String,
}

#[derive(Deserialize)]
struct ExportBody {
    /// Adresse du compte de la personne qui demande ses échanges.
    courriel: String,
    motif: String,
}

#[derive(Deserialize)]
struct MotifBody {
    motif: String,
}

#[derive(Serialize)]
struct VersionPubliee {
    version: i32,
}

#[derive(Serialize)]
struct Cree {
    id: Uuid,
}

#[derive(Serialize)]
struct Clos {
    clos: u64,
}

async fn charte(State(s): State<AppState>, se: EntSession) -> Res<Json<ent_db::Charte>> {
    s.ent
        .charte_messagerie_for_actor(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn accepter_charte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<VersionBody>,
) -> Res<StatusCode> {
    s.ent
        .accepter_charte_messagerie_for_actor(se.etablissement_id, se.user_id, b.version)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn publier_charte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<TexteBody>,
) -> Res<(StatusCode, Json<VersionPubliee>)> {
    let version = s
        .ent
        .publier_charte_messagerie_for_actor(se.etablissement_id, se.user_id, &se.role, &b.texte)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(VersionPubliee { version })))
}

async fn boites_discretes(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let v = s
        .ent
        .boites_discretes_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(Json(v).into_response())
}

async fn ecrire_discretement(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DiscretBody>,
) -> Res<Response> {
    let o = s
        .ent
        .ecrire_discretement_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.boite_id,
            &b.message,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(o)).into_response())
}

async fn exporter_personne(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ExportBody>,
) -> Res<Json<ent_db::ExportMessagerie>> {
    let compte = s
        .ent
        .compte_par_courriel_messagerie_for_actor(se.etablissement_id, &se.role, &b.courriel)
        .await
        .map_err(map_db)?;
    s.ent
        .exporter_echanges_personne_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            compte,
            &b.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rectifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteBody>,
) -> Res<(StatusCode, Json<Cree>)> {
    let id = s
        .ent
        .mentionner_rectification_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(Cree { id })))
}

async fn effacer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifBody>,
) -> Res<StatusCode> {
    s.ent
        .effacer_message_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn executer_lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::BilanDestruction>> {
    s.ent
        .executer_lot_elimination_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn clore_sortis(State(s): State<AppState>, se: EntSession) -> Res<Json<Clos>> {
    let clos = s
        .ent
        .clore_fils_eleves_sortis_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map_err(map_db)?;
    Ok(Json(Clos { clos }))
}

async fn resume_boite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::ResumeBoite>> {
    s.ent
        .resume_boite_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn analyse_fil(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::AnalyseFil>> {
    s.ent
        .analyser_fil_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

const SSE_PAR_COMPTE: u8 = 4;
static SSE_OUVERTS: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<Uuid, u8>>> =
    std::sync::LazyLock::new(Default::default);

struct PlaceSse(Uuid);

impl PlaceSse {
    fn prendre(compte: Uuid) -> Option<Self> {
        let mut m = SSE_OUVERTS.lock().ok()?;
        let n = m.entry(compte).or_insert(0);
        if *n >= SSE_PAR_COMPTE {
            return None;
        }
        *n += 1;
        Some(Self(compte))
    }
}

impl Drop for PlaceSse {
    fn drop(&mut self) {
        if let Ok(mut m) = SSE_OUVERTS.lock() {
            if let Some(n) = m.get_mut(&self.0) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    m.remove(&self.0);
                }
            }
        }
    }
}

#[derive(Deserialize)]
struct SseQuery {
    apres: Option<String>,
}

/// M12 : même flux que `GET /messages/flux` (jamais de contenu, mêmes droits), poussé en SSE. Un événement `flux` porte le
/// même objet ; son `id` est le curseur, rejoué par le navigateur (`Last-Event-ID`) à la reconnexion.
async fn flux_sse(
    State(state): State<AppState>,
    session: EntSession,
    entetes: HeaderMap,
    Query(q): Query<SseQuery>,
) -> Response {
    let apres = entetes
        .get("last-event-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .or(q.apres);
    // Plafond de connexions ouvertes par compte (chacune relit la base toutes les deux secondes). Distinct de la limite
    // de l'attente longue : un second onglet reçoit aussi le flux, et au-delà le client retombe sur l'interrogation.
    let Some(place) = PlaceSse::prendre(session.user_id) else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            [(axum::http::header::RETRY_AFTER, "30")],
            "Trop de flux ouverts pour ce compte.",
        )
            .into_response();
    };
    let fin = tokio::time::Instant::now() + SSE_DUREE;
    let flux = futures_util::stream::unfold(
        (state, session, apres, place),
        move |(state, session, apres, place)| async move {
            if tokio::time::Instant::now() >= fin {
                return None;
            }
            let f = state
                .ent
                .flux_messagerie_reglages(
                    session.etablissement_id,
                    session.user_id,
                    &session.role,
                    apres.as_deref(),
                    25,
                    state.flux_reglages,
                )
                .await
                .ok()?;
            let curseur = f.curseur.clone();
            let evenement = if apres.is_none() || f.resynchro || !f.fils.is_empty() {
                Event::default()
                    .event("flux")
                    .id(curseur.clone())
                    .data(serde_json::to_string(&f).ok()?)
            } else {
                Event::default().id(curseur.clone()).comment("rien")
            };
            Some((
                Ok::<_, Infallible>(evenement),
                (state, session, Some(curseur), place),
            ))
        },
    );
    Sse::new(flux)
        .keep_alive(KeepAlive::default())
        .into_response()
}
