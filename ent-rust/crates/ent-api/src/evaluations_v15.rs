//! Routes `/eva/v15/*` du lot V15 « secrétariat des bulletins » (socle 21, EVA-244 à EVA-255).
//!
//! L'autorité est `ent-db` (`evaluations_v15.rs`) : droits du secrétariat (`bulletins.publier` ou `livrets.exporter`),
//! programmation réservée à `bulletins.publier`, droits du demandeur relus à l'instant, restriction jamais motivée.
//! Ces routes ne font que traduire HTTP ↔ service. **Personnel seulement** : la famille et l'élève reçoivent 403. Les
//! instants viennent de l'horloge du serveur ; le jour de référence est celui de l'établissement (côté base).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::evaluations_v15::{
    AjoutDestinatairesDto, AnnulerProgrammationBody, ControleBulletinsDto, ControlerBulletinsBody,
    DuplicataBody, EleveArchiveDto, GuichetEleveDto, LotImpressionDto, NonOuvertsBulletinsDto,
    ProduireLotBody, ProduireRelevesBody, ProgrammationDto, ProgrammerPublicationBody,
    RechercheArchivesBody, RegistreBody, RegistreDto, RelanceBulletinsDto, RemiseBulletinBody,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response, map_db};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/eva/v15/controles", post(controler))
        .route(
            "/eva/v15/programmations",
            post(programmer).get(programmations),
        )
        .route("/eva/v15/programmations/{id}/annuler", post(annuler))
        .route("/eva/v15/lots", post(produire_lot))
        .route("/eva/v15/non-ouverts", get(non_ouverts))
        .route("/eva/v15/non-ouverts/relancer", post(relancer))
        .route("/eva/v15/bulletins/{id}/remise", post(remise))
        .route("/eva/v15/bulletins/{id}/destinataires", post(destinataires))
        .route("/eva/v15/releves", post(releves))
        .route("/eva/v15/duplicata", post(duplicata))
        .route("/eva/v15/eleves/{id}/guichet", get(guichet))
        .route("/eva/v15/archives/recherche", post(rechercher))
        .route("/eva/v15/registres", post(registre))
        .route("/eva/v15/eleves/{id}/transfert", post(transfert))
        .route("/eva/v15/fichiers/{nature}/{id}", get(fichier))
}

async fn controler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ControlerBulletinsBody>,
) -> Res<(StatusCode, Json<ControleBulletinsDto>)> {
    s.ent
        .eva_v15_controler_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
            Utc::now(),
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn programmer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ProgrammerPublicationBody>,
) -> Res<(StatusCode, Json<ProgrammationDto>)> {
    s.ent
        .eva_v15_programmer_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
            Utc::now(),
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ClassePeriode {
    classe_id: Uuid,
    periode_id: Uuid,
}

async fn programmations(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ClassePeriode>,
) -> Res<Json<Vec<ProgrammationDto>>> {
    s.ent
        .eva_v15_programmations_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.classe_id,
            q.periode_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerProgrammationBody>,
) -> Res<Json<ProgrammationDto>> {
    s.ent
        .eva_v15_annuler_programmation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn non_ouverts(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ClassePeriode>,
) -> Res<Json<NonOuvertsBulletinsDto>> {
    s.ent
        .eva_v15_non_ouverts_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.classe_id,
            q.periode_id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relancer(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ClassePeriode>,
) -> Res<Json<RelanceBulletinsDto>> {
    s.ent
        .eva_v15_relancer_non_ouverts_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.classe_id,
            q.periode_id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn remise(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RemiseBulletinBody>,
) -> Res<StatusCode> {
    s.ent
        .eva_v15_noter_remise_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b,
            Utc::now(),
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn destinataires(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AjoutDestinatairesDto>> {
    s.ent
        .eva_v15_ajouter_destinataires_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn produire_lot(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ProduireLotBody>,
) -> Res<(StatusCode, Json<LotImpressionDto>)> {
    s.ent
        .eva_v15_produire_lot_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
            Utc::now(),
        )
        .await
        .map(|(d, _)| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn duplicata(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DuplicataBody>,
) -> Res<Response> {
    let (nom, octets) = s
        .ent
        .eva_v15_duplicata_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    attachment_response(octets, &nom, "application/pdf")
}

async fn guichet(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GuichetEleveDto>> {
    s.ent
        .eva_v15_guichet_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rechercher(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RechercheArchivesBody>,
) -> Res<Json<Vec<EleveArchiveDto>>> {
    s.ent
        .eva_v15_rechercher_archives_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
            Utc::now(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn releves(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ProduireRelevesBody>,
) -> Res<Response> {
    let (nom, octets) = s
        .ent
        .eva_v15_releves_lot_for_actor(session.etablissement_id, session.user_id, &session.role, &b)
        .await
        .map_err(map_db)?;
    attachment_response(octets, &nom, "application/pdf")
}

async fn registre(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RegistreBody>,
) -> Res<(StatusCode, Json<RegistreDto>)> {
    s.ent
        .eva_v15_constituer_registre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &b,
            Utc::now(),
        )
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn transfert(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Response> {
    let (dto, nom, octets) = s
        .ent
        .eva_v15_dossier_transfert_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    let mut r = attachment_response(octets, &nom, "application/pdf")?;
    if let Ok(v) = dto.id.to_string().parse() {
        r.headers_mut().insert("x-transfert-id", v);
    }
    Ok(r.into_response())
}

async fn fichier(
    State(s): State<AppState>,
    session: EntSession,
    Path((nature, id)): Path<(String, Uuid)>,
) -> Res<Response> {
    let (nom, octets) = s
        .ent
        .eva_v15_fichier_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &nature,
            id,
        )
        .await
        .map_err(map_db)?;
    attachment_response(octets, &nom, "application/pdf")
}
