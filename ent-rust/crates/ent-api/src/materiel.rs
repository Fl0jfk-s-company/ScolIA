//! Routes `/materiel/*` du socle 44, lot M1 : inventaire, prêts et retours, demandes d'intervention.
//!
//! Aucune règle ici : droits, états, unicité du prêt ouvert et cloisonnement sont dans `ent-db` (`materiel_m1.rs`).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::materiel_m1::{
    BienSaisie, BienVue, EmprunteurVue, EtatSaisie, InterventionVue,
    PretSaisie, PretVue, RetourSaisie, SuiviSaisie,
};
use ent_db::materiel_m3::{ReservableSaisie, ReservableVue, ReservationSaisie, ReservationVue};
use ent_db::materiel_m4::{
    EtiquetteVue, ImportRapport, ImportSaisie, InventaireSaisie, InventaireVue, PointageSaisie,
    PointageVue,
};
use ent_db::materiel_m5::TableauVue;
use ent_types::materiel::{ClassementDto, ClassementSaisieDto, SousCategorieDto, SousCategorieSaisieDto};
use ent_types::materiel_suivi::*;
use ent_types::materiel::{SortieBienDto, SortieReglagesDto, SortieSaisieDto, SortieTraceDto};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/materiel/biens", get(biens).post(bien_creer))
        .route("/materiel/biens/scan", get(bien_scan))
        .route("/materiel/biens/{id}/etat", post(bien_etat))
        .route("/materiel/biens/{id}/proprietaire", post(proprietaire))
        .route("/materiel/biens/{id}/proposition", post(proposition))
        .route("/materiel/biens/{id}/effacement", post(effacement))
        .route("/materiel/biens/{id}/sortie", post(sortir))
        .route("/materiel/sortie/biens", get(sortie_biens))
        .route("/materiel/sortie/registre", get(sorties))
        .route(
            "/materiel/sortie/reglages",
            get(sortie_reglages).post(sortie_reglages_definir),
        )
        .route("/materiel/prets", get(prets).post(preter))
        .route("/materiel/prets/{id}/retour", post(retour))
        .route("/materiel/mes-prets", get(mes_prets))
        .route("/materiel/mon-materiel", get(mon_materiel))
        .route("/materiel/emprunteurs", get(emprunteurs))
        .route("/materiel/biens/{id}/reservable", post(bien_reservable))
        .route("/materiel/reservables", get(reservables))
        .route("/materiel/tableau", get(tableau))
        .route("/materiel/restitutions", get(restitutions))
        .route("/materiel/import", post(import))
        .route("/materiel/etiquettes", get(etiquettes))
        .route(
            "/materiel/inventaires",
            get(inventaires).post(inventaire_ouvrir),
        )
        .route("/materiel/inventaires/{id}/pointer", post(pointer))
        .route("/materiel/inventaires/{id}/ecarts", get(ecarts))
        .route("/materiel/inventaires/{id}/clore", post(inventaire_clore))
        .route(
            "/materiel/reservations",
            get(reservations).post(reservation_creer),
        )
        .route(
            "/materiel/reservations/{id}/annuler",
            post(reservation_annuler),
        )
        .route(
            "/materiel/interventions",
            get(interventions).post(intervention_ouvrir),
        )
        .route("/materiel/interventions/{id}/reouverture", post(intervention_rouvrir))
        .route("/materiel/interventions/{id}/fermeture-salle", post(salle_fermer))
        .route("/materiel/interventions/{id}/reouverture-salle", post(salle_rouvrir))
        .route("/materiel/salles/etiquettes", get(salles_etiquettes))
        .route("/materiel/sous-categories", get(sous_categories).post(sous_categorie_creer))
        .route("/materiel/sous-categories/{id}/retrait", post(sous_categorie_retirer))
        .route("/materiel/classement", get(classement).post(classer))
        .route("/materiel/badges/{id}/desactivation", post(desactivation))
        .route("/materiel/traitements", get(traitements))
        .route("/materiel/interventions/{id}/traitement", post(traiter))
        .route("/materiel/salles", get(salles))
        .route("/materiel/fiches", get(fiches))
        .route("/materiel/durees-pret", get(durees_pret).post(regler_duree_pret))
        .route("/materiel/stocks", get(stocks).post(creer_stock))
        .route("/materiel/stocks/{id}/mouvement", post(mouvement_stock))
        .route("/materiel/etats-lieux", get(etats_lieux).post(creer_etat_lieux))
        .route("/materiel/etats-lieux/{id}/contresignature", post(contresigner_etat_lieux))
        .route("/materiel/etats-lieux/chambres", get(chambres_etats))
        .route("/materiel/biens/{id}/fiche", post(fiche_bien))
        .route(
            "/materiel/interventions/{id}/suivi",
            post(intervention_suivre),
        )
}

