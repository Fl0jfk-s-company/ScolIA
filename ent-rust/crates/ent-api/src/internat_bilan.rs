//! Routes du socle 41, lot I7a « Bilan de la semaine » : génération du brouillon, relecture, publication, lecture par
//! les titulaires et l'élève.
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` vérifie les droits
//! (`internat.gerer`) et la qualité de titulaire. L'heure de chaque commande est celle du serveur. **Aucune route sans
//! session.**

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_types::internat_bilan::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/internat/bilans", get(semaine).post(generer))
        .route("/internat/bilans/semaine", post(generer_semaine))
        .route("/internat/bilans/famille", get(famille))
        .route("/internat/bilans/{id}", get(un))
        .route("/internat/bilans/{id}/faits", post(ajouter_fait))
        .route(
            "/internat/bilans/{id}/lignes/{ligne}",
            put(modifier_ligne).delete(retirer_ligne),
        )
        .route("/internat/bilans/{id}/publier", post(publier))
}

#[derive(Debug, Deserialize)]
struct ParSemaine {
    semaine_du: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct ParEleve {
    eleve_id: Uuid,
}

async fn semaine(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParSemaine>,
) -> Res<Json<Vec<BilanDto>>> {
    Ok(Json(
        s.ent
            .bilans_semaine_a(se.etablissement_id, se.user_id, &se.role, q.semaine_du)
            .await
            .map_err(map_db)?,
    ))
}

async fn generer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<BilanGenererDto>,
) -> Res<Json<BilanDto>> {
    Ok(Json(
        s.ent
            .generer_bilan_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn generer_semaine(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<BilanSemaineGenererDto>,
) -> Res<Json<BilanSemaineResultatDto>> {
    Ok(Json(
        s.ent
            .generer_bilans_semaine_a(se.etablissement_id, se.user_id, &se.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn famille(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ParEleve>,
) -> Res<Json<Vec<BilanPublieDto>>> {
    Ok(Json(
        s.ent
            .bilans_famille_a(
                se.etablissement_id,
                se.user_id,
                &se.role,
                q.eleve_id,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn un(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BilanDto>> {
    Ok(Json(
        s.ent
            .bilan_a(se.etablissement_id, se.user_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter_fait(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<BilanFaitAjoutDto>,
) -> Res<Json<BilanDto>> {
    Ok(Json(
        s.ent
            .ajouter_fait_bilan_a(se.etablissement_id, se.user_id, &se.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_ligne(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, ligne)): Path<(Uuid, Uuid)>,
    Json(b): Json<BilanLigneTexteDto>,
) -> Res<Json<BilanDto>> {
    Ok(Json(
        s.ent
            .modifier_ligne_bilan_a(se.etablissement_id, se.user_id, &se.role, id, ligne, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn retirer_ligne(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, ligne)): Path<(Uuid, Uuid)>,
) -> Res<Json<BilanDto>> {
    Ok(Json(
        s.ent
            .retirer_ligne_bilan_a(se.etablissement_id, se.user_id, &se.role, id, ligne)
            .await
            .map_err(map_db)?,
    ))
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BilanDto>> {
    Ok(Json(
        s.ent
            .publier_bilan_a(se.etablissement_id, se.user_id, &se.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
