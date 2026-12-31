//! Routes `/structure/groupes*`, `/structure/affectations*`, `/structure/eleves/...` du socle 5, lot S6 : groupes,
//! composition datée, changement de classe, règles de composition, dédoublement, correction.
//!
//! Aucune règle ici : droits (`referentiel.lire` pour la liste ; `structure.gerer`, `affectations.gerer`,
//! `groupes.composer`, `groupes.creer_activite` pour l'écriture, `referentiel.gerer` les couvre), cloisonnement par
//! l'établissement de la session, jour de l'établissement et validations sont dans `ent-db`. Les commandes ★
//! (changement de classe, lot, dédoublement, correction) sont des **aperçus par défaut** : `apercu: false` pour écrire.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::structure_composition::{
    AAffecter, ApercuChangementClasse, ApplicationRegle, ChangementClasseSaisie,
    CompositionResultat, CompositionSaisie, CorrectionResultat, CorrectionSaisie,
    DedoublementResultat, DedoublementSaisie, DemiGroupesResultat, DemiGroupesSaisie, LotResultat,
    LotSaisie, PropositionsGroupe,
};
use ent_db::structure_groupes::{
    GenerationResultat, GenerationSaisie, GroupeDetail, GroupeFerme, GroupeModif, GroupeSaisie,
    GroupeVue,
};
use ent_types::structure_demandes::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/structure/groupes", get(liste).post(creer))
        .route("/structure/groupes/generer", post(generer))
        .route("/structure/groupes/demi-groupes", post(demi_groupes))
        .route("/structure/groupes/activites", post(activite))
        .route("/structure/groupes/{id}", get(detail).put(modifier))
        .route("/structure/groupes/{id}/fermer", post(fermer))
        .route("/structure/groupes/{id}/composition", post(composition))
        .route("/structure/groupes/{id}/propositions", get(propositions))
        .route("/structure/groupes/{id}/regle", post(regle))
        .route("/structure/groupes/{id}/dedoubler", post(dedoubler))
        .route("/structure/eleves/classe", post(changer_classe))
        .route("/structure/affectations/lot", post(lot))
        .route("/structure/affectations/correction", post(correction))
        .route("/structure/demandes", get(demandes).post(demande_deposer))
        .route("/structure/demandes/contexte", get(demande_contexte))
        .route("/structure/demandes/{id}/avis", post(demande_avis))
        .route("/structure/demandes/{id}/decision", post(demande_decision))
        .route("/structure/demandes/{id}/retrait", post(demande_retrait))
        .route("/structure/a-affecter", get(a_affecter))
}

#[derive(Debug, Deserialize)]
struct ListeQuery {
    annee_id: Option<Uuid>,
    classe_id: Option<Uuid>,
    nature: Option<String>,
    #[serde(default)]
    fermes: bool,
    jour: Option<NaiveDate>,
}

