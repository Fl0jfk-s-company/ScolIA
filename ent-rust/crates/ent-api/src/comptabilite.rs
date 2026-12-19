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
        .route("/comptabilite/etats/grand-livre", get(grand_livre))
        .route("/comptabilite/etats/journaux", get(journaux))
        .route("/comptabilite/etats/balance", get(balance_detaillee))
        .route("/comptabilite/etats/balance-agee", get(balance_agee))
        .route("/comptabilite/budgets", get(budgets).post(creer_budget))
        .route("/comptabilite/budgets/suivi", get(suivi_budget))
        .route("/comptabilite/budgets/{id}", get(budget).delete(supprimer_budget))
        .route("/comptabilite/budgets/{id}/lignes", put(ligne_budget))
        .route("/comptabilite/budgets/{id}/proposer", post(proposer_budget))
        .route("/comptabilite/budgets/{id}/renvoyer", post(renvoyer_budget))
        .route("/comptabilite/budgets/{id}/voter", post(voter_budget))
        // CG9b : lettrage, balance du cabinet, dossier de révision.
        .route("/comptabilite/lettrage", get(lettrages).post(lettrer))
        .route("/comptabilite/lettrage/lignes", get(lignes_lettrables))
        .route("/comptabilite/lettrage/automatique", post(lettrage_auto))
        .route("/comptabilite/lettrage/{id}/delettrer", post(delettrer))
        .route(
            "/comptabilite/rapprochement-cabinet",
            get(balances_cabinet).post(importer_balance_cabinet),
        )
        .route("/comptabilite/rapprochement-cabinet/{id}", get(rapprochement_cabinet))
        .route("/comptabilite/rapprochement-cabinet/{id}/justifier", post(justifier_ecart))
        .route("/comptabilite/rapprochement-cabinet/{id}/annuler", post(annuler_balance_cabinet))
        .route("/comptabilite/revision", get(dossier_revision))
        .route("/comptabilite/revision/preparer", post(preparer_revision))
        .route("/comptabilite/revision/viser", post(viser_revision))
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

// ───────────────────────── CG9b : lettrage, balance du cabinet, dossier de révision ─────────────────────────

#[derive(Deserialize)]
struct FiltreLignes {
    compte: String,
    tiers: Option<String>,
    etat: Option<String>,
}

#[derive(Deserialize)]
struct FiltreLettrages {
    compte: Option<String>,
    #[serde(default)]
    delettres: bool,
}

/// Lignes validées d'un compte, lettrées ou non (`comptabilite.lire`).
async fn lignes_lettrables(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreLignes>,
) -> Res<Json<Vec<LigneLettrableDto>>> {
    Ok(Json(
        st.ent
            .cg_lignes_lettrables_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                &f.compte,
                f.tiers.as_deref(),
                f.etat.as_deref().unwrap_or("non_lettrees"),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn lettrages(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreLettrages>,
) -> Res<Json<Vec<LettrageDto>>> {
    Ok(Json(
        st.ent
            .cg_lettrages_a(s.etablissement_id, s.user_id, &s.role, f.compte.as_deref(), f.delettres)
            .await
            .map_err(map_db)?,
    ))
}

async fn lettrer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<LettrerBody>,
) -> Res<(StatusCode, Json<LettrageDto>)> {
    let l = st
        .ent
        .cg_lettrer_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(l)))
}

async fn lettrage_auto(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<LettrageAutoBody>,
) -> Res<Json<RapportLettrageAutoDto>> {
    Ok(Json(
        st.ent
            .cg_lettrage_auto_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn delettrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DelettrerBody>,
) -> Res<Json<LettrageDto>> {
    Ok(Json(
        st.ent
            .cg_delettrer_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn balances_cabinet(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExercice>,
) -> Res<Json<Vec<BalanceCabinetDto>>> {
    Ok(Json(
        st.ent
            .cg_balances_cabinet_a(s.etablissement_id, s.user_id, &s.role, f.exercice)
            .await
            .map_err(map_db)?,
    ))
}

async fn importer_balance_cabinet(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ImporterBalanceCabinetBody>,
) -> Res<(StatusCode, Json<BalanceCabinetDto>)> {
    let r = st
        .ent
        .cg_importer_balance_cabinet_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn rapprochement_cabinet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RapprochementCabinetDto>> {
    Ok(Json(
        st.ent
            .cg_rapprochement_cabinet_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn justifier_ecart(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<JustifierEcartBody>,
) -> Res<Json<RapprochementCabinetDto>> {
    Ok(Json(
        st.ent
            .cg_justifier_ecart_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_balance_cabinet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerBalanceCabinetBody>,
) -> Res<Json<BalanceCabinetDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_balance_cabinet_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn dossier_revision(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExercice>,
) -> Res<Json<DossierRevisionDto>> {
    Ok(Json(
        st.ent
            .cg_dossier_revision_a(s.etablissement_id, s.user_id, &s.role, f.exercice)
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer_revision(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PreparerRevisionBody>,
) -> Res<Json<DossierRevisionDto>> {
    Ok(Json(
        st.ent
            .cg_preparer_revision_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn viser_revision(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<VisaRevisionBody>,
) -> Res<Json<DossierRevisionDto>> {
    Ok(Json(
        st.ent
            .cg_viser_revision_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

// ── États de contrôle (lot CG9) ─────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct FiltreGrandLivre {
    exercice: Uuid,
    compte: String,
    du: Option<chrono::NaiveDate>,
    au: Option<chrono::NaiveDate>,
}

#[derive(Deserialize)]
struct FiltrePeriode {
    exercice: Uuid,
    du: Option<chrono::NaiveDate>,
    au: Option<chrono::NaiveDate>,
}

#[derive(Deserialize)]
struct FiltreAu {
    exercice: Uuid,
    au: chrono::NaiveDate,
}

/// Grand livre d'un compte sur une période (écritures validées).
async fn grand_livre(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreGrandLivre>,
) -> Res<Json<GrandLivreDto>> {
    Ok(Json(
        st.ent
            .cg_grand_livre_a(s.etablissement_id, s.user_id, &s.role, f.exercice, &f.compte, (f.du, f.au))
            .await
            .map_err(map_db)?,
    ))
}

/// Récapitulatif des journaux sur une période.
async fn journaux(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltrePeriode>,
) -> Res<Json<Vec<JournalRecapDto>>> {
    Ok(Json(
        st.ent
            .cg_journaux_recap_a(s.etablissement_id, s.user_id, &s.role, f.exercice, f.du, f.au)
            .await
            .map_err(map_db)?,
    ))
}

/// Balance à une date, avec soldes par compte.
async fn balance_detaillee(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltrePeriode>,
) -> Res<Json<BalanceDetailleeDto>> {
    Ok(Json(
        st.ent
            .cg_balance_detaillee_a(s.etablissement_id, s.user_id, &s.role, f.exercice, f.au)
            .await
            .map_err(map_db)?,
    ))
}

/// Balance âgée des tiers à une date, par numéro de tiers.
async fn balance_agee(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAu>,
) -> Res<Json<BalanceAgeeDto>> {
    Ok(Json(
        st.ent
            .cg_balance_agee_a(s.etablissement_id, s.user_id, &s.role, f.exercice, f.au)
            .await
            .map_err(map_db)?,
    ))
}
