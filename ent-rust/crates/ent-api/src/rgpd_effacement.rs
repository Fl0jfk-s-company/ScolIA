//! Socle 27, palier G12 : **effacement accordé** à une demande de droit et **accès après la sortie** d'un élève.
//!
//! Les droits sont contrôlés par le service. Effacer se fait en deux temps, par deux personnes : préparer (`droits.traiter`),
//! puis valider (`droits.arbitrer`) ; la validation exécute aussitôt.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_db::conservation_sortie::{DatesFermeture, ReglageSortie, SortieAcces};
use ent_types::rgpd_effacement::{AnnulerEffacementReq, EffacementVueDto, PreparerEffacementReq};
use ent_types::sortie_acces::{
    ChoisirDatesSortieReq, ReglageSortieDto, SortieAccesDto, SortiesAccesDto,
};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub(crate) fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/rgpd/demandes/{id}/effacement",
            get(dossier).post(preparer),
        )
        .route("/rgpd/demandes/{id}/effacement/validation", post(valider))
        .route("/rgpd/demandes/{id}/effacement/annulation", post(annuler))
        .route("/conservation/sorties", get(sorties))
        .route("/conservation/sorties/reglage", put(regler))
        .route("/conservation/sorties/{eleve}/dates", post(choisir_dates))
}

async fn dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EffacementVueDto>> {
    Ok(Json(
        s.ent
            .effacement_dossier(se.etablissement_id, se.user_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreparerEffacementReq>,
) -> Res<Json<EffacementVueDto>> {
    Ok(Json(
        s.ent
            .effacement_preparer(se.etablissement_id, se.user_id, &se.role, id, &b.codes)
            .await
            .map_err(map_db)?,
    ))
}

async fn valider(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EffacementVueDto>> {
    Ok(Json(
        s.ent
            .effacement_valider(se.etablissement_id, se.user_id, &se.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerEffacementReq>,
) -> Res<Json<EffacementVueDto>> {
    Ok(Json(
        s.ent
            .effacement_annuler(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
            .await
            .map_err(map_db)?,
    ))
}

fn reglage_dto(r: ReglageSortie) -> ReglageSortieDto {
    ReglageSortieDto {
        compte_eleve_mois: r.compte_eleve_mois,
        acces_famille_mois: r.acces_famille_mois,
        prevenir_famille: r.prevenir_famille,
    }
}

fn sortie_dto(l: SortieAcces) -> SortieAccesDto {
    SortieAccesDto {
        eleve_id: l.sortie.eleve_id,
        eleve: l.eleve,
        sortie_le: l.sortie.sortie_le,
        compte_ferme_le: l.sortie.acces_ferme_le,
        compte_ferme: l.sortie.compte_desactive,
        famille_ferme_le: l.sortie.famille_ferme_le,
        famille_fermee: l.sortie.famille_fermee,
        famille_prevenue: l.sortie.famille_prevenue,
        dates_manuelles: l.sortie.dates_manuelles,
    }
}

async fn sorties(State(s): State<AppState>, se: EntSession) -> Res<Json<SortiesAccesDto>> {
    let (etab, user, role) = (se.etablissement_id, se.user_id, se.role.as_str());
    let lignes = s
        .ent
        .sorties_acces(etab, user, role)
        .await
        .map_err(map_db)?;
    let reglage = s
        .ent
        .sortie_reglage(etab, user, role)
        .await
        .map_err(map_db)?;
    let peut = |a| s.ent.a_action_etablissement(etab, user, role, a);
    Ok(Json(SortiesAccesDto {
        reglage: Some(reglage_dto(reglage)),
        peut_regler: peut(ent_auth::Action::ConservationReglesProposer)
            .await
            .map_err(map_db)?,
        peut_modifier: peut(ent_auth::Action::ElevesSortie).await.map_err(map_db)?,
        sorties: lignes.into_iter().map(sortie_dto).collect(),
    }))
}

async fn regler(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ReglageSortieDto>,
) -> Res<Json<ReglageSortieDto>> {
    let r = ReglageSortie {
        compte_eleve_mois: b.compte_eleve_mois,
        acces_famille_mois: b.acces_famille_mois,
        prevenir_famille: b.prevenir_famille,
    };
    Ok(Json(reglage_dto(
        s.ent
            .sortie_regler(se.etablissement_id, se.user_id, &se.role, r)
            .await
            .map_err(map_db)?,
    )))
}

async fn choisir_dates(
    State(s): State<AppState>,
    se: EntSession,
    Path(eleve): Path<Uuid>,
    Json(b): Json<ChoisirDatesSortieReq>,
) -> Res<Json<SortiesAccesDto>> {
    let dates = DatesFermeture {
        eleve: b.compte_ferme_le,
        famille: b.famille_ferme_le,
    };
    s.ent
        .sortie_choisir_dates(
            se.etablissement_id,
            se.user_id,
            &se.role,
            eleve,
            dates,
            &b.motif,
        )
        .await
        .map_err(map_db)?;
    sorties(State(s), se).await
}