async fn liste(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ListeQuery>,
) -> Res<Json<Vec<GroupeVue>>> {
    Ok(Json(
        s.ent
            .structure_groupes_liste(
                &acteur(&session),
                q.annee_id,
                q.classe_id,
                q.nature.as_deref(),
                q.fermes,
                q.jour,
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

async fn detail(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<JourQuery>,
) -> Res<Json<GroupeDetail>> {
    Ok(Json(
        s.ent
            .structure_groupe_detail(&acteur(&session), id, q.jour)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<GroupeSaisie>,
) -> Res<(StatusCode, Json<GroupeVue>)> {
    let g = s
        .ent
        .structure_groupe_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(g)))
}

async fn activite(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<GroupeSaisie>,
) -> Res<(StatusCode, Json<GroupeVue>)> {
    let g = s
        .ent
        .structure_activite_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(g)))
}

async fn generer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<GenerationSaisie>,
) -> Res<Json<GenerationResultat>> {
    Ok(Json(
        s.ent
            .structure_groupes_generer(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn demi_groupes(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DemiGroupesSaisie>,
) -> Res<(StatusCode, Json<DemiGroupesResultat>)> {
    let r = s
        .ent
        .structure_demi_groupes_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<GroupeModif>,
) -> Res<Json<GroupeVue>> {
    Ok(Json(
        s.ent
            .structure_groupe_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FermerBody {
    /// Dernier jour du groupe (inclus) ; défaut : aujourd'hui.
    a_la_date: Option<NaiveDate>,
    #[serde(default)]
    apercu: bool,
}

async fn fermer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FermerBody>,
) -> Res<Json<GroupeFerme>> {
    Ok(Json(
        s.ent
            .structure_groupe_fermer(&acteur(&session), id, b.a_la_date, b.apercu)
            .await
            .map_err(map_db)?,
    ))
}

async fn composition(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CompositionSaisie>,
) -> Res<Json<CompositionResultat>> {
    Ok(Json(
        s.ent
            .structure_composition_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn propositions(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<JourQuery>,
) -> Res<Json<PropositionsGroupe>> {
    Ok(Json(
        s.ent
            .structure_groupe_propositions(&acteur(&session), id, q.jour)
            .await
            .map_err(map_db)?,
    ))
}

async fn regle(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ApplicationRegle>,
) -> Res<Json<CompositionResultat>> {
    Ok(Json(
        s.ent
            .structure_groupe_regle_appliquer(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn dedoubler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DedoublementSaisie>,
) -> Res<Json<DedoublementResultat>> {
    Ok(Json(
        s.ent
            .structure_groupe_dedoubler(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn changer_classe(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ChangementClasseSaisie>,
) -> Res<Json<ApercuChangementClasse>> {
    Ok(Json(
        s.ent
            .structure_eleve_classe_changer(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn lot(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<LotSaisie>,
) -> Res<Json<LotResultat>> {
    Ok(Json(
        s.ent
            .structure_affectations_lot(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn correction(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CorrectionSaisie>,
) -> Res<Json<CorrectionResultat>> {
    Ok(Json(
        s.ent
            .structure_affectation_corriger(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct DemandesQuery {
    eleve_id: Option<Uuid>,
}

#[derive(Debug, Deserialize)]
struct ContexteQuery {
    eleve_id: Uuid,
}

async fn demandes(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<DemandesQuery>,
) -> Res<Json<Vec<DemandeStructureDto>>> {
    Ok(Json(
        s.ent
            .demandes_structure(&acteur(&session), q.eleve_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn demande_contexte(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ContexteQuery>,
) -> Res<Json<DemandeStructureContexteDto>> {
    Ok(Json(
        s.ent
            .demande_structure_contexte(&acteur(&session), q.eleve_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn demande_deposer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<DemandeStructureSaisie>,
) -> Res<StatusCode> {
    s.ent
        .demande_structure_deposer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn demande_avis(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemandeStructureAvisSaisie>,
) -> Res<StatusCode> {
    s.ent
        .demande_structure_avis(&acteur(&session), id, b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn demande_decision(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DemandeStructureDecisionSaisie>,
) -> Res<Json<DemandeStructureDecisionDto>> {
    Ok(Json(
        s.ent
            .demande_structure_decider(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn demande_retrait(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .demande_structure_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct AAffecterQuery {
    annee_id: Option<Uuid>,
    jour: Option<NaiveDate>,
}

async fn a_affecter(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AAffecterQuery>,
) -> Res<Json<AAffecter>> {
    Ok(Json(
        s.ent
            .structure_a_affecter(&acteur(&session), q.annee_id, q.jour)
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests_alignement_web {
    //! Garde : le JSON du serveur se lit avec les types partagés du frontend, et le corps du frontend avec le serveur.
    use super::*;
    use ent_types::structure_groupes as dto;

    fn groupe() -> GroupeVue {
        GroupeVue {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            code: "LV2-ESP".into(),
            libelle: "Espagnol LV2".into(),
            nature: "enseignement".into(),
            nature_a_verifier: false,
            offre_id: None,
            capacite: Some(24),
            capacite_bloquante: true,
            ouvre_droits: true,
            ouvert_le: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            ferme_le: None,
            classes: vec![Uuid::nil()],
            effectif: 18,
        }
    }

    #[test]
    fn groupe_detail_et_fermeture_lisibles_par_le_frontend() {
        let d = GroupeDetail {
            groupe: groupe(),
            membres: vec![],
            cours_ouverts: vec![Uuid::nil()],
        };
        let lu: dto::GroupeDetailDto =
            serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
        assert_eq!((lu.groupe.effectif, lu.cours_ouverts.len()), (18, 1));
        let f = GroupeFerme {
            groupe: groupe(),
            membres_clos: 3,
            affectations_futures_annulees: 1,
            responsables_clos: 0,
            cours_fermes: vec![],
            creneaux_touches: 2,
        };
        let lu: dto::GroupeFermeDto =
            serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert_eq!((lu.membres_clos, lu.creneaux_touches), (3, 2));
    }

    #[test]
    fn corps_de_fermeture_lisible_par_le_serveur() {
        let c = dto::FermerGroupeDto {
            a_la_date: None,
            apercu: true,
        };
        let lu: FermerBody = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert!(lu.apercu && lu.a_la_date.is_none());
    }
}
