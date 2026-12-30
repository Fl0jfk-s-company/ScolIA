//! Socle 28, lots MS7 à MS10 : comparaison avec l'outil officiel (`/mise-en-service/doublon…`), support de l'éditeur (`/support…`),
//! état du service (`/etat-service…`) et aide (`/aide…`).
//!
//! L'équipe ScolIA n'a **aucune route** : ses gestes passent par `ent-api plateforme-support` et `plateforme-service`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::aide::{AideVue, FicheVue, MarquerAide};
use ent_types::doublon::*;
use ent_types::etat_service::EtatService;
use ent_types::mise_en_service::CocherEtape;
use ent_types::support_editeur::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/mise-en-service/doublon",
            get(doublon).post(doublon_deposer),
        )
        .route("/mise-en-service/doublon/mes-notes", post(mes_notes))
        .route("/mise-en-service/doublon/{id}", get(doublon_ecarts))
        .route("/mise-en-service/doublon/ecarts/{id}", put(doublon_traiter))
        .route("/support", get(support).post(support_ouvrir))
        .route("/support/{id}", put(support_changer))
        .route("/support/{id}/messages", post(support_ecrire))
        .route(
            "/support/autorisations/{id}",
            put(support_decider).delete(support_revoquer),
        )
        .route("/etat-service", get(etat_service))
        .route("/etat-service/alerte", put(alerte))
        .route("/aide", get(aide))
        .route("/aide/recherche", get(aide_chercher))
        .route("/aide/suivi", put(aide_marquer))
}

async fn doublon(State(s): State<AppState>, se: EntSession) -> Res<Json<DoublonVue>> {
    s.ent
        .doublon(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn doublon_deposer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeposerDoublon>,
) -> Res<(StatusCode, Json<Uuid>)> {
    // Le tableau est lu avant toute base : ce qui ne va pas est dit ligne à ligne.
    let officiel =
        lire_tableau(&b.domaine, &b.tableau).map_err(|m| (StatusCode::UNPROCESSABLE_ENTITY, m))?;
    s.ent
        .doublon_deposer(se.etablissement_id, se.user_id, &se.role, &b, &officiel)
        .await
        .map(|id| (StatusCode::CREATED, Json(id)))
        .map_err(map_db)
}

/// Le professeur compare ses propres notes ; rien n'est gardé (MSE-206).
async fn mes_notes(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ComparerMesNotes>,
) -> Res<Json<MesNotesComparees>> {
    let officiel =
        lire_tableau("moyennes", &b.tableau).map_err(|m| (StatusCode::UNPROCESSABLE_ENTITY, m))?;
    s.ent
        .doublon_mes_notes(
            se.etablissement_id,
            se.user_id,
            &se.role,
            b.cours_id,
            b.periode_id,
            &officiel,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn doublon_ecarts(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EcartVue>>> {
    s.ent
        .doublon_ecarts(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn doublon_traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterEcart>,
) -> Res<StatusCode> {
    s.ent
        .doublon_traiter(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn support(State(s): State<AppState>, se: EntSession) -> Res<Json<SupportVue>> {
    s.ent
        .support(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn support_ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<OuvrirDemande>,
) -> Res<(StatusCode, Json<i32>)> {
    s.ent
        .support_ouvrir(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|n| (StatusCode::CREATED, Json(n)))
        .map_err(map_db)
}

async fn support_changer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChangerDemande>,
) -> Res<StatusCode> {
    s.ent
        .support_changer(se.etablissement_id, se.user_id, &se.role, id, &b.etat)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn support_ecrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EcrireDemande>,
) -> Res<StatusCode> {
    s.ent
        .support_ecrire(se.etablissement_id, se.user_id, &se.role, id, &b.texte)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn support_decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderAutorisation>,
) -> Res<StatusCode> {
    s.ent
        .support_decider(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn support_revoquer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .support_revoquer(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn etat_service(State(s): State<AppState>, se: EntSession) -> Res<Json<EtatService>> {
    s.ent
        .etat_service(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn alerte(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CocherEtape>,
) -> Res<StatusCode> {
    s.ent
        .alerte_service_regler(se.etablissement_id, se.user_id, &se.role, b.faite)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn aide(State(s): State<AppState>, se: EntSession) -> Res<Json<AideVue>> {
    s.ent
        .aide(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Recherche {
    #[serde(default)]
    q: String,
    #[serde(default)]
    ecran: String,
}

async fn aide_chercher(
    State(s): State<AppState>,
    se: EntSession,
    Query(r): Query<Recherche>,
) -> Res<Json<Vec<FicheVue>>> {
    s.ent
        .aide_chercher(se.etablissement_id, se.user_id, &se.role, &r.q, &r.ecran)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn aide_marquer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<MarquerAide>,
) -> Res<StatusCode> {
    s.ent
        .aide_marquer(se.etablissement_id, se.user_id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
