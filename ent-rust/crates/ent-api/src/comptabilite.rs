//! Routes `/comptabilite/*` du socle 48, lot CG1b : entité, exercices, plan, tiers, écritures, validation, balance.
//!
//! Aucune règle ici : droits (`comptabilite.*`, D-017), équilibre, période ouverte, immuabilité et cloisonnement par
//! établissement sont dans `ent-db` (`comptabilite.rs`). Types JSON : `ent_types::comptabilite`. Montants en centimes,
//! aucun nom de famille ni d'élève (R-CG21).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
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
            "/comptabilite/exercices/{id}/preparation-cloture",
            get(preparer_cloture),
        )
        .route(
            "/comptabilite/exercices/{id}/inventaire",
            get(inventaire).post(passer_inventaire),
        )
        .route("/comptabilite/exercices/{id}/arrete", post(arreter_comptes))
        .route(
            "/comptabilite/exercices/{id}/arrete/lever",
            post(lever_arrete),
        )
        .route(
            "/comptabilite/exercices/{id}/livre-inventaire",
            get(livre_inventaire),
        )
        .route(
            "/comptabilite/reglages-cloture",
            axum::routing::put(regler_cloture),
        )
        .route(
            "/comptabilite/exercices/{id}/annexe",
            get(annexe).put(ecrire_annexe),
        )
        .route(
            "/comptabilite/exercices/{id}/affectation",
            post(affecter_resultat),
        )
        .route(
            "/comptabilite/exercices/{id}/publication",
            get(paquet_publication),
        )
        .route(
            "/comptabilite/contributions-volontaires",
            post(recenser_contribution),
        )
        .route(
            "/comptabilite/exercices/{id}/reprise-immobilisations",
            post(reprendre_immobilisations),
        )
        .route(
            "/comptabilite/exercices/{id}/balance-n1",
            post(saisir_balance_n1),
        )
        .route(
            "/comptabilite/ecritures/post-arrete",
            post(saisir_post_arrete),
        )
        .route(
            "/comptabilite/exercices/{id}/cloturer",
            post(cloturer_exercice),
        )
        .route("/comptabilite/exercices/{id}/sceller", post(sceller))
        .route(
            "/comptabilite/exercices/{id}/reprise",
            post(reprendre_balance),
        )
        .route("/comptabilite/exercices/{id}/sceaux", get(controler_sceaux))
        .route("/comptabilite/exercices/{id}/archive", get(archive))
        .route("/comptabilite/schemas", get(schemas))
        .route(
            "/comptabilite/exercices/{id}/comptes-annuels",
            get(comptes_annuels).post(generer_comptes_annuels),
        )
        .route(
            "/comptabilite/comptes-annuels/{id}/figer",
            post(figer_comptes_annuels),
        )
        .route(
            "/comptabilite/exercices/{id}/fec/enregistrer",
            post(fec_enregistrer),
        )
        .route("/comptabilite/exercices/{id}/fec/exports", get(fec_exports))
        .route("/comptabilite/fec/{id}", get(fec_telecharger))
        .route("/comptabilite/fec/{id}/annuler", post(fec_annuler))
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
        .route(
            "/comptabilite/immobilisations",
            get(immobilisations).post(creer_immobilisation),
        )
        .route(
            "/comptabilite/immobilisations/dotations",
            post(proposer_dotations),
        )
        .route(
            "/comptabilite/immobilisations/{id}",
            put(corriger_immobilisation),
        )
        .route(
            "/comptabilite/immobilisations/{id}/dotations/{exercice_id}/annuler",
            post(annuler_dotation),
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
        .route("/comptabilite/analytique/cles", get(cles).put(definir_cle))
        .route("/comptabilite/regimes", get(regimes).put(decider_regime))
        .route(
            "/comptabilite/analytique/lignes/{id}/cle",
            post(appliquer_cle),
        )
        .route("/comptabilite/analytique/synthese", get(synthese))
        .route("/comptabilite/exercices/{id}/unites", put(saisir_unite))
        .route("/comptabilite/balance", get(balance))
        .route("/comptabilite/etats/grand-livre", get(grand_livre))
        .route("/comptabilite/etats/journaux", get(journaux))
        .route("/comptabilite/etats/balance", get(balance_detaillee))
        .route("/comptabilite/etats/balance-agee", get(balance_agee))
        .route("/comptabilite/budgets", get(budgets).post(creer_budget))
        .route("/comptabilite/budgets/suivi", get(suivi_budget))
        .route(
            "/comptabilite/budgets/{id}",
            get(budget).delete(supprimer_budget),
        )
        .route("/comptabilite/budgets/{id}/lignes", put(ligne_budget))
        // CG9b : lettrage, balance du cabinet, dossier de révision.
        .route("/comptabilite/lettrage", get(lettrages).post(lettrer))
        .route("/comptabilite/lettrage/lignes", get(lignes_lettrables))
        .route("/comptabilite/lettrage/automatique", post(lettrage_auto))
        .route("/comptabilite/lettrage/{id}/delettrer", post(delettrer))
        .route(
            "/comptabilite/rapprochement-cabinet",
            get(balances_cabinet).post(importer_balance_cabinet),
        )
        .route(
            "/comptabilite/rapprochement-cabinet/{id}",
            get(rapprochement_cabinet),
        )
        .route(
            "/comptabilite/rapprochement-cabinet/{id}/justifier",
            post(justifier_ecart),
        )
        .route(
            "/comptabilite/rapprochement-cabinet/{id}/annuler",
            post(annuler_balance_cabinet),
        )
        .route("/comptabilite/revision", get(dossier_revision))
        .route("/comptabilite/revision/preparer", post(preparer_revision))
        .route("/comptabilite/revision/viser", post(viser_revision))
        .route("/comptabilite/budgets/{id}/variation", post(varier_budget))
        .route(
            "/comptabilite/budgets/{id}/presentation",
            get(presentation_budget),
        )
        .route(
            "/comptabilite/commande-publique",
            get(compteur_commande).put(regler_compteur),
        )
        .route(
            "/comptabilite/commande-publique/engagements",
            get(export_engagements),
        )
        .route(
            "/comptabilite/achats/commandes/{id}/service-fait",
            get(service_fait),
        )
        .route(
            "/comptabilite/enveloppes",
            get(enveloppes).post(creer_enveloppe),
        )
        .route("/comptabilite/enveloppes/virements", post(virer_enveloppe))
        .route(
            "/comptabilite/enveloppes/{id}/demandes",
            post(rattacher_demande),
        )
        .route(
            "/comptabilite/enveloppes/{id}/depassements",
            post(demander_depassement),
        )
        .route(
            "/comptabilite/enveloppes/depassements/{id}/decision",
            post(decider_depassement),
        )
        .route("/comptabilite/budgets/{id}/proposer", post(proposer_budget))
        .route("/comptabilite/budgets/{id}/renvoyer", post(renvoyer_budget))
        .route("/comptabilite/budgets/{id}/voter", post(voter_budget))
        .route(
            "/comptabilite/tresorerie/comptes",
            get(comptes_bancaires).post(creer_compte_bancaire),
        )
        .route(
            "/comptabilite/tresorerie/comptes/{id}/desactiver",
            post(desactiver_compte_bancaire),
        )
        .route(
            "/comptabilite/tresorerie/comptes/{id}/releves",
            post(importer_releve),
        )
        .route(
            "/comptabilite/tresorerie/comptes/{id}/mouvements",
            get(mouvements),
        )
        .route(
            "/comptabilite/tresorerie/comptes/{id}/lignes",
            get(lignes_a_pointer),
        )
        .route(
            "/comptabilite/tresorerie/comptes/{id}/rapprocher-auto",
            post(rapprocher_auto),
        )
        .route(
            "/comptabilite/tresorerie/comptes/{id}/etats",
            get(etats_rapprochement).post(preparer_etat),
        )
        .route(
            "/comptabilite/tresorerie/etats/{id}/signer",
            post(signer_etat),
        )
        .route(
            "/comptabilite/tresorerie/mouvements/{id}/candidats",
            get(candidats),
        )
        .route(
            "/comptabilite/tresorerie/mouvements/{id}/rapprocher",
            post(rapprocher),
        )
        .route(
            "/comptabilite/tresorerie/mouvements/{id}/defaire",
            post(defaire_rapprochement),
        )
        .route(
            "/comptabilite/tresorerie/mouvements/{id}/ignorer",
            post(ignorer_mouvement),
        )
        .route(
            "/comptabilite/tresorerie/mouvements/{id}/rouvrir",
            post(rouvrir_mouvement),
        )
        .route(
            "/comptabilite/tresorerie/caisses",
            get(caisses).post(creer_caisse),
        )
        .route(
            "/comptabilite/tresorerie/caisses/{id}/operations",
            get(operations_caisse).post(operation_caisse),
        )
        .route(
            "/comptabilite/tresorerie/caisses/{id}/comptages",
            get(comptages_caisse).post(comptage_caisse),
        )
        .route(
            "/comptabilite/tresorerie/caisses/{id}/cloturer",
            post(cloturer_caisse),
        )
        .route(
            "/comptabilite/tresorerie/operations/{id}/annuler",
            post(annuler_operation_caisse),
        )
        .route(
            "/comptabilite/tresorerie/comptages/{id}/verifier",
            post(verifier_comptage),
        )
        .route(
            "/comptabilite/tresorerie/previsions",
            get(previsions).post(saisir_prevision),
        )
        .route(
            "/comptabilite/tresorerie/previsions/{id}",
            delete(retirer_prevision),
        )
        .route("/comptabilite/tresorerie/previsionnel", get(previsionnel))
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

async fn schemas(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SchemaComptableDto>>> {
    Ok(Json(
        st.ent
            .cg_schemas_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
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

/// Produit et conserve le FEC d'un exercice (CG8b) : numéro continu, contenu figé, empreinte. `comptabilite.exporter`.
async fn fec_enregistrer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FecExportDto>> {
    let f = st
        .ent
        .cg_fec_enregistrer_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "export", "comptabilite", "FEC conservé").await?;
    Ok(Json(f))
}

/// Exports FEC conservés d'un exercice, le plus récent d'abord (CG8b).
async fn fec_exports(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<FecExportDto>>> {
    Ok(Json(
        st.ent
            .cg_fec_liste_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

/// Re-télécharge un export FEC conservé, identique à la production (CG8b).
async fn fec_telecharger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FecTelechargementDto>> {
    let f = st
        .ent
        .cg_fec_telecharger_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    tracer_acces(
        &st,
        &s,
        "export",
        "comptabilite",
        "FEC conservé (re-téléchargement)",
    )
    .await?;
    Ok(Json(f))
}

/// Annule un export FEC conservé, motif obligatoire (CG8b).
async fn fec_annuler(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerFecBody>,
) -> Res<Json<FecExportDto>> {
    Ok(Json(
        st.ent
            .cg_fec_annuler_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b.motif,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

/// Pré-clôture d'un exercice (CG13a) : contrôles et résultat provisoire, sans rien écrire.
async fn inventaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<InventaireDto>> {
    Ok(Json(
        st.ent
            .cg_inventaire_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn passer_inventaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PasserInventaireBody>,
) -> Res<Json<InventaireDto>> {
    Ok(Json(
        st.ent
            .cg_passer_inventaire_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn arreter_comptes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArreterComptesBody>,
) -> Res<Json<InventaireDto>> {
    Ok(Json(
        st.ent
            .cg_arreter_comptes_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn lever_arrete(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeverArreteBody>,
) -> Res<Json<InventaireDto>> {
    Ok(Json(
        st.ent
            .cg_lever_arrete_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn livre_inventaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<LivreInventaireDto>> {
    Ok(Json(
        st.ent
            .cg_livre_inventaire_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_cloture(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglagesCloture>,
) -> Res<Json<ReglagesCloture>> {
    Ok(Json(
        st.ent
            .cg_regler_cloture_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn reprendre_immobilisations(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReprendreImmobilisationsBody>,
) -> Res<Json<RepriseImmobilisationsDto>> {
    Ok(Json(
        st.ent
            .cg_reprendre_immobilisations_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_balance_n1(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<BalanceN1Body>,
) -> Res<Json<i64>> {
    Ok(Json(
        st.ent
            .cg_saisir_balance_n1_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn annexe(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AnnexeDto>> {
    Ok(Json(
        st.ent
            .cg_annexe_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn ecrire_annexe(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TexteAnnexeBody>,
) -> Res<Json<AnnexeDto>> {
    Ok(Json(
        st.ent
            .cg_ecrire_annexe_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn affecter_resultat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AffecterResultatBody>,
) -> Res<Json<AnnexeDto>> {
    Ok(Json(
        st.ent
            .cg_affecter_resultat_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn paquet_publication(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PaquetPublicationDto>> {
    Ok(Json(
        st.ent
            .cg_paquet_publication_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn recenser_contribution(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ContributionVolontaireBody>,
) -> Res<Json<EcritureDto>> {
    Ok(Json(
        st.ent
            .cg_recenser_contribution_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_post_arrete(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PostArreteBody>,
) -> Res<Json<EcritureDto>> {
    Ok(Json(
        st.ent
            .cg_saisir_post_arrete_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer_cloture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PreclotureDto>> {
    Ok(Json(
        st.ent
            .cg_preparer_cloture_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

/// Clôture définitive d'un exercice et à-nouveaux de l'exercice suivant (CG13a), en une transaction.
async fn cloturer_exercice(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ClotureExerciceDto>> {
    Ok(Json(
        st.ent
            .cg_cloturer_exercice_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Comptes annuels d'un exercice (CG13b) : l'état figé, sinon la dernière version de travail (`null` s'il n'y en a pas).
async fn comptes_annuels(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<EtatAnnuelDto>>> {
    Ok(Json(
        st.ent
            .cg_etats_annuels_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

/// Calcule une nouvelle version de travail des comptes annuels (CG13b).
async fn generer_comptes_annuels(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatAnnuelDto>> {
    Ok(Json(
        st.ent
            .cg_generer_etats_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Fige les comptes annuels d'un exercice clos (CG13b).
async fn figer_comptes_annuels(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatAnnuelDto>> {
    Ok(Json(
        st.ent
            .cg_figer_etats_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Clés de répartition de l'entité (CG11).
async fn cles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CleRepartitionDto>>> {
    Ok(Json(
        st.ent
            .cg_cles_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

/// Définit ou remplace une clé de répartition (CG11).
async fn regimes(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RegimeFonctionDto>>> {
    Ok(Json(
        st.ent
            .cg_regimes_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn decider_regime(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DecideRegimeBody>,
) -> Res<Json<Vec<RegimeFonctionDto>>> {
    Ok(Json(
        st.ent
            .cg_decider_regime_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn definir_cle(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DefinirCleBody>,
) -> Res<Json<CleRepartitionDto>> {
    Ok(Json(
        st.ent
            .cg_definir_cle_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Applique une clé à une ligne en brouillard (CG11).
async fn appliquer_cle(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AppliquerCleBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_appliquer_cle_a(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            &b.cle_code,
            Utc::now(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Quantité d'une unité d'œuvre d'une section (CG11).
async fn saisir_unite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SaisirUniteBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_saisir_unite_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct FiltreSynthese {
    exercice: Uuid,
    axe: String,
}

/// Synthèse d'un axe : réalisé, unités et coûts de revient (CG11).
async fn synthese(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreSynthese>,
) -> Res<Json<SyntheseDto>> {
    Ok(Json(
        st.ent
            .cg_synthese_a(s.etablissement_id, s.user_id, &s.role, f.exercice, &f.axe)
            .await
            .map_err(map_db)?,
    ))
}

/// Pose un sceau d'inaltérabilité sur un exercice (CG16a).
async fn sceller(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SceauDto>> {
    Ok(Json(
        st.ent
            .cg_sceller_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Contrôle les sceaux d'un exercice : têtes, signature, exhaustivité (CG16a).
async fn controler_sceaux(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SceauControleDto>>> {
    Ok(Json(
        st.ent
            .cg_controler_sceaux_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Reprend la balance d'ouverture à la bascule (CG18).
async fn reprendre_balance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReprendreBalanceBody>,
) -> Res<Json<RepriseDto>> {
    Ok(Json(
        st.ent
            .cg_reprendre_balance_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Archive d'un exercice, vérifiable hors ligne avec `ent-verif` (CG16b).
async fn archive(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ArchiveExerciceDto>> {
    let a = st
        .ent
        .cg_archive_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "export", "comptabilite", "Archive d'exercice").await?;
    Ok(Json(a))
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

async fn varier_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VariationBudgetBody>,
) -> Res<Json<BudgetDetailDto>> {
    Ok(Json(
        st.ent
            .cg_budget_variation_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn presentation_budget(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichierBudgetDto>> {
    Ok(Json(
        st.ent
            .cg_budget_presentation_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn compteur_commande(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<CompteurCommandeDto>> {
    Ok(Json(
        st.ent
            .cg_compteur_commande_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn regler_compteur(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglerCompteurBody>,
) -> Res<Json<()>> {
    st.ent
        .cg_regler_compteur_commande_a(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(Json(()))
}

async fn export_engagements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ExportEngagementsDto>> {
    Ok(Json(
        st.ent
            .cg_export_engagements_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn service_fait(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FichierBudgetDto>> {
    Ok(Json(
        st.ent
            .cg_attestation_service_fait_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

// ── Enveloppes (lot CG2) ────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct FiltreEnveloppes {
    exercice: Option<Uuid>,
}

async fn enveloppes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreEnveloppes>,
) -> Res<Json<EnveloppesDto>> {
    Ok(Json(
        st.ent
            .cg_enveloppes_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.exercice,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_enveloppe(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerEnveloppeBody>,
) -> Res<Json<EnveloppesDto>> {
    Ok(Json(
        st.ent
            .cg_creer_enveloppe_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn virer_enveloppe(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<VirementEnveloppeBody>,
) -> Res<Json<()>> {
    st.ent
        .cg_virer_enveloppe_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(()))
}

async fn rattacher_demande(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RattacherDemandeBody>,
) -> Res<Json<()>> {
    st.ent
        .cg_rattacher_demande_enveloppe_a(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(Json(()))
}

async fn demander_depassement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepassementEnveloppeBody>,
) -> Res<Json<()>> {
    st.ent
        .cg_demander_depassement_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(()))
}

async fn decider_depassement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DeciderDepassementBody>,
) -> Res<Json<()>> {
    st.ent
        .cg_decider_depassement_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(()))
}

// ── Trésorerie (lot CG7b) ───────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct FiltreMouvements {
    etat: Option<String>,
}

#[derive(Deserialize)]
struct FiltreSemaines {
    semaines: Option<u32>,
}

async fn comptes_bancaires(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CompteBancaireDto>>> {
    Ok(Json(
        st.ent
            .cg_comptes_bancaires_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_compte_bancaire(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerCompteBancaireBody>,
) -> Res<(StatusCode, Json<CompteBancaireDto>)> {
    let dto = st
        .ent
        .cg_creer_compte_bancaire_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn desactiver_compte_bancaire(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CompteBancaireDto>> {
    Ok(Json(
        st.ent
            .cg_desactiver_compte_bancaire_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Importe un relevé (contenu du fichier dans le corps JSON) ; idempotent.
async fn importer_releve(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ImporterReleveBody>,
) -> Res<(StatusCode, Json<ReleveDto>)> {
    let dto = st
        .ent
        .cg_importer_releve_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((
        if dto.deja_importe {
            StatusCode::OK
        } else {
            StatusCode::CREATED
        },
        Json(dto),
    ))
}

async fn mouvements(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(f): Query<FiltreMouvements>,
) -> Res<Json<Vec<MouvementBancaireDto>>> {
    Ok(Json(
        st.ent
            .cg_mouvements_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                f.etat.as_deref(),
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn lignes_a_pointer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneBanqueDto>>> {
    Ok(Json(
        st.ent
            .cg_lignes_a_pointer_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn rapprocher_auto(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RapprochementAutoDto>> {
    Ok(Json(
        st.ent
            .cg_rapprocher_auto_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn etats_rapprochement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<EtatRapprochementDto>>> {
    Ok(Json(
        st.ent
            .cg_etats_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer_etat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PreparerEtatBody>,
) -> Res<Json<EtatRapprochementDto>> {
    Ok(Json(
        st.ent
            .cg_preparer_etat_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

/// Signe l'état d'un mois (`tresorerie.signer`) : autre personne que le préparateur.
async fn signer_etat(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EtatRapprochementDto>> {
    Ok(Json(
        st.ent
            .cg_signer_etat_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn candidats(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<LigneBanqueDto>>> {
    Ok(Json(
        st.ent
            .cg_candidats_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn rapprocher(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RapprocherBody>,
) -> Res<Json<MouvementBancaireDto>> {
    Ok(Json(
        st.ent
            .cg_rapprocher_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn defaire_rapprochement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifTresorerieBody>,
) -> Res<Json<MouvementBancaireDto>> {
    Ok(Json(
        st.ent
            .cg_defaire_rapprochement_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn ignorer_mouvement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifTresorerieBody>,
) -> Res<Json<MouvementBancaireDto>> {
    Ok(Json(
        st.ent
            .cg_ignorer_mouvement_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn rouvrir_mouvement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MouvementBancaireDto>> {
    Ok(Json(
        st.ent
            .cg_rouvrir_mouvement_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn caisses(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<CaisseDto>>> {
    Ok(Json(
        st.ent
            .cg_caisses_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreerCaisseBody>,
) -> Res<(StatusCode, Json<CaisseDto>)> {
    let dto = st
        .ent
        .cg_creer_caisse_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn operations_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<OperationCaisseDto>>> {
    Ok(Json(
        st.ent
            .cg_operations_caisse_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn operation_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OperationCaisseBody>,
) -> Res<(StatusCode, Json<OperationCaisseDto>)> {
    let dto = st
        .ent
        .cg_operation_caisse_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn annuler_operation_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MotifTresorerieBody>,
) -> Res<StatusCode> {
    st.ent
        .cg_annuler_operation_caisse_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn comptages_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ComptageCaisseDto>>> {
    Ok(Json(
        st.ent
            .cg_comptages_caisse_a(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn comptage_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ComptageCaisseBody>,
) -> Res<(StatusCode, Json<ComptageCaisseDto>)> {
    let dto = st
        .ent
        .cg_comptage_caisse_a(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn cloturer_caisse(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    st.ent
        .cg_cloturer_caisse_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "cloturee": true })))
}

async fn verifier_comptage(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ComptageCaisseDto>> {
    Ok(Json(
        st.ent
            .cg_verifier_comptage_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
            .await
            .map_err(map_db)?,
    ))
}

async fn previsions(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<PrevisionDto>>> {
    Ok(Json(
        st.ent
            .cg_previsions_a(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn saisir_prevision(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PrevisionBody>,
) -> Res<(StatusCode, Json<PrevisionDto>)> {
    let dto = st
        .ent
        .cg_saisir_prevision_a(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(dto)))
}

async fn retirer_prevision(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .cg_retirer_prevision_a(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

/// Prévisionnel de trésorerie (13 semaines par défaut, 52 au plus).
async fn previsionnel(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreSemaines>,
) -> Res<Json<PrevisionnelDto>> {
    Ok(Json(
        st.ent
            .cg_previsionnel_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.semaines.unwrap_or(13),
                Utc::now(),
            )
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
            .cg_lettrages_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.compte.as_deref(),
                f.delettres,
            )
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
            .cg_annuler_balance_cabinet_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b,
                Utc::now(),
            )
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
            .cg_grand_livre_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.exercice,
                &f.compte,
                (f.du, f.au),
            )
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
            .cg_journaux_recap_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.exercice,
                f.du,
                f.au,
            )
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

// ── Immobilisations, subventions, fonds dédiés (lot CG10) ───────────────────────────────────────────────────────

/// Les biens en valeur (`immobilisations.lire`).
async fn immobilisations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ImmobilisationDto>>> {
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

/// Corrige un bien sans dotation en vigueur.
async fn corriger_immobilisation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CorrigerImmobilisationBody>,
) -> Res<Json<ImmobilisationDto>> {
    Ok(Json(
        st.ent
            .cg_corriger_immobilisation_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &b,
                Utc::now(),
            )
            .await
            .map_err(map_db)?,
    ))
}

/// Annule la dotation d'un bien pour un exercice (contrepassation si validée).
async fn annuler_dotation(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, exercice)): Path<(Uuid, Uuid)>,
    Json(b): Json<AnnulerDotationBody>,
) -> Res<Json<ImmobilisationDto>> {
    Ok(Json(
        st.ent
            .cg_annuler_dotation_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                exercice,
                &b,
                Utc::now(),
            )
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
            .cg_proposer_dotations_a(
                s.etablissement_id,
                s.user_id,
                &s.role,
                b.exercice_id,
                Utc::now(),
            )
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