#[derive(Debug, Deserialize)]
struct FiltreBiens {
    categorie: Option<String>,
    etat: Option<String>,
}

#[derive(Debug, Deserialize)]
struct FiltrePrets {
    #[serde(default)]
    ouverts: bool,
    #[serde(default)]
    retards: bool,
}

#[derive(Debug, Deserialize)]
struct FiltreInterventions {
    #[serde(default)]
    ouvertes: bool,
}

async fn biens(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreBiens>,
) -> Res<Json<Vec<BienVue>>> {
    Ok(Json(
        s.ent
            .materiel_biens(&acteur(&session), f.categorie.as_deref(), f.etat.as_deref())
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FiltreScan {
    etiquette: String,
}

/// Lot M6 : le scan mobile retrouve un bien par son étiquette (tout le personnel qui peut signaler).
async fn bien_scan(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreScan>,
) -> Res<Json<BienVue>> {
    Ok(Json(
        s.ent
            .materiel_bien_par_etiquette(&acteur(&session), &f.etiquette)
            .await
            .map_err(map_db)?,
    ))
}

async fn bien_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<BienSaisie>,
) -> Res<(StatusCode, Json<BienVue>)> {
    let v = s
        .ent
        .materiel_bien_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn bien_etat(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EtatSaisie>,
) -> Res<Json<BienVue>> {
    Ok(Json(
        s.ent
            .materiel_bien_etat(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn prets(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltrePrets>,
) -> Res<Json<Vec<PretVue>>> {
    Ok(Json(
        s.ent
            .materiel_prets(&acteur(&session), f.ouverts, f.retards)
            .await
            .map_err(map_db)?,
    ))
}

async fn preter(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<PretSaisie>,
) -> Res<(StatusCode, Json<PretVue>)> {
    let v = s
        .ent
        .materiel_preter(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn retour(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetourSaisie>,
) -> Res<Json<PretVue>> {
    Ok(Json(
        s.ent
            .materiel_retour(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn mes_prets(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<PretVue>>> {
    Ok(Json(
        s.ent
            .materiel_mes_prets(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn mon_materiel(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ent_types::materiel::MonPretDto>>> {
    Ok(Json(
        s.ent
            .materiel_mon_materiel_for_user(session.etablissement_id, session.user_id, &session.role)
            .await
            .map_err(map_db)?,
    ))
}

async fn interventions(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreInterventions>,
) -> Res<Json<Vec<InterventionVue>>> {
    Ok(Json(
        s.ent
            .materiel_interventions(&acteur(&session), f.ouvertes)
            .await
            .map_err(map_db)?,
    ))
}

async fn intervention_ouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ent_db::materiel_salle::SignalementSalle>,
) -> Res<(StatusCode, Json<InterventionVue>)> {
    let v = s
        .ent
        .materiel_signalement_ouvrir(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn traitements(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<TraitementDto>>> {
    Ok(Json(s.ent.materiel_traitements(&acteur(&session)).await.map_err(map_db)?))
}

async fn traiter(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>, Json(d): Json<TraitementSaisieDto>) -> Res<StatusCode> {
    s.ent.materiel_traiter(&acteur(&session), id, d).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn salle_fermer(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent.materiel_salle_fermer(&acteur(&session), id).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn salle_rouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(v): Json<ent_db::materiel_salle::Verification>,
) -> Res<StatusCode> {
    s.ent.materiel_salle_rouvrir(&acteur(&session), id, v).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn salles_etiquettes(State(s): State<AppState>, session: EntSession) -> Res<Json<ent_types::cdi_campagne::PlancheCdiDto>> {
    Ok(Json(s.ent.materiel_salles_etiquettes(&acteur(&session)).await.map_err(map_db)?))
}

async fn sous_categories(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<SousCategorieDto>>> {
    Ok(Json(s.ent.materiel_sous_categories(&acteur(&session)).await.map_err(map_db)?))
}

async fn sous_categorie_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SousCategorieSaisieDto>,
) -> Res<(StatusCode, Json<Uuid>)> {
    let id = s.ent.materiel_sous_categorie_creer(&acteur(&session), b).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(id)))
}

async fn sous_categorie_retirer(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent.materiel_sous_categorie_retirer(&acteur(&session), id).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn classement(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ClassementDto>>> {
    Ok(Json(s.ent.materiel_classement(&acteur(&session)).await.map_err(map_db)?))
}

async fn classer(State(s): State<AppState>, session: EntSession, Json(b): Json<ClassementSaisieDto>) -> Res<StatusCode> {
    s.ent.materiel_classer(&acteur(&session), b).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(serde::Deserialize)]
struct DesactivationBody {
    faite: bool,
}

async fn desactivation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DesactivationBody>,
) -> Res<StatusCode> {
    s.ent.materiel_badge_desactivation(&acteur(&session), id, b.faite).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn salles(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<SalleMaterielDto>>> {
    Ok(Json(s.ent.materiel_salles(&acteur(&session)).await.map_err(map_db)?))
}

async fn fiches(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<BienFicheDto>>> {
    Ok(Json(s.ent.materiel_fiches(&acteur(&session)).await.map_err(map_db)?))
}

async fn fiche_bien(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>, Json(d): Json<FicheBienDto>) -> Res<StatusCode> {
    s.ent.materiel_bien_fiche(&acteur(&session), id, d).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn stocks(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<StockDto>>> {
    Ok(Json(s.ent.materiel_stocks(&acteur(&session)).await.map_err(map_db)?))
}

async fn creer_stock(State(s): State<AppState>, session: EntSession, Json(d): Json<StockSaisieDto>) -> Res<StatusCode> {
    s.ent.materiel_stock_creer(&acteur(&session), d).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn mouvement_stock(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>, Json(d): Json<MouvementStockDto>) -> Res<StatusCode> {
    s.ent.materiel_stock_mouvement(&acteur(&session), id, d).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn etats_lieux(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<EtatLieuxDto>>> {
    Ok(Json(s.ent.materiel_etats_lieux(&acteur(&session)).await.map_err(map_db)?))
}

async fn chambres_etats(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ChambreEtatDto>>> {
    Ok(Json(s.ent.materiel_chambres_etats(&acteur(&session)).await.map_err(map_db)?))
}

async fn creer_etat_lieux(State(s): State<AppState>, session: EntSession, Json(d): Json<EtatLieuxSaisieDto>) -> Res<StatusCode> {
    s.ent.materiel_etat_lieux_creer(&acteur(&session), d).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn contresigner_etat_lieux(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent.materiel_etat_lieux_contresigner(&acteur(&session), id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn durees_pret(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<DureePretDto>>> {
    Ok(Json(s.ent.materiel_durees_pret(&acteur(&session)).await.map_err(map_db)?))
}

async fn regler_duree_pret(State(s): State<AppState>, session: EntSession, Json(d): Json<DureePretDto>) -> Res<StatusCode> {
    s.ent.materiel_duree_pret_regler(&acteur(&session), d).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn intervention_rouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<InterventionVue>> {
    Ok(Json(
        s.ent
            .materiel_intervention_rouvrir(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn intervention_suivre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SuiviSaisie>,
) -> Res<Json<InterventionVue>> {
    Ok(Json(
        s.ent
            .materiel_intervention_suivre(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FiltreEmprunteurs {
    q: String,
}

async fn emprunteurs(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreEmprunteurs>,
) -> Res<Json<Vec<EmprunteurVue>>> {
    Ok(Json(
        s.ent
            .materiel_emprunteurs(&acteur(&session), &f.q)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FiltreReservations {
    bien_id: Option<Uuid>,
    #[serde(default)]
    miennes: bool,
}

async fn bien_reservable(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ReservableSaisie>,
) -> Res<Json<ReservableVue>> {
    Ok(Json(
        s.ent
            .materiel_bien_reservable(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn reservables(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ReservableVue>>> {
    Ok(Json(
        s.ent
            .materiel_reservables(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn reservations(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreReservations>,
) -> Res<Json<Vec<ReservationVue>>> {
    Ok(Json(
        s.ent
            .materiel_reservations(&acteur(&session), f.bien_id, f.miennes)
            .await
            .map_err(map_db)?,
    ))
}

async fn reservation_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ReservationSaisie>,
) -> Res<(StatusCode, Json<ReservationVue>)> {
    let v = s
        .ent
        .materiel_reservation_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn reservation_annuler(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ReservationVue>> {
    Ok(Json(
        s.ent
            .materiel_reservation_annuler(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FiltreEtiquettes {
    categorie: Option<String>,
}

async fn import(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ImportSaisie>,
) -> Res<Json<ImportRapport>> {
    Ok(Json(
        s.ent
            .materiel_import(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}

async fn etiquettes(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreEtiquettes>,
) -> Res<Json<Vec<EtiquetteVue>>> {
    Ok(Json(
        s.ent
            .materiel_etiquettes(&acteur(&session), f.categorie.as_deref())
            .await
            .map_err(map_db)?,
    ))
}

async fn inventaires(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<InventaireVue>>> {
    Ok(Json(
        s.ent
            .materiel_inventaires(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn inventaire_ouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<InventaireSaisie>,
) -> Res<(StatusCode, Json<InventaireVue>)> {
    let v = s
        .ent
        .materiel_inventaire_ouvrir(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn pointer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PointageSaisie>,
) -> Res<Json<PointageVue>> {
    Ok(Json(
        s.ent
            .materiel_pointer(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn ecarts(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<BienVue>>> {
    Ok(Json(
        s.ent
            .materiel_inventaire_ecarts(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn inventaire_clore(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<InventaireVue>> {
    Ok(Json(
        s.ent
            .materiel_inventaire_clore(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn tableau(State(s): State<AppState>, session: EntSession) -> Res<Json<TableauVue>> {
    Ok(Json(
        s.ent
            .materiel_tableau(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn restitutions(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<PretVue>>> {
    Ok(Json(
        s.ent
            .materiel_restitutions(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct Proprietaire {
    proprietaire: String,
}

#[derive(Debug, Deserialize)]
struct Proposition {
    proposer: bool,
}

#[derive(Debug, Deserialize)]
struct Effacement {
    methode: String,
    efface_le: chrono::NaiveDate,
}

async fn proprietaire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Proprietaire>,
) -> Res<Json<SortieBienDto>> {
    Ok(Json(
        s.ent
            .materiel_proprietaire(&acteur(&session), id, &b.proprietaire)
            .await
            .map_err(map_db)?,
    ))
}

async fn proposition(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Proposition>,
) -> Res<Json<SortieBienDto>> {
    Ok(Json(
        s.ent
            .materiel_reforme_proposer(&acteur(&session), id, b.proposer)
            .await
            .map_err(map_db)?,
    ))
}

async fn effacement(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Effacement>,
) -> Res<Json<SortieBienDto>> {
    Ok(Json(
        s.ent
            .materiel_effacement_attester(&acteur(&session), id, &b.methode, b.efface_le)
            .await
            .map_err(map_db)?,
    ))
}

async fn sortir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SortieSaisieDto>,
) -> Res<Json<SortieTraceDto>> {
    Ok(Json(
        s.ent
            .materiel_sortir(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn sortie_biens(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SortieBienDto>>> {
    Ok(Json(
        s.ent
            .materiel_sortie_biens(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn sorties(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SortieTraceDto>>> {
    Ok(Json(
        s.ent
            .materiel_sorties(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn sortie_reglages(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<SortieReglagesDto>> {
    Ok(Json(
        s.ent
            .materiel_sortie_reglages(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn sortie_reglages_definir(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SortieReglagesDto>,
) -> Res<Json<SortieReglagesDto>> {
    Ok(Json(
        s.ent
            .materiel_sortie_reglages_definir(&acteur(&session), b)
            .await
            .map_err(map_db)?,
    ))
}
