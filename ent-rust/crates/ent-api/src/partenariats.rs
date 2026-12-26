//! Partenariats et offres.
//!
//! **Routes publiques** (sans session) : catalogue des offres publiées, aucune donnée personnelle. Les familles
//! s'inscrivent depuis leur compte ; l'équipe gère avec `periscolaire.gerer`. L'autorité est `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_types::partenariats::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::inscriptions::map;
use crate::tenant::TenantHote;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Public.
        .route("/offres-partenaires", get(publiques))
        .route("/offres-partenaires/{slug}", get(publique))
        // Famille.
        .route("/famille/partenariats", get(famille))
        .route("/famille/partenariats/{id}/inscriptions", post(inscrire))
        .route(
            "/famille/partenariats/inscriptions/{id}/annuler",
            post(annuler),
        )
        .route(
            "/famille/partenariats/inscriptions/{id}/creneau",
            post(creneau),
        )
        // Équipe.
        .route("/partenariats", get(liste).post(creer))
        .route(
            "/partenariats/{id}",
            get(detail).put(modifier).delete(supprimer),
        )
        .route("/partenariats/{id}/statut", post(statut))
        .route("/partenariats/{id}/dates", post(ajouter_date))
        .route("/partenariats/{id}/inscriptions", post(lot))
        .route("/partenariats/{id}/export.csv", get(export))
        .route("/partenariats/dates/{id}/annuler", post(annuler_date))
        .route("/partenariats/inscriptions/{id}", post(decider))
}

#[derive(Deserialize)]
struct EtabQuery {
    #[serde(default)]
    etablissement_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct StatutBody {
    statut: String,
}

macro_rules! acteur {
    ($s:ident) => {
        ($s.etablissement_id, $s.user_id, $s.role.as_str())
    };
}

async fn publiques(
    State(s): State<AppState>,
    t: TenantHote,
    Query(q): Query<EtabQuery>,
) -> Res<Json<Vec<PartPubliqueDto>>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(s.ent.part_publiques(e).await.map_err(map)?))
}

async fn publique(
    State(s): State<AppState>,
    t: TenantHote,
    Path(slug): Path<String>,
    Query(q): Query<EtabQuery>,
) -> Res<Json<PartPubliqueDto>> {
    let e = t.etablissement_effectif(q.etablissement_id)?;
    Ok(Json(s.ent.part_publique(e, &slug).await.map_err(map)?))
}

async fn famille(State(s): State<AppState>, se: EntSession) -> Res<Json<PartFamilleDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(s.ent.part_famille(e, u, r).await.map_err(map)?))
}

async fn inscrire(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartInscrireBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .part_inscrire_famille(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(StatusCode::CREATED)
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .part_annuler_famille(e, u, r, id)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creneau(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartCreneauBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .part_creneau_famille(e, u, r, id, b.creneau_id)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PartOffreDto>>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(s.ent.part_liste(e, u, r).await.map_err(map)?))
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<PartOffreBody>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let (e, u, r) = acteur!(se);
    let id = s.ent.part_creer(e, u, r, &b).await.map_err(map)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn detail(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PartDetailDto>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(s.ent.part_detail(e, u, r, id).await.map_err(map)?))
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartOffreBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.part_modifier(e, u, r, id, &b).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn supprimer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.part_supprimer(e, u, r, id).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn statut(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<StatutBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .part_statut(e, u, r, id, &b.statut)
        .await
        .map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ajouter_date(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartDateBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent
        .part_ajouter_date(e, u, r, id, &b)
        .await
        .map_err(map)?;
    Ok(StatusCode::CREATED)
}

async fn annuler_date(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.part_annuler_date(e, u, r, id).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn lot(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartLotBody>,
) -> Res<Json<u64>> {
    let (e, u, r) = acteur!(se);
    Ok(Json(
        s.ent
            .part_inscrire_lot(e, u, r, id, &b)
            .await
            .map_err(map)?,
    ))
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartDecisionBody>,
) -> Res<StatusCode> {
    let (e, u, r) = acteur!(se);
    s.ent.part_decider(e, u, r, id, &b).await.map_err(map)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn export(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let (e, u, r) = acteur!(se);
    let csv = s.ent.part_export(e, u, r, id).await.map_err(map)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"partenariat.csv\"",
            ),
            (header::CACHE_CONTROL, "private, no-store"),
        ],
        csv,
    ))
}
