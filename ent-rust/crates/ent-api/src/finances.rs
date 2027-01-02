//! Routes des finances reliées (socle 2, lot S2-9 ; FIN-01 → FIN-17) et des
//! déclencheurs de scolarité (changement de régime, sortie).
//!
//! L'autorité est `ent-db` (`finances.rs`, `finances_sepa.rs`) : droits
//! `facturation.lire` / `facturation.gerer` / `bourses.gerer` / `eleves.gerer`
//! (moteur D-017), établissement de la session, pièces des seuls foyers payeurs
//! pour l'espace famille. Types JSON : `ent_types::finances`.
//!
//! Paiement en ligne (FIN-09) : interface seulement, **désactivée** (Q5 non
//! décidée) ; la route d'intention répond 409.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::finances::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::{attachment_response, map_db, tracer_acces};
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Paramétrage (FIN-01, FIN-05, FIN-07).
        .route(
            "/finances/parametres",
            get(parametres).put(modifier_parametres),
        )
        .route("/finances/articles", get(articles).post(creer_article))
        .route("/finances/articles/{id}", put(modifier_article))
        .route("/finances/tarifs", get(tarifs).post(creer_tarif))
        .route("/finances/tarifs/{id}", delete(supprimer_tarif))
        .route(
            "/finances/reductions",
            get(reductions).post(creer_reduction),
        )
        .route("/finances/reductions/{id}/eleves", post(accorder_reduction))
        .route("/finances/reductions/{id}/eleves/{eleve}", delete(retirer_reduction))
        .route("/finances/bourses/baremes", get(baremes).post(poser_bareme))
        .route(
            "/finances/echeancier-type",
            get(echeancier_type).put(poser_echeancier_type),
        )
        // Génération et facturation (FIN-02 → FIN-06).
        .route("/finances/generation", post(generer))
        .route("/finances/consommations", get(consommations_eleve).post(consommation))
        .route("/finances/periodes", get(periodes))
        .route("/finances/periodes/clore", post(clore_periode))
        .route("/finances/periodes/rouvrir", post(rouvrir_periode))
        .route("/finances/produits-d-avance", get(produits_d_avance))
        .route("/finances/factures", get(factures))
        .route("/finances/factures/emettre", post(emettre))
        .route("/finances/lignes-en-attente", get(lignes_en_attente))
        .route("/finances/avoirs-lot/apercu", post(apercu_avoirs_lot))
        .route("/finances/avoirs-lot", post(appliquer_avoirs_lot))
        .route("/finances/avoirs-brouillons", get(avoirs_brouillons))
        .route("/finances/avoirs-brouillons/supprimer", post(supprimer_avoirs_brouillons))
        .route("/finances/factures/echantillon", post(echantillon))
        .route("/finances/remises", get(remises).post(remise_periode))
        .route("/finances/remises/refus", post(refuser_remise))
        .route("/finances/aides/excedents", get(aides_excedents))
        .route("/finances/organismes/factures", get(factures_organismes))
        .route("/finances/balance-agee", get(balance_agee))
        .route("/finances/reversements-tiers", get(reversements_tiers).post(reverser_tiers))
        .route("/finances/dossier-pieces", get(dossier_pieces))
        .route("/finances/rapport-annuel", get(rapport_annuel))
        .route("/finances/creances-perte", get(creances_perte).post(passer_en_perte))
        .route("/finances/organismes/factures/{id}/depot", post(noter_depot))
        .route(
            "/finances/seuil-emission",
            get(seuil_emission).put(modifier_seuil_emission),
        )
        .route("/finances/engagements", get(engagements_a_verifier))
        .route(
            "/finances/eleves/{id}/engagement",
            get(engagement).put(enregistrer_engagement).layer({
                let up = ent_db::upload::PolitiqueFichiers::depuis_env();
                axum::extract::DefaultBodyLimit::max(
                    up.limite_corps_base64(ent_db::upload::UsageFichier::Document),
                )
            }),
        )
        .route("/finances/factures/{id}", get(facture))
        .route("/finances/factures/{id}/avoir", post(avoir))
        .route("/finances/factures/{id}/correction", post(corriger))
        // SEPA (FIN-11, FIN-12).
        .route("/finances/prelevements", get(prelevements))
        .route("/finances/prelevements/preparer", post(preparer))
        .route("/finances/prelevements/export", post(exporter_prelevements))
        .route("/finances/prelevements/controle", post(controler_lot))
        .route("/finances/prelevements/apercu", post(apercu_lot))
        .route("/finances/prelevements/reporter", post(reporter_du_lot))
        .route("/finances/prelevements/execution", post(execution))
        .route("/finances/prelevements/{id}/rejet", post(rejet))
        .route("/finances/rejets", get(rejets))
        // Règlements, comptes (FIN-08, FIN-17).
        .route("/finances/reglements", post(reglement))
        .route("/finances/foyers/{id}/compte", get(compte_foyer))
        .route("/finances/foyers/{id}/mode-paiement", put(mode_paiement))
        .route("/finances/famille", get(famille))
        .route("/finances/famille/factures/{id}", get(facture_famille))
        .route("/finances/famille/factures/{id}/contestation", post(contester))
        .route("/finances/famille/contestations", get(mes_contestations))
        .route("/finances/contestations", get(contestations))
        .route("/finances/contestations/{id}/reponse", post(repondre_contestation))
        // Cohabitation avec la comptabilité externe (F14).
        .route("/finances/cohabitation/exports", post(cohabitation_exporter))
        .route(
            "/finances/cohabitation/factures",
            post(cohabitation_deposer).layer({
                let up = ent_db::upload::PolitiqueFichiers::depuis_env();
                axum::extract::DefaultBodyLimit::max(
                    up.limite_corps_base64(ent_db::upload::UsageFichier::Document),
                )
            }),
        )
        .route("/finances/cohabitation/ecarts", get(cohabitation_ecarts))
        .route("/finances/cohabitation/ecarts/{id}/lever", post(cohabitation_lever))
        .route(
            "/finances/cohabitation/soldes",
            post(cohabitation_soldes).layer(axum::extract::DefaultBodyLimit::max(4 * 1024 * 1024)),
        )
        // Relances (FIN-13) et export comptable (FIN-16).
        .route("/finances/relances", get(relances))
        .route("/finances/relances/courriers.pdf", get(courriers_relance))
        .route("/finances/foyers/{id}/orientation-sociale", post(orientation_sociale))
        .route("/finances/relances/proposer", post(proposer_relances))
        .route("/finances/relances/{id}/confirmer", post(confirmer_relance))
        .route("/finances/relances/{id}/annuler", post(annuler_relance))
        .route(
            "/finances/exports-comptables",
            get(exports).post(exporter_comptabilite),
        )
        .route("/finances/exports-comptables/{id}/contenu", get(export_contenu))
        .route("/finances/exports-comptables/{id}/annuler", post(annuler_export))
        // Paiement en ligne (FIN-09) : désactivé.
        .route("/finances/paiement-en-ligne", get(etat_paiement))
        .route(
            "/finances/paiement-en-ligne/intention",
            post(intention_paiement),
        )
        // Scolarité (D3) : déclencheurs de facturation.
        .route("/scolarite/eleves/{id}/regime", post(regime))
        .route("/scolarite/eleves/{id}/sortie", post(sortie))
        .route("/scolarite/eleves/{id}/sortie/apercu", get(apercu_sortie))
        .route("/scolarite/eleves/{id}/sortie/arret-prelevements", post(arret_prelevements_sortie).delete(reprise_prelevements_sortie))
}

