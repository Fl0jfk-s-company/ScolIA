//! Routes du socle 40, lots R9 (gaspillage, indicateurs) et R12 (hygiène, droits constatés, rapprochement).
//! L'établissement et l'acteur viennent de la session ; `ent-db` juge les droits. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::{
    droits_constates_csv, DonVue, DroitConstate, EgalimVue, IndicateursRepas, PeseeVue,
    RapprochementVue, TemoinVue, TemperatureVue,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/repas/pesees", get(pesees).post(peser))
        .route("/repas/pesees/{id}/annuler", post(annuler_pesee))
        .route("/repas/dons", get(dons).post(donner))
        .route("/repas/egalim", get(egalim).post(poser_egalim))
        .route("/repas/indicateurs", get(indicateurs))
        .route("/repas/remarques", get(remarques).post(noter_remarque))
        .route("/repas/remarques/{id}/suite", post(suite_remarque))
        .route("/repas/signal-cpe", get(signal).post(regler_signal))
        .route("/repas/temoins", get(temoins).post(poser_temoin))
        .route("/repas/temoins/{id}/eliminer", post(eliminer))
        .route("/repas/temperatures", get(temperatures).post(relever))
        .route("/repas/rapprochement", get(rapprochement).post(rapprocher))
        .route("/repas/droits-constates", get(droits_constates))
        .route("/repas/droits-constates.csv", get(droits_constates_fichier))
}

