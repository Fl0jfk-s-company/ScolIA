//! Routes du lot T14 du socle 10 : ateliers à inscription (EDT-209, EDT-210).
//!
//! L'autorité est `ent-db` (`edt.choix_eleves` pour la gestion ; l'élève et ses responsables pour leurs vœux) : ces routes ne
//! font que traduire HTTP ↔ service. L'établissement et la personne viennent de la session.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_types::edt_ateliers::{
    AffectationAtelierBody, BilanRepartitionDto, CampagneAtelierDto, DetailCampagneAtelierDto,
    MaCampagneAtelierDto, NouvelAtelierBody, NouvelleCampagneAtelierBody, VoeuxAtelierBody,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/edt/ateliers-inscription/campagnes",
            get(lister).post(creer),
        )
        .route("/edt/ateliers-inscription/campagnes/{id}", get(detail))
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/ateliers",
            post(ajouter),
        )
        .route("/edt/ateliers-inscription/ateliers/{id}", delete(retirer))
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/ouvrir",
            post(ouvrir),
        )
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/clore",
            post(clore),
        )
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/repartir",
            post(repartir),
        )
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/affectations",
            put(affecter),
        )
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/publier",
            post(publier),
        )
        .route(
            "/edt/ateliers-inscription/campagnes/{id}/voeux",
            put(saisir),
        )
        .route("/edt/ateliers-inscription/mes", get(mes))
}

async fn lister(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<CampagneAtelierDto>>> {
    Ok(Json(
        s.ent
            .edt_choix_campagnes(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<NouvelleCampagneAtelierBody>,
) -> Res<(StatusCode, Json<CampagneAtelierDto>)> {
    let c = s
        .ent
        .edt_choix_creer_campagne(&acteur(&session), &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn detail(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DetailCampagneAtelierDto>> {
    Ok(Json(
        s.ent
            .edt_choix_detail(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NouvelAtelierBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_ajouter_atelier(&acteur(&session), id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_retirer_atelier(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_ouvrir(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn clore(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_clore(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn repartir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BilanRepartitionDto>> {
    Ok(Json(
        s.ent
            .edt_choix_repartir(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn affecter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AffectationAtelierBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_affecter(&acteur(&session), id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn publier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_publier(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn saisir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VoeuxAtelierBody>,
) -> Res<StatusCode> {
    s.ent
        .edt_choix_saisir(&acteur(&session), id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct MesQuery {
    #[serde(default)]
    eleve_id: Option<Uuid>,
}

async fn mes(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<MesQuery>,
) -> Res<Json<Vec<MaCampagneAtelierDto>>> {
    Ok(Json(
        s.ent
            .edt_choix_mes(&acteur(&session), q.eleve_id)
            .await
            .map_err(map_db)?,
    ))
}
