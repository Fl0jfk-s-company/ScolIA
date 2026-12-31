//! Routes `/eva/v4b/*` du lot V4b « séances de rattrapage, sujets adaptés, partage avec l'AESH, conflits
//! d'accompagnement » (socle 21, complément de V4).
//!
//! L'autorité est `ent-db` (`evaluations_v4b.rs`) : organisateur (vie scolaire, direction), surveillant de la séance,
//! droits du cours, AESH de l'élève, élève visible, module santé. Ces routes ne font que traduire HTTP ↔ service.
//! **Personnel seulement** : la famille et l'élève reçoivent 403 sur toutes. Le jour de référence est celui de
//! l'établissement.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine as _;
use chrono::NaiveDate;
use ent_db::cahier::FichierDepot;
use ent_db::upload::{PolitiqueFichiers, UsageFichier};
use ent_types::evaluations_v4b::{
    AnnulerSeanceBody, ConflitAccompagnementDto, ConstaterBody, CreerSeanceRattrapageBody,
    DeposerSujetBody, InscriptionProfesseurDto, InscrireBody, LienSujetDto, PartageDto,
    PartagerSujetBody, PreparationDto, RappelSujetAdapteDto, SeanceDetailDto, SeanceRattrapageDto,
    SujetDto, SujetPartageAeshDto,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    // Un sujet suit la politique des ressources du professeur (cahier de textes) : même plafond de corps.
    let limite = DefaultBodyLimit::max(
        PolitiqueFichiers::depuis_env().limite_corps_base64(UsageFichier::PieceCahier),
    );
    Router::new()
        .route("/eva/v4b/seances", post(creer_seance).get(seances))
        .route("/eva/v4b/seances/{id}", get(seance))
        .route("/eva/v4b/seances/{id}/annuler", post(annuler_seance))
        .route("/eva/v4b/seances/{id}/inscriptions", post(inscrire))
        .route(
            "/eva/v4b/inscriptions/{id}/retirer",
            post(retirer_inscription),
        )
        .route("/eva/v4b/inscriptions/{id}/constat", post(constater))
        .route(
            "/eva/v4b/evaluations/{id}/inscriptions",
            get(inscriptions_evaluation),
        )
        .route(
            "/eva/v4b/evaluations/{id}/sujets",
            post(deposer_sujet).layer(limite).get(sujets),
        )
        .route("/eva/v4b/sujets/{id}/retirer", post(retirer_sujet))
        .route("/eva/v4b/sujets/{id}/lien", post(lien_sujet))
        .route("/eva/v4b/sujets/{id}/partages", get(partages_possibles).post(partager))
        .route("/eva/v4b/partages/{id}/retirer", post(retirer_partage))
        .route("/eva/v4b/aesh/sujets", get(sujets_aesh))
        .route("/eva/v4b/evaluations/{id}/preparation", get(preparation))
        .route("/eva/v4b/rappels-sujets-adaptes", get(rappels))
        .route("/eva/v4b/conflits-accompagnement", get(conflits))
}

async fn jour(s: &AppState, session: &EntSession) -> Res<NaiveDate> {
    s.ent
        .aujourdhui_etablissement(session.etablissement_id)
        .await
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PlageQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn creer_seance(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CreerSeanceRattrapageBody>,
) -> Res<(StatusCode, Json<SeanceRattrapageDto>)> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_creer_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            &b,
        )
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn seances(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<PlageQuery>,
) -> Res<Json<Vec<SeanceRattrapageDto>>> {
    s.ent
        .eva_v4b_seances_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn seance(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceDetailDto>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn annuler_seance(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerSeanceBody>,
) -> Res<Json<SeanceRattrapageDto>> {
    s.ent
        .eva_v4b_annuler_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn inscrire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<InscrireBody>,
) -> Res<Json<SeanceDetailDto>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_inscrire_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
            &b,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_inscription(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .eva_v4b_retirer_inscription_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn constater(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConstaterBody>,
) -> Res<StatusCode> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_constater_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
            &b,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn inscriptions_evaluation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<InscriptionProfesseurDto>>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_inscriptions_evaluation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deposer_sujet(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeposerSujetBody>,
) -> Res<(StatusCode, Json<SujetDto>)> {
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "contenu_base64 invalide".to_string(),
            )
        })?;
    let fichier = FichierDepot {
        nom: b.nom,
        mime_type: b.mime_type,
        contenu,
    };
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_deposer_sujet_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
            &b.genre,
            &b.eleves,
            &fichier,
        )
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn sujets(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SujetDto>>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_sujets_evaluation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer_sujet(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_retirer_sujet_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn lien_sujet(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LienSujetDto>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_lien_sujet_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn partager(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PartagerSujetBody>,
) -> Res<(StatusCode, Json<PartageDto>)> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_partager_sujet_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
            &b,
        )
        .await
        .map(|r| (StatusCode::CREATED, Json(r)))
        .map_err(map_db)
}

async fn retirer_partage(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_retirer_partage_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn sujets_aesh(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SujetPartageAeshDto>>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_sujets_aesh_for_actor(session.etablissement_id, session.user_id, &session.role, j)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn preparation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PreparationDto>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_preparation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rappels(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<RappelSujetAdapteDto>>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_rappels_sujets_adaptes_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn conflits(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<PlageQuery>,
) -> Res<Json<Vec<ConflitAccompagnementDto>>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_conflits_accompagnement_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn partages_possibles(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_types::evaluations_v4b::PartagePossibleDto>>> {
    let j = jour(&s, &session).await?;
    s.ent
        .eva_v4b_partages_possibles_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