#[derive(Debug, Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn pesees(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Vec<PeseeVue>>> {
    Ok(Json(
        s.ent
            .repas_pesees_for_actor(se.etablissement_id, &se.role, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Remarque {
    nature: String,
    texte: String,
}

#[derive(Debug, Deserialize)]
struct Suite {
    suite: String,
}

#[derive(Debug, Deserialize, serde::Serialize)]
struct Signal {
    jours: i16,
}

async fn remarques(State(s): State<AppState>, se: EntSession, Query(q): Query<Periode>) -> Res<Json<Vec<ent_db::restauration_commission::RemarqueRepas>>> {
    s.ent.repas_remarques_for_actor(se.etablissement_id, &se.role, q.du, q.au).await.map(Json).map_err(map_db)
}

async fn noter_remarque(State(s): State<AppState>, se: EntSession, Json(b): Json<Remarque>) -> Res<StatusCode> {
    s.ent
        .repas_remarque_noter_for_actor(se.etablissement_id, &se.role, se.user_id, &b.nature, &b.texte)
        .await
        .map(|_| StatusCode::CREATED)
        .map_err(map_db)
}

async fn suite_remarque(State(s): State<AppState>, se: EntSession, axum::extract::Path(id): axum::extract::Path<Uuid>, Json(b): Json<Suite>) -> Res<StatusCode> {
    s.ent.repas_remarque_suite_for_actor(se.etablissement_id, &se.role, id, &b.suite).await.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn signal(State(s): State<AppState>, se: EntSession) -> Res<Json<Signal>> {
    s.ent.repas_signal_reglage_for_actor(se.etablissement_id, &se.role, se.user_id, None).await.map(|jours| Json(Signal { jours })).map_err(map_db)
}

async fn regler_signal(State(s): State<AppState>, se: EntSession, Json(b): Json<Signal>) -> Res<Json<Signal>> {
    s.ent.repas_signal_reglage_for_actor(se.etablissement_id, &se.role, se.user_id, Some(b.jours)).await.map(|jours| Json(Signal { jours })).map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Pesee {
    activite_id: Uuid,
    jour: NaiveDate,
    nature: String,
    grammes: i32,
}

async fn peser(State(s): State<AppState>, se: EntSession, Json(b): Json<Pesee>) -> Res<StatusCode> {
    s.ent
        .repas_pesee_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.activite_id,
            b.jour,
            &b.nature,
            b.grammes,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn annuler_pesee(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_pesee_annuler_for_actor(se.etablissement_id, &se.role, se.user_id, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn dons(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Vec<DonVue>>> {
    Ok(Json(
        s.ent
            .repas_dons_for_actor(se.etablissement_id, &se.role, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Don {
    jour: NaiveDate,
    association: String,
    grammes: i32,
}

async fn donner(State(s): State<AppState>, se: EntSession, Json(b): Json<Don>) -> Res<StatusCode> {
    s.ent
        .repas_don_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.jour,
            &b.association,
            b.grammes,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn egalim(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EgalimVue>>> {
    Ok(Json(
        s.ent
            .repas_egalim_for_actor(se.etablissement_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Egalim {
    annee: i16,
    durable_dixiemes: i32,
    bio_dixiemes: i32,
    source: String,
}

async fn poser_egalim(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Egalim>,
) -> Res<StatusCode> {
    s.ent
        .repas_egalim_poser_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.annee,
            b.durable_dixiemes,
            b.bio_dixiemes,
            &b.source,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Serialize)]
struct Indicateurs {
    #[serde(flatten)]
    chiffres: IndicateursRepas,
    diagnostic: String,
}

async fn indicateurs(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Indicateurs>> {
    let chiffres = s
        .ent
        .repas_indicateurs_for_actor(se.etablissement_id, &se.role, q.du, q.au, Utc::now())
        .await
        .map_err(map_db)?;
    let diagnostic = chiffres.diagnostic();
    Ok(Json(Indicateurs {
        chiffres,
        diagnostic,
    }))
}

async fn temoins(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<TemoinVue>>> {
    Ok(Json(
        s.ent
            .repas_temoins_for_actor(
                se.etablissement_id,
                &se.role,
                domain_eleve::horloge::jour_paris(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Temoin {
    activite_id: Uuid,
    jour: NaiveDate,
    libelle: String,
}

async fn poser_temoin(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Temoin>,
) -> Res<StatusCode> {
    s.ent
        .repas_temoin_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.activite_id,
            b.jour,
            &b.libelle,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn eliminer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .repas_temoin_eliminer_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            id,
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn temperatures(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Vec<TemperatureVue>>> {
    Ok(Json(
        s.ent
            .repas_temperatures_for_actor(se.etablissement_id, &se.role, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Releve {
    jour: NaiveDate,
    point: String,
    equipement: String,
    dixiemes: i32,
    #[serde(default)]
    action_corrective: Option<String>,
}

#[derive(Debug, Serialize)]
struct Conformite {
    conforme: bool,
}

async fn relever(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Releve>,
) -> Res<Json<Conformite>> {
    let conforme = s
        .ent
        .repas_temperature_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.jour,
            &b.point,
            &b.equipement,
            b.dixiemes,
            b.action_corrective.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(Json(Conformite { conforme }))
}

#[derive(Debug, Deserialize)]
struct Mois {
    mois: NaiveDate,
}

async fn rapprochement(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Mois>,
) -> Res<Json<RapprochementVue>> {
    Ok(Json(
        s.ent
            .repas_rapprochement_for_actor(se.etablissement_id, &se.role, se.user_id, q.mois)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Rapprocher {
    mois: NaiveDate,
    repas_factures: i32,
}

async fn rapprocher(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Rapprocher>,
) -> Res<StatusCode> {
    s.ent
        .repas_rapprocher_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            b.mois,
            b.repas_factures,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn droits_constates(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<Json<Vec<DroitConstate>>> {
    Ok(Json(
        s.ent
            .repas_droits_constates_for_actor(se.etablissement_id, &se.role, se.user_id, q.du, q.au)
            .await
            .map_err(map_db)?,
    ))
}

async fn droits_constates_fichier(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Periode>,
) -> Res<impl IntoResponse> {
    let lignes = s
        .ent
        .repas_droits_constates_for_actor(se.etablissement_id, &se.role, se.user_id, q.du, q.au)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"droits-constates-restauration.csv\"",
            ),
        ],
        droits_constates_csv(&lignes),
    ))
}
