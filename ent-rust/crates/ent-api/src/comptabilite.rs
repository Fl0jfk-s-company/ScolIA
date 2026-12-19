//! Routes `/comptabilite/*` du socle 48, lot CG1b : entité, exercices, plan, tiers, écritures, validation, balance.
//!
//! Aucune règle ici : droits (`comptabilite.*`, D-017), équilibre, période ouverte, immuabilité et cloisonnement par
//! établissement sont dans `ent-db` (`comptabilite.rs`). Types JSON : `ent_types::comptabilite`. Montants en centimes,
//! aucun nom de famille ni d'élève (R-CG21).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::comptabilite::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/comptabilite/entite", get(entite).post(creer_entite))
        .route(
            "/comptabilite/exercices",
            get(exercices).post(ouvrir_exercice),
        )
        .route("/comptabilite/exercices/{id}/integrite", post(integrite))
        .route("/comptabilite/exercices/{id}/fec", get(fec))
        .route(
            "/comptabilite/periodes/{id}/cloturer",
            post(cloturer_periode),
        )
        .route("/comptabilite/plan", get(plan))
        .route("/comptabilite/plan/comptes", post(ajouter_compte))
        .route(
            "/comptabilite/plan/comptes/{numero}/actif",
            post(activer_compte),
        )
        .route("/comptabilite/tiers", post(creer_tiers))
        .route("/comptabilite/operations-diverses", post(saisir_od))
        .route("/comptabilite/ecritures", get(ecritures))
        .route("/comptabilite/ecritures/valider", post(valider))
        .route("/comptabilite/ecritures/{id}", get(ecriture))
        .route(
            "/comptabilite/ecritures/{id}/contrepasser",
            post(contrepasser),
        )
        .route("/comptabilite/faits/finances", post(faits_finances))
        .route("/comptabilite/analytique/axes", get(axes))
        .route(
            "/comptabilite/analytique/initialiser",
            post(initialiser_analytique),
        )
        .route("/comptabilite/analytique/sections", post(creer_section))
        .route(
            "/comptabilite/analytique/sections/{id}/actif",
            post(activer_section),
        )
        .route("/comptabilite/analytique/lignes/{id}", put(repartir_ligne))
        .route("/comptabilite/analytique/realise", get(realise))
        .route("/comptabilite/balance", get(balance))
        .route(
            "/comptabilite/immobilisations",
            get(immobilisations).post(creer_immobilisation),
        )
        .route(
            "/comptabilite/immobilisations/dotations",
            post(proposer_dotations),
        )
        .route(
            "/comptabilite/immobilisations/{id}/plan",
            get(plan_amortissement),
        )
        .route(
            "/comptabilite/immobilisations/{id}/sortir",
            post(sortir_immobilisation),
        )
        .route(
            "/comptabilite/subventions",
            get(subventions).post(creer_subvention),
        )
        .route(
            "/comptabilite/subventions/{id}/recevoir",
            post(recevoir_subvention),
        )
        .route(
            "/comptabilite/fonds-dedies",
            get(fonds_dedies).put(poser_fonds_dedie),
        )
        .route("/comptabilite/budgets", get(budgets).post(creer_budget))
        .route("/comptabilite/budgets/suivi", get(suivi_budget))
        .route("/comptabilite/budgets/{id}", get(budget).delete(supprimer_budget))
        .route("/comptabilite/budgets/{id}/lignes", put(ligne_budget))
        .route("/comptabilite/budgets/{id}/proposer", post(proposer_budget))
        .route("/comptabilite/budgets/{id}/renvoyer", post(renvoyer_budget))
        .route("/comptabilite/budgets/{id}/voter", post(voter_budget))
}

#[derive(Deserialize)]
struct FiltreExercice {
    exercice: Uuid,
}

#[derive(Deserialize)]
struct FiltreEcritures {
    exercice: Uuid,
    etat: Option<String>,
    journal: Option<String>,
}

#[derive(Deserialize)]
struct FiltreRealise {
    exercice: Uuid,
    axe: String,
}

/// Corps de `POST /comptabilite/plan/comptes/{numero}/actif`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ActifBody {
    actif: bool,
}

