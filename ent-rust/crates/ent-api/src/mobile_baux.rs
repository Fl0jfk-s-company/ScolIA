//! Socle 11, lot MB7 : baux hors ligne, purge à distance, déclaration de perte et parc des téléphones.
//!
//! L'établissement et la personne viennent de la session. La règle est dans `ent-db::mobile_bail`. **Aucune route sans
//! session.** Les gestes de la personne sur ses propres baux et purges ne demandent aucun droit ; le parc exige
//! `mobile.parc.gerer`.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::mobile_bail::Demandeur;
use ent_types::mobile_baux::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::mobile_appareils::PresenceTitulaire;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/mobile/baux", get(mes_baux).post(accorder))
        .route("/mobile/baux/{id}/rendu", post(rendre))
        .route("/mobile/purges", get(purges))
        .route("/mobile/purges/{id}/confirmation", post(confirmer))
        .route("/mobile/appareils/{id}/perdu", post(perdu))
        .route("/mobile/parc", get(parc))
        .route("/mobile/parc/appareils/{id}/perdu", post(parc_perdu))
        .route("/mobile/parc/personnes/{id}/purge", post(parc_purger))
        .route("/mobile/parc/profils", get(profils).put(regler))
}

fn demandeur(se: &EntSession) -> Demandeur {
    Demandeur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        session_id: se.session_id,
    }
}

fn introuvable() -> (StatusCode, String) {
    (StatusCode::NOT_FOUND, "introuvable".into())
}

async fn accorder(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<BailSaisieDto>,
) -> Res<(StatusCode, Json<BailDto>)> {
    let local = s
        .ent
        .maintenant_etablissement(se.etablissement_id)
        .await
        .map_err(map_db)?;
    let bail = s
        .ent
        .mob_bail_accorder(demandeur(&se), &b, (s.horloge)(), local)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(bail)))
}

async fn mes_baux(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<BailDto>>> {
    Ok(Json(
        s.ent
            .mob_baux_de_session(demandeur(&se), (s.horloge)())
            .await
            .map_err(map_db)?,
    ))
}

async fn rendre(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .mob_bail_rendre(demandeur(&se), id, (s.horloge)())
        .await
        .map_err(map_db)?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or_else(introuvable)
}

async fn purges(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<OrdrePurgeDto>>> {
    Ok(Json(
        s.ent
            .mob_purges_en_attente(demandeur(&se))
            .await
            .map_err(map_db)?,
    ))
}

async fn confirmer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .mob_purge_confirmer(demandeur(&se), id, (s.horloge)())
        .await
        .map_err(map_db)?
        .then_some(StatusCode::NO_CONTENT)
        .ok_or_else(introuvable)
}

async fn perdu(
    State(s): State<AppState>,
    se: EntSession,
    _presence: PresenceTitulaire,
    Path(id): Path<Uuid>,
) -> Res<Json<InventairePerteDto>> {
    s.ent
        .mob_appareil_perdu(se.etablissement_id, se.user_id, id, (s.horloge)())
        .await
        .map_err(map_db)?
        .map(Json)
        .ok_or_else(introuvable)
}

async fn parc(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AppareilParcDto>>> {
    Ok(Json(
        s.ent
            .mob_parc(se.etablissement_id, se.user_id, &se.role, (s.horloge)())
            .await
            .map_err(map_db)?,
    ))
}

async fn parc_perdu(
    State(s): State<AppState>,
    se: EntSession,
    _presence: PresenceTitulaire,
    Path(id): Path<Uuid>,
) -> Res<Json<InventairePerteDto>> {
    s.ent
        .mob_parc_perte(se.etablissement_id, se.user_id, &se.role, id, (s.horloge)())
        .await
        .map_err(map_db)?
        .map(Json)
        .ok_or_else(introuvable)
}

async fn parc_purger(
    State(s): State<AppState>,
    se: EntSession,
    _presence: PresenceTitulaire,
    Path(id): Path<Uuid>,
) -> Res<Json<u64>> {
    Ok(Json(
        s.ent
            .mob_parc_purger_personne(se.etablissement_id, se.user_id, &se.role, id, (s.horloge)())
            .await
            .map_err(map_db)?,
    ))
}

async fn profils(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ProfilHorsLigneDto>>> {
    Ok(Json(
        s.ent
            .mob_profils(se.etablissement_id, se.user_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ProfilReglageSaisieDto>,
) -> Res<StatusCode> {
    s.ent
        .mob_profil_regler(se.etablissement_id, se.user_id, &se.role, &b, (s.horloge)())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
