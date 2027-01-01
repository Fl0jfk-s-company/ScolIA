//! Routes du lot T1 du socle 10 : construire une version d'emploi du temps (brouillons, placements,
//! conflits, reprise de l'emploi du temps importé).
//!
//! L'autorité est `ent-db` (`edt.gerer`, lecture réservée au personnel) : ces routes ne font que
//! traduire HTTP ↔ service. L'établissement vient de la session.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::edt_versions::{
    ConflitPlan, NouveauPlacement, PlacementEdt, PositionPlacement, RapportReprise, VersionEdt,
};
use ent_types::edt_t1::{
    BesoinEdtDto, EchangePlacementBody, NouveauPlacementBody, NouvelleVersionBody, PositionPlacementDto, ReglerBesoinBody,
    VerrousBody,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/edt/annees/{id}/versions", get(versions).post(creer))
        .route("/edt/annees/{id}/reprise", post(reprendre))
        .route("/edt/versions/{id}", delete(abandonner))
        .route("/edt/versions/{id}/besoins", get(besoins))
        .route("/edt/versions/{id}/besoins/{cours}", put(regler_besoin))
        .route("/edt/versions/{id}/placements", get(placements).post(placer))
        .route("/edt/versions/{id}/conflits", get(conflits))
        .route("/edt/placements/{id}", put(deplacer).delete(retirer))
        .route("/edt/placements/{id}/echanger", post(echanger))
        .route("/edt/versions/{id}/verrous", post(verrouiller))
}

fn position(p: PositionPlacementDto) -> PositionPlacement {
    PositionPlacement {
        jour_semaine: p.jour_semaine,
        creneau_debut_code: p.creneau_debut_code,
        duree_creneaux: p.duree_creneaux,
        semaine_type: p.semaine_type,
        lieux: p.lieux,
    }
}

async fn versions(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<Vec<VersionEdt>>> {
    let v = s.ent.edt_versions(&acteur(&session), annee).await;
    Ok(Json(v.map_err(map_db)?))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee): Path<Uuid>,
    Json(b): Json<NouvelleVersionBody>,
) -> Res<(StatusCode, Json<VersionEdt>)> {
    let v = s
        .ent
        .edt_version_creer(
            &acteur(&session),
            annee,
            &b.libelle,
            b.base_version_id,
            b.periode_libelle.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn reprendre(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<RapportReprise>> {
    let r = s.ent.edt_reprendre_creneaux(&acteur(&session), annee).await;
    Ok(Json(r.map_err(map_db)?))
}

async fn abandonner(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_version_abandonner(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn placements(
    State(s): State<AppState>,
    session: EntSession,
    Path(version): Path<Uuid>,
) -> Res<Json<Vec<PlacementEdt>>> {
    let p = s.ent.edt_placements(&acteur(&session), version).await;
    Ok(Json(p.map_err(map_db)?))
}

async fn placer(
    State(s): State<AppState>,
    session: EntSession,
    Path(version_id): Path<Uuid>,
    Json(b): Json<NouveauPlacementBody>,
) -> Res<(StatusCode, Json<PlacementEdt>)> {
    let cmd = NouveauPlacement {
        version_id,
        cours_id: b.cours_id,
        position: position(b.position),
    };
    let p = s.ent.edt_placement_creer(&acteur(&session), cmd).await;
    Ok((StatusCode::CREATED, Json(p.map_err(map_db)?)))
}

async fn besoins(
    State(s): State<AppState>,
    session: EntSession,
    Path(version): Path<Uuid>,
) -> Res<Json<Vec<BesoinEdtDto>>> {
    let b = s.ent.edt_besoins(&acteur(&session), version).await;
    Ok(Json(b.map_err(map_db)?))
}

async fn regler_besoin(
    State(s): State<AppState>,
    session: EntSession,
    Path((version, cours)): Path<(Uuid, Uuid)>,
    Json(b): Json<ReglerBesoinBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_besoin_regler(&acteur(&session), version, cours, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// `?barrette=true` : déplacer aussi les cours alignés posés sur la même case.
#[derive(Debug, serde::Deserialize)]
struct Barrette {
    #[serde(default)]
    barrette: bool,
}

async fn deplacer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Barrette>,
    Json(b): Json<PositionPlacementDto>,
) -> Res<Json<PlacementEdt>> {
    let a = acteur(&session);
    let p = if q.barrette {
        s.ent.edt_placement_deplacer_barrette(&a, id, position(b)).await
    } else {
        s.ent.edt_placement_deplacer(&a, id, position(b)).await
    };
    Ok(Json(p.map_err(map_db)?))
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_placement_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn conflits(
    State(s): State<AppState>,
    session: EntSession,
    Path(version): Path<Uuid>,
) -> Res<Json<Vec<ConflitPlan>>> {
    let c = s.ent.edt_version_conflits(&acteur(&session), version).await;
    Ok(Json(c.map_err(map_db)?))
}

async fn verrouiller(
    State(s): State<AppState>,
    session: EntSession,
    Path(version): Path<Uuid>,
    Json(b): Json<VerrousBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_placements_verrouiller(&acteur(&session), version, &b.placement_ids, b.verrouiller)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn echanger(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EchangePlacementBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_placements_echanger(&acteur(&session), id, b.avec)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}