async fn entite(State(st): State<AppState>, s: EntSession) -> Res<Json<EntiteDto>> {
    Ok(Json(
        st.ent
            .cg_entite_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_entite(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerEntiteBody>,
) -> Res<(StatusCode, Json<EntiteDto>)> {
    let e = st
        .ent
        .cg_creer_entite_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn exercices(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ExerciceDto>>> {
    Ok(Json(
        st.ent
            .cg_exercices_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn ouvrir_exercice(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<OuvrirExerciceBody>,
) -> Res<(StatusCode, Json<ExerciceDto>)> {
    let e = st
        .ent
        .cg_ouvrir_exercice_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn plan(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CompteDto>>> {
    Ok(Json(
        st.ent
            .cg_plan_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn ajouter_compte(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AjouterCompteBody>,
) -> Res<(StatusCode, Json<CompteDto>)> {
    let c = st
        .ent
        .cg_ajouter_compte_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn activer_compte(
    State(st): State<AppState>,
    s: EntSession,
    Path(numero): Path<String>,
    Json(b): Json<ActifBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_activer_compte_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            &numero,
            b.actif,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn creer_tiers(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerTiersBody>,
) -> Res<(StatusCode, Json<TiersDto>)> {
    let t = st
        .ent
        .cg_creer_tiers_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(t)))
}

async fn saisir_od(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SaisirOdBody>,
) -> Res<(StatusCode, Json<EcritureDto>)> {
    let e = st
        .ent
        .cg_saisir_od_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn ecritures(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEcritures>,
) -> Res<Json<Vec<EcritureDto>>> {
    Ok(Json(
        st.ent
            .cg_ecritures_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.exercice,
                f.etat.as_deref(),
                f.journal.as_deref(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn ecriture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EcritureDto>> {
    Ok(Json(
        st.ent
            .cg_ecriture_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn valider(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ValiderBody>,
) -> Res<Json<Vec<EcritureDto>>> {
    Ok(Json(
        st.ent
            .cg_valider_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn contrepasser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContrepasserBody>,
) -> Res<(StatusCode, Json<EcritureDto>)> {
    let e = st
        .ent
        .cg_contrepasser_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn cloturer_periode(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PeriodeDto>> {
    Ok(Json(
        st.ent
            .cg_cloturer_periode_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn balance(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExercice>,
) -> Res<Json<Vec<BalanceLigneDto>>> {
    Ok(Json(
        st.ent
            .cg_balance_a(s.etablissement_id, s.user_id, &s.role, f.exercice)
            .await
            .map_err(map_db)?,
    ))
}

/// Contrôle d'intégrité (CGA-226) : `POST` car le résultat est journalisé ; ne modifie aucune écriture.
async fn integrite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<IntegriteDto>> {
    Ok(Json(
        st.ent
            .cg_verifier_integrite_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Comptabilise en brouillard les faits des socles 24 et 25 de la période (CG1c) ; rejouable sans effet, les faits refusés sont listés.
async fn faits_finances(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ComptabiliserFinancesBody>,
) -> Res<Json<RapportFaitsDto>> {
    Ok(Json(
        st.ent
            .cg_comptabiliser_finances_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Fichier des écritures comptables (FEC) d'un exercice (CG8) : `comptabilite.exporter`, accès tracé, contrôles du validateur joints.
async fn fec(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<FecDto>> {
    let f = st
        .ent
        .cg_fec_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    tracer_acces(
        &st,
        &s,
        "export",
        "comptabilite",
        "Fichier des écritures comptables (FEC)",
    )
    .await?;
    Ok(Json(f))
}

/// Axes fixes et sections de l'analytique (CG11).
async fn axes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AxeDto>>> {
    Ok(Json(
        st.ent
            .cg_axes_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

/// Pose les axes d'une entité créée avant l'analytique ; sans effet s'ils existent.
async fn initialiser_analytique(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AxeDto>>> {
    Ok(Json(
        st.ent
            .cg_analytique_initialiser_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_section(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerSectionBody>,
) -> Res<(StatusCode, Json<SectionDto>)> {
    let sec = st
        .ent
        .cg_creer_section_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(sec)))
}

async fn activer_section(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ActifBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_activer_section_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.actif,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Remplace la répartition d'une ligne en brouillard sur un axe (CGA-240).
async fn repartir_ligne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RepartirLigneBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_repartir_ligne_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Réalisé d'un exercice par section d'un axe.
async fn realise(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreRealise>,
) -> Res<Json<RealiseDto>> {
    Ok(Json(
        st.ent
            .cg_realise_a(s.etablissement_id, s.user_id, &s.role, f.exercice, &f.axe)
            .await
            .map_err(map_db)?,
    ))
}

// ── Budget (lot CG2) ────────────────────────────────────────────────────────────────────────────────────────────

/// Les versions du budget d'un exercice (`budget.lire`).
async fn budgets(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExercice>,
) -> Res<Json<Vec<BudgetDto>>> {
    Ok(Json(
        st.ent
            .cg_budgets_a(s.etablissement_id, s.user_id, &s.role, f.exercice)
            .await
            .map_err(map_db)?,
    ))
}

/// Crée la première version, ou une décision modificative copiée de la dernière version votée (`budget.preparer`).
async fn creer_budget(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerBudgetBody>,
) -> Res<(StatusCode, Json<BudgetDto>)> {
    let dto = st
        .ent
        .cg_creer_budget_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Suivi voté / réalisé / disponible d'un exercice sur son budget courant.
async fn suivi_budget(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExercice>,
) -> Res<Json<SuiviBudgetDto>> {
    Ok(Json(
        st.ent
            .cg_budget_suivi_a(s.etablissement_id, s.user_id, &s.role, f.exercice)
            .await
            .map_err(map_db)?,
    ))
}

async fn budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BudgetDetailDto>> {
    Ok(Json(
        st.ent
            .cg_budget_detail_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

/// Supprime un brouillon.
async fn supprimer_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cg_budget_supprimer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Fixe le montant d'un compte dans un brouillon (0 retire la ligne).
async fn ligne_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LigneBudgetBody>,
) -> Res<Json<BudgetDetailDto>> {
    Ok(Json(
        st.ent
            .cg_budget_ligne_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn proposer_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BudgetDto>> {
    Ok(Json(
        st.ent
            .cg_budget_proposer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn renvoyer_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BudgetDto>> {
    Ok(Json(
        st.ent
            .cg_budget_renvoyer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Enregistre le vote d'une version proposée (`budget.voter`) : elle est figée.
async fn voter_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VoterBudgetBody>,
) -> Res<Json<BudgetDto>> {
    Ok(Json(
        st.ent
            .cg_budget_voter_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

// ── Immobilisations, subventions, fonds dédiés (lot CG10) ───────────────────────────────────────────────────────

/// Les biens en valeur (`immobilisations.lire`).
async fn immobilisations(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ImmobilisationDto>>> {
    Ok(Json(
        st.ent
            .cg_immobilisations_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

/// Crée un bien en valeur (`immobilisations.gerer`).
async fn creer_immobilisation(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerImmobilisationBody>,
) -> Res<(StatusCode, Json<ImmobilisationDto>)> {
    let dto = st
        .ent
        .cg_creer_immobilisation_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Plan d'amortissement d'un bien, exercice par exercice.
async fn plan_amortissement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PlanAmortissementDto>> {
    Ok(Json(
        st.ent
            .cg_plan_amortissement_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

/// Enregistre la sortie d'un bien (cession, rebut, perte, don).
async fn sortir_immobilisation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SortirImmobilisationBody>,
) -> Res<Json<ImmobilisationDto>> {
    Ok(Json(
        st.ent
            .cg_sortir_immobilisation_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Propose en brouillard les dotations et quotes-parts d'un exercice ouvert.
async fn proposer_dotations(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ProposerDotationsBody>,
) -> Res<Json<RapportDotationsDto>> {
    Ok(Json(
        st.ent
            .cg_proposer_dotations_a(s.etablissement_id, s.user_id, &s.role, b.exercice_id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn subventions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SubventionDto>>> {
    Ok(Json(
        st.ent
            .cg_subventions_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_subvention(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerSubventionBody>,
) -> Res<(StatusCode, Json<SubventionDto>)> {
    let dto = st
        .ent
        .cg_creer_subvention_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

/// Enregistre une réception de subvention (écriture en brouillard pour l'investissement).
async fn recevoir_subvention(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RecevoirSubventionBody>,
) -> Res<Json<SubventionDto>> {
    Ok(Json(
        st.ent
            .cg_recevoir_subvention_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn fonds_dedies(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExercice>,
) -> Res<Json<Vec<FondsDedieDto>>> {
    Ok(Json(
        st.ent
            .cg_fonds_dedies_a(s.etablissement_id, s.user_id, &s.role, f.exercice)
            .await
            .map_err(map_db)?,
    ))
}

async fn poser_fonds_dedie(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<FondsDedieBody>,
) -> Res<Json<FondsDedieDto>> {
    Ok(Json(
        st.ent
            .cg_poser_fonds_dedie_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}
