//! Routes du socle 40, lot R2 (self) : badges, appareils, passage en une seconde, réglages, attestation des
//! consignes et écarts du jour. L'établissement et l'acteur viennent de la session ; `ent-db` juge les droits.
//! **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use domain_eleve::{CauseFinBadge, RepasActiviteKind};
use ent_db::{
    AppareilVue, AttestationConsignes, BadgeEmis, BadgeVue, CarteSelf, EcartSelf, ReglageRepas,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/repas/badges", post(emettre))
        .route("/repas/badges/remplacer", post(remplacer))
        .route("/repas/badges/desactiver", post(desactiver))
        .route("/repas/badges/eleves/{id}", get(badges_eleve))
        .route(
            "/repas/appareils",
            get(appareils).post(enregistrer_appareil),
        )
        .route("/repas/appareils/{id}/actif", post(activer_appareil))
        .route("/repas/self/passage", post(passage))
        .route("/repas/self/ecarts", get(ecarts))
        .route("/repas/reglage", get(reglage).post(poser_reglage))
        .route(
            "/repas/consignes/attestation",
            get(attestation).post(attester),
        )
}

fn invalide(m: &str) -> (StatusCode, String) {
    (StatusCode::UNPROCESSABLE_ENTITY, m.to_string())
}

#[derive(Debug, Deserialize)]
struct EleveBody {
    eleve_id: Uuid,
}

#[derive(Debug, Deserialize)]
struct FinBody {
    eleve_id: Uuid,
    cause: String,
}

fn cause(c: &str) -> Res<CauseFinBadge> {
    CauseFinBadge::TOUTES
        .into_iter()
        .find(|x| x.as_str() == c)
        .ok_or_else(|| invalide("cause inconnue"))
}

async fn emettre(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<EleveBody>,
) -> Res<Json<BadgeEmis>> {
    Ok(Json(
        s.ent
            .badge_emettre_for_actor(se.etablissement_id, &se.role, se.user_id, b.eleve_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn remplacer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<FinBody>,
) -> Res<Json<BadgeEmis>> {
    let cause = cause(&b.cause)?;
    Ok(Json(
        s.ent
            .badge_remplacer_for_actor(se.etablissement_id, &se.role, se.user_id, b.eleve_id, cause)
            .await
            .map_err(map_db)?,
    ))
}

async fn desactiver(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<FinBody>,
) -> Res<StatusCode> {
    let cause = cause(&b.cause)?;
    s.ent
        .badge_desactiver_for_actor(se.etablissement_id, &se.role, b.eleve_id, cause)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn badges_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
) -> Res<Json<Vec<BadgeVue>>> {
    Ok(Json(
        s.ent
            .badges_eleve_lister_for_actor(se.etablissement_id, &se.role, eleve)
            .await
            .map_err(map_db)?,
    ))
}

async fn appareils(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<AppareilVue>>> {
    Ok(Json(
        s.ent
            .appareils_lister_for_actor(se.etablissement_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AppareilBody {
    libelle: String,
    #[serde(default)]
    point_id: Option<Uuid>,
}

async fn enregistrer_appareil(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AppareilBody>,
) -> Res<Json<AppareilVue>> {
    Ok(Json(
        s.ent
            .appareil_enregistrer_for_actor(
                se.etablissement_id,
                &se.role,
                se.user_id,
                &b.libelle,
                b.point_id,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ActifBody {
    actif: bool,
}

async fn activer_appareil(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ActifBody>,
) -> Res<StatusCode> {
    s.ent
        .appareil_activer_for_actor(se.etablissement_id, &se.role, id, b.actif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct PassageBody {
    #[serde(default)]
    badge: Option<String>,
    #[serde(default)]
    eleve_id: Option<Uuid>,
    kind: String,
}

async fn passage(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PassageBody>,
) -> Res<Json<CarteSelf>> {
    let kind = RepasActiviteKind::parse(&b.kind).ok_or_else(|| invalide("service inconnu"))?;
    Ok(Json(
        s.ent
            .self_passage_for_actor(
                se.etablissement_id,
                &se.role,
                se.user_id,
                b.badge.as_deref(),
                b.eleve_id,
                kind,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

async fn ecarts(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<EcartSelf>>> {
    let jour = q.jour.unwrap_or_else(domain_eleve::horloge::jour_paris);
    Ok(Json(
        s.ent
            .repas_ecarts_jour_for_actor(se.etablissement_id, &se.role, se.user_id, jour)
            .await
            .map_err(map_db)?,
    ))
}

async fn reglage(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglageRepas>> {
    Ok(Json(
        s.ent
            .repas_reglage_for_actor(se.etablissement_id, &se.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn poser_reglage(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageRepas>,
) -> Res<StatusCode> {
    s.ent
        .repas_reglage_poser_for_actor(se.etablissement_id, &se.role, se.user_id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn attestation(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<AttestationConsignes>> {
    let jour = q.jour.unwrap_or_else(domain_eleve::horloge::jour_paris);
    Ok(Json(
        s.ent
            .repas_attestation_for_actor(se.etablissement_id, &se.role, jour)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AttesterBody {
    mode: String,
}

async fn attester(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<AttesterBody>,
) -> Res<StatusCode> {
    s.ent
        .repas_attester_for_actor(
            se.etablissement_id,
            &se.role,
            se.user_id,
            domain_eleve::horloge::jour_paris(),
            &b.mode,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
