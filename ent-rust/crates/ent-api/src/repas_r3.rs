//! Routes du socle 40, lot R3 (prévision et production). L'établissement et l'acteur viennent de la session ;
//! `ent-db` juge les droits. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::{AssiettesAdaptees, CommandeVue, EffectifJour, LigneSecours, Prestataire, PrevuServi};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/repas/prevision", get(effectif))
        .route("/repas/prevision/prochain-jour", get(prochain_jour))
        .route("/repas/prevision/figer", post(figer))
        .route("/repas/prevision/secours", get(secours))
        .route("/repas/prevision/assiettes", get(assiettes))
        .route("/repas/prevision/historique", get(historique))
        .route(
            "/repas/prestataire",
            get(prestataire).post(poser_prestataire),
        )
        .route(
            "/repas/commandes-prestataire",
            get(commandes).post(creer_commande),
        )
        .route(
            "/repas/commandes-prestataire/{id}/transmise",
            post(transmise),
        )
        .route("/repas/servis", post(poser_servis))
}

#[derive(Debug, Deserialize)]
struct ServiceJour {
    activite_id: Uuid,
    jour: NaiveDate,
}

#[derive(Debug, Deserialize)]
struct ServiceSeul {
    activite_id: Uuid,
}

#[derive(Debug, Serialize)]
struct ProchainJour {
    jour: NaiveDate,
}

async fn prochain_jour(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ServiceSeul>,
) -> Res<Json<ProchainJour>> {
    let apres = domain_eleve::horloge::date_paris(Utc::now());
    let jour = s
        .ent
        .repas_prochain_jour_de_service_for_actor(se.etablissement_id, &se.role, q.activite_id, apres)
        .await
        .map_err(map_db)?;
    Ok(Json(ProchainJour { jour }))
}

async fn effectif(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ServiceJour>,
) -> Res<Json<EffectifJour>> {
    Ok(Json(
        s.ent
            .repas_effectif_for_actor(
                se.etablissement_id,
                &se.role,
                q.activite_id,
                q.jour,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Serialize)]
struct Fige {
    nouveau: bool,
}

async fn figer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ServiceJour>,
) -> Res<Json<Fige>> {
    let nouveau = s
        .ent
        .repas_prevision_figer_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.activite_id,
            b.jour,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(Fige { nouveau }))
}

async fn secours(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ServiceJour>,
) -> Res<Json<Vec<LigneSecours>>> {
    Ok(Json(
        s.ent
            .repas_liste_secours_for_actor(
                se.etablissement_id,
                &se.role,
                se.user_id,
                q.activite_id,
                q.jour,
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn assiettes(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<ServiceJour>,
) -> Res<Json<AssiettesAdaptees>> {
    Ok(Json(
        s.ent
            .repas_assiettes_for_actor(
                se.etablissement_id,
                &se.role,
                se.user_id,
                q.activite_id,
                q.jour,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn historique(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Vec<PrevuServi>>> {
    Ok(Json(
        s.ent
            .repas_prevu_servi_for_actor(se.etablissement_id, &se.role, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

async fn prestataire(State(s): State<AppState>, se: EntSession) -> Res<Json<Option<Prestataire>>> {
    Ok(Json(
        s.ent
            .repas_prestataire_for_actor(se.etablissement_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn poser_prestataire(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Prestataire>,
) -> Res<StatusCode> {
    s.ent
        .repas_prestataire_poser_for_actor(se.etablissement_id, &se.role, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Jour {
    jour: NaiveDate,
}

async fn commandes(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Jour>,
) -> Res<Json<Vec<CommandeVue>>> {
    Ok(Json(
        s.ent
            .repas_commandes_for_actor(se.etablissement_id, &se.role, q.jour)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_commande(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ServiceJour>,
) -> Res<Json<CommandeVue>> {
    Ok(Json(
        s.ent
            .repas_commande_creer_for_actor(
                se.etablissement_id,
                &se.role,
                se.user_id,
                b.activite_id,
                b.jour,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn transmise(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_commande_transmise_for_actor(se.etablissement_id, &se.role, se.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct Servis {
    activite_id: Uuid,
    jour: NaiveDate,
    servis: i32,
}

async fn poser_servis(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Servis>,
) -> Res<StatusCode> {
    s.ent
        .repas_servi_poser_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.activite_id,
            b.jour,
            b.servis,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