#[derive(Deserialize)]
struct FiltreAnnee {
    annee: Option<String>,
}

/// Liste des tarifs : `a_la_date` (jour, défaut : jour de l'établissement) montre les tarifs applicables ce
/// jour-là (D-069, M-A) : les grilles `en_vigueur` ou `close` de l'année, y compris d'une année future dont une grille a déjà
/// une date de vigueur ; une grille seulement votée n'a pas de tarif applicable.
#[derive(Deserialize)]
struct FiltreTarifs {
    annee: Option<String>,
    a_la_date: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct FiltreFactures {
    statut: Option<String>,
    annee: Option<String>,
    foyer: Option<Uuid>,
}

#[derive(Deserialize)]
struct FiltrePrelevements {
    statut: Option<String>,
    date: Option<NaiveDate>,
}

#[derive(Deserialize)]
struct FiltreStatut {
    statut: Option<String>,
}

// -- Paramétrage -------------------------------------------------------------

async fn parametres(State(st): State<AppState>, s: EntSession) -> Res<Json<ParametresFinancesDto>> {
    Ok(Json(
        st.ent
            .parametres_finances_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_parametres(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ParametresFinancesBody>,
) -> Res<Json<ParametresFinancesDto>> {
    Ok(Json(
        st.ent
            .modifier_parametres_finances_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn articles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ArticleDto>>> {
    Ok(Json(
        st.ent
            .articles_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_article(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ArticleBody>,
) -> Res<(StatusCode, Json<ArticleDto>)> {
    let a = st
        .ent
        .enregistrer_article_for_actor(s.etablissement_id, s.user_id, &s.role, None, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(a)))
}

async fn modifier_article(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ArticleBody>,
) -> Res<Json<ArticleDto>> {
    Ok(Json(
        st.ent
            .enregistrer_article_for_actor(s.etablissement_id, s.user_id, &s.role, Some(id), &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn tarifs(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreTarifs>,
) -> Res<Json<Vec<TarifDto>>> {
    Ok(Json(
        st.ent
            .tarifs_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee, f.a_la_date)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_tarif(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<TarifBody>,
) -> Res<(StatusCode, Json<TarifDto>)> {
    let t = st
        .ent
        .creer_tarif_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(t)))
}

async fn supprimer_tarif(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .supprimer_tarif_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn reductions(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<Vec<ReductionDto>>> {
    Ok(Json(
        st.ent
            .reductions_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_reduction(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReductionBody>,
) -> Res<(StatusCode, Json<ReductionDto>)> {
    let r = st
        .ent
        .creer_reduction_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn accorder_reduction(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EleveReductionBody>,
) -> Res<StatusCode> {
    st.ent
        .accorder_reduction_for_actor(
            s.etablissement_id,
            s.user_id,
            &s.role,
            id,
            b.eleve_id,
            b.du,
            b.au,
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct FiltreRetrait {
    au: Option<chrono::NaiveDate>,
}

async fn retirer_reduction(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
    Query(f): Query<FiltreRetrait>,
) -> Res<StatusCode> {
    st.ent
        .retirer_reduction_for_actor(s.etablissement_id, s.user_id, &s.role, id, eleve, f.au)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn baremes(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<Vec<BaremeBourseDto>>> {
    Ok(Json(
        st.ent
            .baremes_bourses_for_actor(s.etablissement_id, s.user_id, &s.role, f.annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn poser_bareme(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<BaremeBourseBody>,
) -> Res<Json<BaremeBourseDto>> {
    Ok(Json(
        st.ent
            .poser_bareme_bourse_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn echeancier_type(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Json<EcheancierTypeDto>> {
    let annee = f
        .annee
        .ok_or((StatusCode::BAD_REQUEST, "paramètre annee requis".into()))?;
    Ok(Json(
        st.ent
            .echeancier_type_for_actor(s.etablissement_id, s.user_id, &s.role, &annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn poser_echeancier_type(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EcheancierTypeDto>,
) -> Res<Json<EcheancierTypeDto>> {
    Ok(Json(
        st.ent
            .poser_echeancier_type_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

// -- Génération, factures, avoirs ---------------------------------------------

async fn generer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<GenerationBody>,
) -> Res<Json<RapportGenerationDto>> {
    Ok(Json(
        st.ent
            .generer_annee_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Deserialize)]
struct FiltreConsommation {
    eleve: Option<Uuid>,
    #[serde(default)]
    confirmer: bool,
}

async fn consommation(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreConsommation>,
    Json(b): Json<ConsommationBody>,
) -> Res<Json<ResultatSourceDto>> {
    Ok(Json(
        st.ent
            .facturer_consommation_controlee_for_actor(s.etablissement_id, s.user_id, &s.role, &b, f.confirmer)
            .await
            .map_err(map_db)?,
    ))
}

async fn consommations_eleve(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreConsommation>,
) -> Res<Json<Vec<ConsommationDejaDto>>> {
    let eleve = f.eleve.ok_or_else(|| (StatusCode::BAD_REQUEST, "eleve obligatoire".to_string()))?;
    Ok(Json(
        st.ent
            .consommations_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, eleve)
            .await
            .map_err(map_db)?,
    ))
}

async fn factures(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreFactures>,
) -> Res<Json<Vec<FactureResumeDto>>> {
    Ok(Json(
        st.ent
            .factures_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                f.statut,
                f.annee,
                f.foyer,
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn facture(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .facture_detail_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn emettre(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EmissionBody>,
) -> Res<Json<RapportEmissionDto>> {
    Ok(Json(
        st.ent
            .emettre_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn lignes_en_attente(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<LigneEnAttenteDto>>> {
    Ok(Json(
        st.ent
            .lignes_en_attente_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn avoirs_brouillons(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<AvoirBrouillonDto>>> {
    Ok(Json(
        st.ent
            .avoirs_brouillons_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn supprimer_avoirs_brouillons(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SupprimerAvoirsBrouillonsBody>,
) -> Res<Json<ResultatAvoirsLotDto>> {
    Ok(Json(
        st.ent
            .supprimer_avoirs_brouillons_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn apercu_avoirs_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(c): Json<CriteresAvoirsLot>,
) -> Res<Json<ApercuAvoirsLotDto>> {
    Ok(Json(
        st.ent
            .apercu_avoirs_lot_for_actor(s.etablissement_id, s.user_id, &s.role, &c)
            .await
            .map_err(map_db)?,
    ))
}

async fn appliquer_avoirs_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<AppliquerAvoirsLotBody>,
) -> Res<(StatusCode, Json<ResultatAvoirsLotDto>)> {
    let d = st
        .ent
        .appliquer_avoirs_lot_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn avoir(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AvoirBody>,
) -> Res<(StatusCode, Json<FactureDetailDto>)> {
    let d = st
        .ent
        .creer_avoir_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

// -- SEPA ---------------------------------------------------------------------

async fn prelevements(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltrePrelevements>,
) -> Res<Json<Vec<PrelevementDto>>> {
    Ok(Json(
        st.ent
            .prelevements_for_actor(s.etablissement_id, s.user_id, &s.role, f.statut, f.date)
            .await
            .map_err(map_db)?,
    ))
}

async fn preparer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PreparationBody>,
) -> Res<Json<RapportPreparationDto>> {
    Ok(Json(
        st.ent
            .preparer_prelevements_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn apercu_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<PreparationBody>,
) -> Result<Json<RapportPreparationDto>, (StatusCode, String)> {
    Ok(Json(
        st.ent
            .apercu_prelevements_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn reporter_du_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ent_types::finances::ReportLotBody>,
) -> Result<StatusCode, (StatusCode, String)> {
    st.ent
        .reporter_du_lot_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn controler_lot(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExportPrelevementsBody>,
) -> Result<Json<Vec<ent_types::finances::AjustementLotDto>>, (StatusCode, String)> {
    Ok(Json(
        st.ent
            .controler_lot_for_actor(s.etablissement_id, s.user_id, &s.role, b.date_execution)
            .await
            .map_err(map_db)?,
    ))
}

async fn exporter_prelevements(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExportPrelevementsBody>,
) -> Result<Response, (StatusCode, String)> {
    let (contenu, nature) = st
        .ent
        .exporter_prelevements_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "export", "sepa", "Export des prélèvements SEPA").await?;
    if nature == "pain008" {
        attachment_response(
            contenu,
            &format!("prelevements-{}.xml", b.date_execution),
            "application/xml; charset=utf-8",
        )
    } else {
        attachment_response(
            contenu,
            &format!("prelevements-{}.csv", b.date_execution),
            "text/csv; charset=utf-8",
        )
    }
}

async fn execution(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExecutionBody>,
) -> Res<Json<RapportExecutionDto>> {
    Ok(Json(
        st.ent
            .constater_execution_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn rejet(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RejetBody>,
) -> Res<Json<RejetDto>> {
    Ok(Json(
        st.ent
            .traiter_rejet_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn rejets(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RejetDto>>> {
    Ok(Json(
        st.ent
            .rejets_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

// -- Règlements, comptes ------------------------------------------------------

async fn reglement(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReglementBody>,
) -> Res<(StatusCode, Json<ReglementDto>)> {
    let r = st
        .ent
        .enregistrer_reglement_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn compte_foyer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CompteFoyerDto>> {
    Ok(Json(
        st.ent
            .compte_foyer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn mode_paiement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModePaiementBody>,
) -> Res<Json<CompteFoyerDto>> {
    Ok(Json(
        st.ent
            .modifier_mode_paiement_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

/// Espace famille : seulement les foyers dont la personne est payeuse.
async fn famille(State(st): State<AppState>, s: EntSession) -> Res<Json<EspaceFamilleFinancesDto>> {
    Ok(Json(
        st.ent
            .espace_finances_famille(s.etablissement_id, s.user_id)
            .await
            .map_err(map_db)?,
    ))
}

// -- Détail famille et contestations (F7) -----------------------------------

async fn facture_famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .facture_famille(s.etablissement_id, s.user_id, id)
            .await
            .map_err(map_db)?,
    ))
}

async fn contester(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContestationBody>,
) -> Res<StatusCode> {
    st.ent
        .contester_for_famille(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn mes_contestations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ContestationDto>>> {
    Ok(Json(
        st.ent
            .mes_contestations(s.etablissement_id, s.user_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn contestations(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<ContestationDto>>> {
    Ok(Json(
        st.ent
            .contestations_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn repondre_contestation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReponseContestationBody>,
) -> Res<StatusCode> {
    st.ent
        .repondre_contestation_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// -- Remises d'ordre et seuil d'émission (F6) -------------------------------

async fn remises(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<PropositionRemiseDto>>> {
    Ok(Json(
        st.ent
            .remises_proposees_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn remise_periode(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RemisePeriodeBody>,
) -> Res<Json<RemisePeriodeDto>> {
    Ok(Json(
        st.ent
            .remise_periode_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn refuser_remise(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<RefusRemiseBody>,
) -> Res<StatusCode> {
    st.ent
        .refuser_remise_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct CourriersQuery {
    palier: Option<i16>,
    depuis: Option<chrono::NaiveDate>,
}

async fn courriers_relance(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<CourriersQuery>,
) -> Res<Response> {
    let octets = st
        .ent
        .courriers_relance_pdf_for_actor(s.etablissement_id, s.user_id, &s.role, q.palier.unwrap_or(2).clamp(1, 4), q.depuis)
        .await
        .map_err(map_db)?;
    attachment_response(octets, "courriers-relance.pdf", "application/pdf")
}

async fn orientation_sociale(
    State(st): State<AppState>,
    s: EntSession,
    Path(foyer): Path<Uuid>,
) -> Res<StatusCode> {
    st.ent
        .orienter_vers_aide_for_actor(s.etablissement_id, s.user_id, &s.role, foyer)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn balance_agee(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<BalanceAgeeDto>> {
    Ok(Json(
        st.ent
            .balance_agee_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn reversements_tiers(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<ReversementTiersDto>> {
    Ok(Json(
        st.ent
            .reversements_tiers_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn reverser_tiers(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ReversementTiersBody>,
) -> Res<StatusCode> {
    st.ent
        .reverser_tiers_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PeriodeDossier {
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
}

async fn dossier_pieces(
    State(st): State<AppState>,
    s: EntSession,
    Query(p): Query<PeriodeDossier>,
) -> Res<Response> {
    let octets = st
        .ent
        .dossier_pieces_for_actor(s.etablissement_id, s.user_id, &s.role, p.du, p.au)
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "export", "comptabilite", "Dossier de pièces").await?;
    attachment_response(octets, &format!("pieces-{}-{}.zip", p.du, p.au), "application/zip")
}

async fn rapport_annuel(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreAnnee>,
) -> Res<Response> {
    let annee = f.annee.unwrap_or_default();
    let octets = st
        .ent
        .rapport_annuel_finances_for_actor(s.etablissement_id, s.user_id, &s.role, &annee)
        .await
        .map_err(map_db)?;
    attachment_response(octets, &format!("rapport-facturation-{annee}.pdf"), "application/pdf")
}

async fn corriger(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CorrectionFactureBody>,
) -> Res<Json<FactureDetailDto>> {
    Ok(Json(
        st.ent
            .corriger_facture_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
            .await
            .map_err(map_db)?,
    ))
}

async fn creances_perte(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CreancePerteDto>>> {
    Ok(Json(
        st.ent
            .creances_perte_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn passer_en_perte(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<CreancePerteBody>,
) -> Res<StatusCode> {
    st.ent
        .passer_en_perte_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn factures_organismes(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<FactureOrganismeDto>>> {
    Ok(Json(
        st.ent
            .factures_organismes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn noter_depot(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepotOrganismeBody>,
) -> Res<StatusCode> {
    st.ent
        .noter_depot_organisme_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct FiltreExcedent {
    annee: String,
}

async fn aides_excedents(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreExcedent>,
) -> Res<Json<Vec<ExcedentAideDto>>> {
    Ok(Json(
        st.ent
            .aides_excedents_for_actor(s.etablissement_id, s.user_id, &s.role, &f.annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn seuil_emission(State(st): State<AppState>, s: EntSession) -> Res<Json<SeuilEmissionDto>> {
    Ok(Json(
        st.ent
            .seuil_emission_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn modifier_seuil_emission(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<SeuilEmissionDto>,
) -> Res<Json<SeuilEmissionDto>> {
    Ok(Json(
        st.ent
            .modifier_seuil_emission_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

// -- Engagements et échantillon (F4) ----------------------------------------

#[derive(Deserialize)]
struct AnneeRequise {
    annee: String,
}

async fn echantillon(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<EmissionBody>,
) -> Res<Json<EchantillonDto>> {
    Ok(Json(
        st.ent
            .echantillon_emission_for_actor(s.etablissement_id, s.user_id, &s.role, &b.factures)
            .await
            .map_err(map_db)?,
    ))
}

async fn engagements_a_verifier(
    State(st): State<AppState>,
    s: EntSession,
    Query(a): Query<AnneeRequise>,
) -> Res<Json<Vec<EngagementDto>>> {
    Ok(Json(
        st.ent
            .engagements_a_verifier_for_actor(s.etablissement_id, s.user_id, &s.role, &a.annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn engagement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(a): Query<AnneeRequise>,
) -> Res<Json<EngagementDto>> {
    Ok(Json(
        st.ent
            .engagement_for_actor(s.etablissement_id, s.user_id, &s.role, id, &a.annee)
            .await
            .map_err(map_db)?,
    ))
}

async fn enregistrer_engagement(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EnregistrerEngagementBody>,
) -> Res<Json<EngagementDto>> {
    use base64::Engine;
    let fichier = match (&b.nom_fichier, &b.contenu_base64) {
        (Some(n), Some(c)) => Some((
            n.clone(),
            base64::engine::general_purpose::STANDARD
                .decode(c.trim())
                .map_err(|_| (StatusCode::BAD_REQUEST, "contenu_base64 invalide".to_string()))?,
        )),
        _ => None,
    };
    Ok(Json(
        st.ent
            .enregistrer_engagement_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b, fichier)
            .await
            .map_err(map_db)?,
    ))
}

// -- Cohabitation avec la comptabilité externe (F14) ------------------------

async fn cohabitation_exporter(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExportCohabitationBody>,
) -> Res<Json<ExportCohabitationDto>> {
    Ok(Json(
        st.ent
            .exporter_cohabitation_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn cohabitation_deposer(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<DepotFactureExterneBody>,
) -> Res<Json<DepotFactureExterneDto>> {
    use base64::Engine;
    let contenu = base64::engine::general_purpose::STANDARD
        .decode(b.contenu_base64.trim())
        .map_err(|_| (StatusCode::BAD_REQUEST, "contenu_base64 invalide".to_string()))?;
    Ok(Json(
        st.ent
            .deposer_facture_externe_for_actor(s.etablissement_id, s.user_id, &s.role, &b, contenu)
            .await
            .map_err(map_db)?,
    ))
}

async fn cohabitation_ecarts(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<EcartPayeurDto>>> {
    Ok(Json(
        st.ent
            .ecarts_payeur_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn cohabitation_lever(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<LeverEcartBody>,
) -> Res<StatusCode> {
    st.ent
        .lever_ecart_payeur_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.resolution)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn cohabitation_soldes(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ImportSoldesBody>,
) -> Res<Json<ImportSoldesDto>> {
    Ok(Json(
        st.ent
            .importer_soldes_externes_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
            .await
            .map_err(map_db)?,
    ))
}

// -- Relances, export comptable ---------------------------------------------

async fn relances(
    State(st): State<AppState>,
    s: EntSession,
    Query(f): Query<FiltreStatut>,
) -> Res<Json<Vec<RelanceDto>>> {
    Ok(Json(
        st.ent
            .relances_for_actor(s.etablissement_id, s.user_id, &s.role, f.statut)
            .await
            .map_err(map_db)?,
    ))
}

async fn proposer_relances(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<RapportRelancesDto>> {
    Ok(Json(
        st.ent
            .proposer_relances_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn confirmer_relance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RelanceDto>> {
    Ok(Json(
        st.ent
            .decider_relance_for_actor(s.etablissement_id, s.user_id, &s.role, id, true)
            .await
            .map_err(map_db)?,
    ))
}

async fn annuler_relance(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<RelanceDto>> {
    Ok(Json(
        st.ent
            .decider_relance_for_actor(s.etablissement_id, s.user_id, &s.role, id, false)
            .await
            .map_err(map_db)?,
    ))
}

async fn exports(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ExportComptableDto>>> {
    Ok(Json(
        st.ent
            .exports_comptables_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn exporter_comptabilite(
    State(st): State<AppState>,
    s: EntSession,
    Json(b): Json<ExportComptableBody>,
) -> Res<(StatusCode, Json<ExportComptableDto>)> {
    let e = st
        .ent
        .exporter_comptabilite_for_actor(s.etablissement_id, s.user_id, &s.role, &b)
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "export", "comptabilite", "Export comptable").await?;
    Ok((StatusCode::CREATED, Json(e)))
}

async fn export_contenu(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ExportComptableDto>> {
    let e = st
        .ent
        .export_comptable_contenu_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    tracer_acces(&st, &s, "export", "comptabilite", "Re-téléchargement d'un export comptable").await?;
    Ok(Json(e))
}

async fn annuler_export(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AnnulerExportBody>,
) -> Res<Json<ExportComptableDto>> {
    Ok(Json(
        st.ent
            .annuler_export_comptable_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.motif)
            .await
            .map_err(map_db)?,
    ))
}

// -- Paiement en ligne (désactivé) ---------------------------------------------

async fn etat_paiement(_s: EntSession) -> Json<EtatPaiementEnLigneDto> {
    Json(ent_db::paiement_en_ligne::etat_dto(
        &ent_db::paiement_en_ligne::PaiementDesactive,
    ))
}

async fn intention_paiement(
    _s: EntSession,
    Json(_b): Json<IntentionPaiementBody>,
) -> Res<Json<EtatPaiementEnLigneDto>> {
    Err((
        StatusCode::CONFLICT,
        ent_db::paiement_en_ligne::ErreurPaiement::Desactive.to_string(),
    ))
}

// -- Scolarité -------------------------------------------------------------------

async fn regime(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RegimeBody>,
) -> Res<Json<EvenementScolariteDto>> {
    Ok(Json(
        st.ent
            .changer_regime_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FiltreApercuSortie {
    date: chrono::NaiveDate,
}

async fn apercu_sortie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<FiltreApercuSortie>,
) -> Res<Json<ApercuSortieDto>> {
    Ok(Json(
        st.ent
            .apercu_sortie_for_actor(s.etablissement_id, s.user_id, &s.role, id, q.date)
            .await
            .map_err(map_db)?,
    ))
}

async fn arret_prelevements_sortie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<FiltreApercuSortie>,
) -> Res<Json<ArretPrelevementsDto>> {
    Ok(Json(
        st.ent
            .arreter_prelevements_depart_for_actor(s.etablissement_id, s.user_id, &s.role, id, q.date)
            .await
            .map_err(map_db)?,
    ))
}

async fn reprise_prelevements_sortie(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent
        .reprendre_prelevements_depart_for_actor(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sortie(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SortieBody>,
) -> Res<Json<EvenementScolariteDto>> {
    Ok(Json(
        st.ent
            .enregistrer_sortie_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodes(State(st): State<AppState>, s: EntSession) -> Res<Json<PeriodesComptablesDto>> {
    st.ent
        .periodes_comptables_for_actor(s.etablissement_id, s.user_id, &s.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn clore_periode(State(st): State<AppState>, s: EntSession, Json(b): Json<PeriodeBody>) -> Res<StatusCode> {
    st.ent
        .clore_periode_for_actor(s.etablissement_id, s.user_id, &s.role, b.mois)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn rouvrir_periode(State(st): State<AppState>, s: EntSession, Json(b): Json<PeriodeBody>) -> Res<StatusCode> {
    st.ent
        .rouvrir_periode_for_actor(s.etablissement_id, s.user_id, &s.role, b.mois, &b.motif)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct Arret {
    arret: NaiveDate,
}

async fn produits_d_avance(State(st): State<AppState>, s: EntSession, Query(q): Query<Arret>) -> Res<Json<ProduitsAvanceDto>> {
    st.ent
        .produits_d_avance_for_actor(s.etablissement_id, s.user_id, &s.role, q.arret)
        .await
        .map(Json)
        .map_err(map_db)
}
