//! Socle 7, lot D16 : routes de l'accès temporaire filigrané et du dossier de contrôle. Les droits sont relus par `ent-db`.

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::documents_acces::DemandeAcces;
use ent_db::Acteur;
use ent_types::documents_acces::{
    AccesTemporaireDto, DemandeAccesDto, DocumentAccesDto, DossierControleDto,
};
use ent_types::documents_lots::CreationLotDto;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/documents/acces", get(lister).post(ouvrir))
        .route("/documents/acces/{id}/cloture", post(clore))
        .route("/documents/acces/{id}/documents/{document}", get(consulter))
        .route("/documents/dossier-controle", post(dossier))
}

fn acteur(se: &EntSession) -> Acteur<'_> {
    Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    }
}

fn fichier(octets: Vec<u8>, type_mime: &'static str, disposition: &'static str) -> Response {
    let mut r = Response::new(Body::from(octets));
    let h = r.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static(type_mime));
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(disposition),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    r
}

async fn lister(State(s): State<AppState>, se: EntSession) -> Res<Response> {
    let l = s
        .ent
        .acces_temporaires_for_actor(&acteur(&se))
        .await
        .map_err(map_db)?;
    let dto: Vec<AccesTemporaireDto> = l
        .into_iter()
        .map(|x| AccesTemporaireDto {
            id: x.id,
            motif: x.motif,
            libelle: x.libelle,
            jusqu_au: x.jusqu_au,
            clos: x.clos,
            documents: x
                .documents
                .into_iter()
                .map(|d| DocumentAccesDto {
                    document_id: d.document_id,
                    titre: d.titre,
                })
                .collect(),
            nb_beneficiaires: x.nb_beneficiaires,
            nb_consultations: x.nb_consultations,
        })
        .collect();
    let mut r = Json(dto).into_response();
    r.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(r)
}

async fn ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DemandeAccesDto>,
) -> Res<Json<CreationLotDto>> {
    let id = s
        .ent
        .ouvrir_acces_temporaire_for_actor(
            &acteur(&se),
            DemandeAcces {
                motif: b.motif,
                libelle: b.libelle,
                emails: b.emails,
                documents: b.documents,
                jusqu_au: b.jusqu_au,
            },
        )
        .await
        .map_err(map_db)?;
    Ok(Json(CreationLotDto { id }))
}

async fn clore(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent
        .clore_acces_temporaire_for_actor(&acteur(&se), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn consulter(
    State(s): State<AppState>,
    se: EntSession,
    Path((id, document)): Path<(Uuid, Uuid)>,
) -> Res<Response> {
    let pdf = s
        .ent
        .consulter_acces_temporaire_for_actor(&acteur(&se), id, document)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        pdf,
        "application/pdf",
        "inline; filename=\"consultation.pdf\"",
    ))
}

async fn dossier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DossierControleDto>,
) -> Res<Response> {
    let zip = s
        .ent
        .dossier_de_controle_for_actor(&acteur(&se), &b.libelle, &b.documents)
        .await
        .map_err(map_db)?;
    Ok(fichier(
        zip,
        "application/zip",
        "attachment; filename=\"dossier-controle.zip\"",
    ))
}
