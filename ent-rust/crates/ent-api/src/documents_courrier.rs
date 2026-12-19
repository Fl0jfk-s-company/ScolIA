//! Routes du socle 7, lot D12 (partie courrier) : le registre du courrier (arrivée, départ, affectation, suite,
//! scan, avis de réception, recherche, « mon courrier », rappel).
//!
//! L'établissement et l'acteur viennent de la session, jamais du corps. Aucune règle ici : `ent-db` vérifie les droits
//! (`documents.courrier.gerer`, courriers C3 réservés à la direction et à la personne affectée) et la cohérence.
//! Les réponses portent des noms de correspondants : jamais gardées en cache. **Aucune route sans session.**

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, Utc};
use ent_db::documents_courrier::Acteur;
use ent_types::documents_courrier::{
    AffectationCourrierBody, CourrierDto, FiltreCourrier, SaisieArrivee, SaisieDepart,
    SuiteCourrier,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/courrier", get(lister))
        .route("/documents/courrier/arrivees", post(arrivee))
        .route("/documents/courrier/departs", post(depart))
        .route("/documents/courrier/mon", get(mon_courrier))
        .route("/documents/courrier/en-retard", get(en_retard))
        .route("/documents/courrier/{id}/affectation", put(affecter))
        .route("/documents/courrier/{id}/suite", post(suite))
        .route("/documents/courrier/{id}/scan", post(scan))
        .route(
            "/documents/courrier/{id}/avis-reception",
            post(avis_reception),
        )
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn sans_cache<T: serde::Serialize>(j: T) -> axum::response::Response {
    let mut r = axum::response::IntoResponse::into_response(Json(j));
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

async fn arrivee(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SaisieArrivee>,
) -> Res<(StatusCode, Json<CourrierDto>)> {
    let c = s
        .ent
        .enregistrer_courrier_arrive_for_actor(&acteur(&se), &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c.into())))
}

async fn depart(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<SaisieDepart>,
) -> Res<(StatusCode, Json<CourrierDto>)> {
    let c = s
        .ent
        .enregistrer_courrier_parti_for_actor(&acteur(&se), &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c.into())))
}

async fn lister(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreCourrier>,
) -> Res<axum::response::Response> {
    let l = s
        .ent
        .lister_courriers_for_actor(&acteur(&se), &f)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter().map(CourrierDto::from).collect::<Vec<_>>(),
    ))
}

async fn mon_courrier(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .mon_courrier_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter().map(CourrierDto::from).collect::<Vec<_>>(),
    ))
}

async fn en_retard(State(s): State<AppState>, se: EntSession) -> Res<axum::response::Response> {
    let l = s
        .ent
        .courriers_en_retard_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(
        l.into_iter().map(CourrierDto::from).collect::<Vec<_>>(),
    ))
}

async fn affecter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AffectationCourrierBody>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .affecter_courrier_for_actor(&acteur(&se), id, b.user_id, b.service, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(CourrierDto::from(c)))
}

#[derive(Debug, Deserialize)]
struct SuiteBody {
    suite: SuiteCourrier,
}

async fn suite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SuiteBody>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .changer_suite_courrier_for_actor(&acteur(&se), id, b.suite, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(CourrierDto::from(c)))
}

#[derive(Debug, Deserialize)]
struct DocumentBody {
    document_id: Uuid,
}

async fn scan(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DocumentBody>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .joindre_scan_courrier_for_actor(&acteur(&se), id, b.document_id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(CourrierDto::from(c)))
}

#[derive(Debug, Deserialize)]
struct AvisBody {
    document_id: Uuid,
    recu_le: NaiveDate,
}

async fn avis_reception(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvisBody>,
) -> Res<axum::response::Response> {
    let c = s
        .ent
        .joindre_ar_courrier_for_actor(&acteur(&se), id, b.document_id, b.recu_le, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(CourrierDto::from(c)))
}
