//! Routes du lot T6 du socle 10 : contraintes d'établissement et campagne de vœux (EDT-122 à 125, 140 à 146, 197).
//!
//! L'autorité est `ent-db` (`edt.contraintes_gerer`, `edt.voeux_gerer`, `edt.voeux_arbitrer`, `edt.voeux_saisir`) : ces routes
//! ne font que traduire HTTP ↔ service. L'établissement et la personne viennent de la session : un professeur ne peut ni
//! viser le vœu d'un collègue (404) ni lire la liste d'une campagne (403).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::edt_contraintes_etab::{
    CmdContrainteEtab, ContrainteEtab, RapportReconduction, RapportReprise083,
};
use ent_db::edt_diagnostic::RapportDiagnostic;
use ent_db::edt_voeux::{Campagne, CmdCampagne, CmdVoeu, Relance, SyntheseVoeux, Voeu};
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
            "/edt/annees/{id}/contraintes",
            get(contraintes_lister).post(contrainte_creer),
        )
        .route("/edt/contraintes/{id}", delete(contrainte_retirer))
        .route(
            "/edt/annees/{id}/contraintes/reconduire",
            post(contraintes_reconduire),
        )
        .route(
            "/edt/annees/{id}/contraintes/reprise-083",
            post(contraintes_reprise),
        )
        .route("/edt/versions/{id}/diagnostic", get(diagnostic))
        .route("/edt/annees/{id}/heures", get(heures_annuelles))
        .route(
            "/edt/voeux/campagnes",
            get(campagnes_lister).post(campagne_creer),
        )
        .route("/edt/voeux/campagnes/{id}/ouvrir", post(campagne_ouvrir))
        .route(
            "/edt/voeux/campagnes/{id}/relancer",
            post(campagne_relancer),
        )
        .route("/edt/voeux/campagnes/{id}/clore", post(campagne_clore))
        .route("/edt/voeux/campagnes/{id}/synthese", get(synthese))
        .route(
            "/edt/voeux/campagnes/{id}/voeux",
            get(voeux_lister).post(voeu_poser),
        )
        .route("/edt/voeux/campagnes/{id}/mes-voeux", get(mes_voeux))
        .route("/edt/voeux/campagnes/{id}/reconduction", get(propositions))
        .route(
            "/edt/voeux/campagnes/{id}/reconduire/{voeu}",
            post(reconduire),
        )
        .route("/edt/voeux/{id}", put(voeu_modifier).delete(voeu_retirer))
        .route("/edt/voeux/{id}/arbitrage", post(arbitrer))
}

#[derive(Debug, Deserialize)]
struct RetireesQuery {
    #[serde(default)]
    avec_retirees: bool,
}

async fn contraintes_lister(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee): Path<Uuid>,
    Query(q): Query<RetireesQuery>,
) -> Res<Json<Vec<ContrainteEtab>>> {
    Ok(Json(
        s.ent
            .edt_contraintes_etab_lister(&acteur(&session), annee, q.avec_retirees)
            .await
            .map_err(map_db)?,
    ))
}

async fn contrainte_creer(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee): Path<Uuid>,
    Json(mut cmd): Json<CmdContrainteEtab>,
) -> Res<(StatusCode, Json<ContrainteEtab>)> {
    cmd.annee_id = annee;
    let c = s
        .ent
        .edt_contrainte_etab_creer(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn contrainte_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_contrainte_etab_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct ReconduireBody {
    source_annee_id: Uuid,
}

async fn contraintes_reconduire(
    State(s): State<AppState>,
    session: EntSession,
    Path(cible): Path<Uuid>,
    Json(b): Json<ReconduireBody>,
) -> Res<Json<RapportReconduction>> {
    Ok(Json(
        s.ent
            .edt_contraintes_etab_reconduire(&acteur(&session), b.source_annee_id, cible)
            .await
            .map_err(map_db)?,
    ))
}

async fn contraintes_reprise(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee): Path<Uuid>,
) -> Res<Json<RapportReprise083>> {
    Ok(Json(
        s.ent
            .edt_contraintes_etab_reprendre_083(&acteur(&session), annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagnes_lister(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<Campagne>>> {
    Ok(Json(
        s.ent
            .edt_voeu_campagnes_lister(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(cmd): Json<CmdCampagne>,
) -> Res<(StatusCode, Json<Campagne>)> {
    let c = s
        .ent
        .edt_voeu_campagne_creer(&acteur(&session), &cmd)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn campagne_ouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Campagne>> {
    Ok(Json(
        s.ent
            .edt_voeu_campagne_ouvrir(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_relancer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Relance>> {
    Ok(Json(
        s.ent
            .edt_voeu_campagne_relancer(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn campagne_clore(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Campagne>> {
    Ok(Json(
        s.ent
            .edt_voeu_campagne_clore(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn synthese(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SyntheseVoeux>> {
    Ok(Json(
        s.ent
            .edt_voeux_synthese(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AgentQuery {
    #[serde(default)]
    agent: Option<Uuid>,
}

async fn voeux_lister(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<AgentQuery>,
) -> Res<Json<Vec<Voeu>>> {
    Ok(Json(
        s.ent
            .edt_voeux_lister_campagne(&acteur(&session), id, q.agent)
            .await
            .map_err(map_db)?,
    ))
}

async fn voeu_poser(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(cmd): Json<CmdVoeu>,
) -> Res<(StatusCode, Json<Voeu>)> {
    let v = s
        .ent
        .edt_voeu_poser(&acteur(&session), id, &cmd)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn mes_voeux(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Voeu>>> {
    Ok(Json(
        s.ent
            .edt_voeux_mes(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn propositions(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Voeu>>> {
    Ok(Json(
        s.ent
            .edt_voeux_reconduction_propositions(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn reconduire(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, voeu)): Path<(Uuid, Uuid)>,
) -> Res<(StatusCode, Json<Voeu>)> {
    let v = s
        .ent
        .edt_voeu_reconduire(&acteur(&session), id, voeu)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn voeu_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(cmd): Json<CmdVoeu>,
) -> Res<Json<Voeu>> {
    Ok(Json(
        s.ent
            .edt_voeu_modifier(&acteur(&session), id, &cmd)
            .await
            .map_err(map_db)?,
    ))
}

async fn voeu_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .edt_voeu_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct ArbitrageBody {
    decision: String,
    #[serde(default)]
    reponse: Option<String>,
}

async fn arbitrer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArbitrageBody>,
) -> Res<Json<Voeu>> {
    Ok(Json(
        s.ent
            .edt_voeu_arbitrer(&acteur(&session), id, &b.decision, b.reponse.as_deref())
            .await
            .map_err(map_db)?,
    ))
}

#[derive(serde::Deserialize)]
struct FiltreHeures {
    semaines: Option<u32>,
}

/// EDT-232 : heures dues, faites et placées sur l'année (`edt.publication_lire`).
async fn heures_annuelles(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    axum::extract::Query(f): axum::extract::Query<FiltreHeures>,
) -> Res<Json<ent_types::edt_heures::HeuresAnnuellesDto>> {
    Ok(Json(
        s.ent
            .edt_heures_annuelles(&acteur(&session), id, f.semaines)
            .await
            .map_err(map_db)?,
    ))
}

/// EDT-120 : diagnostic de faisabilité d'une version, sans écriture (`edt.publication_lire`).
async fn diagnostic(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RapportDiagnostic>> {
    Ok(Json(
        s.ent
            .edt_diagnostic(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}
