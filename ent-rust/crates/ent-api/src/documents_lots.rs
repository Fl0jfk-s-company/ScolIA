//! Socle 7, lot D7 : routes des envois de documents par lot (aperçu, enregistrement, suivi, impression).
//! L'établissement et l'acteur viennent de la session ; les droits sont relus par `ent-db`.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::documents_lots::{CritereLot, EleveLot, EtatLot};
use ent_db::Acteur;
use ent_types::documents_lots::{
    ApercuLotDto, CreationLotDto, DemandeLotDto, DetailLotDto, EleveLotDto, LotDto,
    TraitementLotDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::moteur_documents::MoteurDocuments;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/lots", get(lots).post(creer))
        .route("/documents/lots/apercu", post(apercu))
        .route("/documents/lots/{id}", get(detail))
        .route("/documents/lots/{id}/traitement", post(traiter))
        .route("/documents/lots/{id}/annulation", post(annuler))
        .route("/documents/lots/{id}/impression", get(impression))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn sans_cache<T: serde::Serialize>(j: T) -> Response {
    let mut r = Json(j).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}

fn critere(d: &DemandeLotDto) -> CritereLot {
    CritereLot {
        classe: d.classe.clone(),
        niveau: d.niveau.clone(),
        eleve_ids: d.eleve_ids.clone(),
    }
}

fn eleve(e: EleveLot, motif: Option<String>) -> EleveLotDto {
    EleveLotDto {
        eleve_id: e.eleve_id,
        nom: e.nom,
        prenom: e.prenom,
        classe: e.classe,
        motif_ecart: motif,
    }
}

fn lot(l: EtatLot) -> LotDto {
    LotDto {
        id: l.id,
        libelle: l.libelle,
        etat: l.etat,
        programme_le: l.programme_le,
        cree_le: l.cree_le,
        total: l.total,
        emis: l.emis,
        ecartes: l.ecartes,
    }
}

async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeLotDto>,
) -> Res<Response> {
    let a = s
        .ent
        .apercu_envoi_for_actor(&acteur(&se), &b.nature_code, &critere(&b))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(ApercuLotDto {
        prets: a.prets.into_iter().map(|e| eleve(e, None)).collect(),
        ecartes: a
            .ecartes
            .into_iter()
            .map(|(e, m)| eleve(e, Some(m)))
            .collect(),
    }))
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeLotDto>,
) -> Res<Response> {
    let id = s
        .ent
        .creer_envoi_for_actor(&acteur(&se), &b.nature_code, &critere(&b), b.programme_le)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(CreationLotDto { id }))
}

async fn lots(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .envois_documents_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    Ok(sans_cache(l.into_iter().map(lot).collect::<Vec<_>>()))
}

async fn detail(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let d = s
        .ent
        .envoi_documents_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(sans_cache(DetailLotDto {
        lot: lot(d.lot),
        ecartes: d
            .ecartes
            .into_iter()
            .map(|(e, m)| eleve(e, Some(m)))
            .collect(),
    }))
}

async fn traiter(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Response> {
    let moteur = MoteurDocuments::depuis_env();
    let b = s
        .ent
        .traiter_envoi_for_actor(&acteur(&se), id, &moteur.moteur())
        .await
        .map_err(map_db)?;
    Ok(sans_cache(TraitementLotDto {
        emis: b.emis,
        ecartes: b.ecartes,
        restants: b.restants,
    }))
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .annuler_envoi_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct OptionsImpression {
    #[serde(default)]
    sans_compte: bool,
}

/// Les plis et les étiquettes, en archive : jamais en cache ni interprétée.
async fn impression(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(o): Query<OptionsImpression>,
) -> Res<Response> {
    let zip = s
        .ent
        .imprimer_envoi_for_actor(&acteur(&se), id, o.sans_compte)
        .await
        .map_err(map_db)?;
    let mut r = Response::new(Body::from(zip));
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/zip"),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"envoi-scolia.zip\""),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    Ok(r)
}
