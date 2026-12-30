//! Routes des relevés bancaires et du rapprochement (socle 25, lots P5a et P5b). Préfixe `/paiements/banque`. L'autorité est
//! `ent-db` (`paiements_banque.rs`) : droit de la comptabilité (`facturation.gerer` / `facturation.lire`), cloisonnement par
//! établissement, journal. Aucun IBAN complet n'est rendu. Types : `ent_types::paiements_banque`.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::paiements_banque::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

/// Un relevé de plusieurs mois peut dépasser les 2 Mo par défaut d'axum ; la limite métier est de 12 Mo.
const CORPS_MAX: usize = 13 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paiements/banque/profils", get(profils).post(creer_profil))
        .route(
            "/paiements/banque/releves",
            get(releves)
                .post(importer)
                .layer(DefaultBodyLimit::max(CORPS_MAX)),
        )
        .route("/paiements/banque/releves/{id}/lignes", get(lignes))
        .route("/paiements/banque/rapprochement", post(rapprocher))
        .route("/paiements/banque/exceptions", get(exceptions))
        .route("/paiements/banque/etat", get(etat))
        .route("/paiements/banque/lignes/{id}/affectation", post(affecter))
        .route(
            "/paiements/banque/rapprochements/{id}/annulation",
            post(annuler),
        )
}

#[derive(Deserialize)]
struct FiltreLignes {
    etat: Option<String>,
}

#[derive(Deserialize)]
struct FiltreReleve {
    releve_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct FiltreMois {
    mois: Option<String>,
}

async fn profils(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ProfilImportDto>>> {
    s.ent
        .profils_import_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_profil(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProfilImportBody>,
) -> Res<(StatusCode, Json<ProfilImportDto>)> {
    s.ent
        .creer_profil_import_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn releves(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ReleveDto>>> {
    s.ent
        .releves_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn importer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ImporterReleveBody>,
) -> Res<(StatusCode, Json<ImportReleveDto>)> {
    s.ent
        .importer_releve_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(|d| {
            // Un relevé entièrement déjà importé n'a rien créé : 200, pas 201.
            let code = if d.lignes_nouvelles == 0 {
                StatusCode::OK
            } else {
                StatusCode::CREATED
            };
            (code, Json(d))
        })
        .map_err(map_db)
}

async fn lignes(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreLignes>,
) -> Res<Json<Vec<LigneReleveDto>>> {
    s.ent
        .lignes_releve_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            f.etat.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rapprocher(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RapprocherBody>,
) -> Res<Json<RapprochementResultatDto>> {
    s.ent
        .rapprocher_for_actor(se.etablissement_id, se.user_id, &se.role, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn exceptions(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreReleve>,
) -> Res<Json<Vec<ExceptionDto>>> {
    s.ent
        .exceptions_for_actor(se.etablissement_id, se.user_id, &se.role, f.releve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn etat(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreMois>,
) -> Res<Json<EtatRapprochementDto>> {
    s.ent
        .etat_rapprochement_for_actor(se.etablissement_id, se.user_id, &se.role, f.mois.as_deref())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn affecter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AffecterBody>,
) -> Res<(StatusCode, Json<RapprochementDto>)> {
    s.ent
        .affecter_ligne_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerRapprochementBody>,
) -> Res<Json<RapprochementDto>> {
    s.ent
        .annuler_rapprochement_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}
