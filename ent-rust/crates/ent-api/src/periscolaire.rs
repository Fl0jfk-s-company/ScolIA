//! Routes du périscolaire et des transports (socle 43, lots P0 et T0). L'autorité est `ent-db`
//! (`periscolaire.rs`) : droits `periscolaire.*` / `transport.*`, cloisonnement, journal.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_types::periscolaire::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/periscolaire/activites", get(activites).post(creer_activite))
        .route("/periscolaire/activites/{id}/etat", post(changer_etat))
        .route("/periscolaire/activites/{id}", axum::routing::put(modifier_activite))
        .route("/transports/abonnements/{id}/non-monte", post(non_monte))
        .route("/famille/transports/jour", get(etat_transports))
        .route("/periscolaire/purges", get(purges_apercu))
        .route("/periscolaire/purges/{categorie}", post(purger))
        .route("/periscolaire/activites/{id}/inscriptions", get(inscriptions).post(inscrire))
        .route("/periscolaire/activites/{id}/seances", get(seances).post(generer_seances))
        .route("/periscolaire/inscriptions/{id}/autorisation", post(autoriser))
        .route("/periscolaire/inscriptions/{id}/retrait", post(retirer))
        .route("/periscolaire/seances/{id}/annulation", post(annuler_seance))
        .route("/periscolaire/seances/{id}/appel", get(lire_appel).post(faire_appel))
        .route("/periscolaire/a-facturer", get(a_facturer))
        .route("/transports/lignes", get(lignes).post(creer_ligne))
        .route("/transports/lignes/{id}/abonnements", post(abonner))
        .route("/transports/lignes/{id}/montees", get(qui_monte))
        .route("/transports/abonnements/{id}/cloture", post(clore))
        .route("/transports/import", post(importer))
        .route("/transports/lignes/{id}/avis", post(avis_transport))
        .route("/transports/lignes/{id}/historique", get(historique_ligne))
        .route("/transports/lignes/{id}/historique.csv", get(historique_ligne_csv))
        .route("/transports/lignes/{id}/incidents", post(noter_incident_ligne))
        .route("/transports/lignes/{id}/exercices", post(tracer_exercice_car))
        .route("/transports/covoiturage-a-regarder", get(covoiturage_a_regarder))
        .route("/transports/perturbations", get(perturbations))
        .route("/periscolaire/seances/{id}/attendus", get(attendus))
        .route("/periscolaire/seances/{id}/ponctuel", post(poser_ponctuel))
        .route("/periscolaire/activites/{id}/grille", get(grille))
        .route("/periscolaire/inscriptions/{id}/grille", post(poser_grille))
        .route("/periscolaire/hors-cours", get(hors_cours))
        .route("/periscolaire/seances/{id}/appel-assiduite", post(appel_assiduite))
        .route("/periscolaire/facturation", post(facturer))
        .route("/periscolaire/eleves/{id}/attestation", get(attestation))
        .route("/periscolaire/eleves/{id}/attestation.pdf", get(attestation_pdf))
        .route("/periscolaire/seances/{id}/remise", post(remettre))
        .route("/periscolaire/seances/{id}/depart", post(marquer_depart))
        .route(
            "/periscolaire/reglage-fin",
            get(reglage_fin).put(definir_reglage_fin),
        )
        .route(
            "/periscolaire/seances/{id}/suppleant",
            post(poser_suppleant),
        )
        .route("/periscolaire/seances/{id}/encadrement", get(encadrement))
        .route("/periscolaire/seances/{id}/renfort", post(poser_renfort))
        .route(
            "/periscolaire/seances/{id}/derogation-capacite",
            post(deroger_capacite),
        )
        .route(
            "/periscolaire/seances/{id}/remise/{eleve_id}",
            get(habilitees),
        )
        .route("/famille/periscolaire/activites", get(activites_famille))
        .route("/famille/periscolaire/activites/{id}/inscription", post(demander_inscription))
        .route("/famille/periscolaire/inscriptions/{id}/retrait", post(retirer_famille))
        .route("/famille/periscolaire/calendrier", get(calendrier_famille))
        .route(
            "/famille/periscolaire/seances/{id}/depart",
            post(depart_famille),
        )
        .route(
            "/famille/periscolaire/inscriptions/{id}/accepter",
            post(accepter_famille),
        )
        .route("/periscolaire/inscriptions/{id}/accepter", post(accepter))
        .route(
            "/periscolaire/inscriptions/{id}/place-reservee",
            post(place_reservee),
        )
        .route(
            "/periscolaire/activites/{id}/places-reservees",
            get(reservees).put(regler_reservees),
        )
        .route(
            "/periscolaire/reglage-attente",
            get(delai_attente).put(regler_delai_attente),
        )
        .route("/periscolaire/etat-facturation", get(etat_facturation))
        .route("/periscolaire/heures", get(heures))
        .route(
            "/famille/periscolaire/seances/{id}/absence",
            post(absence_famille),
        )
}

async fn activites(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ActiviteDto>>> {
    s.ent.activites_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn modifier_activite(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<CreerActiviteBody>) -> Res<Json<ActiviteDto>> {
    s.ent.modifier_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn non_monte(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<NonMonteBody>) -> Res<StatusCode> {
    s.ent.signaler_non_monte_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(|()| StatusCode::CREATED).map_err(map_db)
}

async fn etat_transports(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EtatTransportDto>>> {
    s.ent.etat_transports_famille_for_actor(se.etablissement_id, se.user_id).await.map(Json).map_err(map_db)
}

async fn purges_apercu(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ent_types::internat_pilotage::PurgeInternatDto>>> {
    s.ent.periscolaire_purges_apercu_a(se.etablissement_id, se.user_id, &se.role, chrono::Utc::now()).await.map(Json).map_err(map_db)
}

async fn purger(State(s): State<AppState>, se: EntSession, Path(categorie): Path<String>) -> Res<Json<ent_types::internat_pilotage::PurgeInternatDto>> {
    s.ent.periscolaire_purger_a(se.etablissement_id, se.user_id, &se.role, &categorie, chrono::Utc::now()).await.map(Json).map_err(map_db)
}

async fn creer_activite(State(s): State<AppState>, se: EntSession, Json(b): Json<CreerActiviteBody>) -> Res<(StatusCode, Json<ActiviteDto>)> {
    s.ent.creer_activite_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn changer_etat(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<ChangerEtatActiviteBody>) -> Res<Json<ActiviteDto>> {
    s.ent.changer_etat_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.etat).await.map(Json).map_err(map_db)
}

async fn inscriptions(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<InscriptionDto>>> {
    s.ent.inscriptions_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn inscrire(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<InscrireBody>) -> Res<(StatusCode, Json<InscriptionDto>)> {
    s.ent.inscrire_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn autoriser(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<AutoriserBody>) -> Res<Json<InscriptionDto>> {
    s.ent.autoriser_inscription_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn retirer(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<RetirerBody>) -> Res<Json<InscriptionDto>> {
    s.ent.retirer_inscription_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn seances(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<SeanceDto>>> {
    s.ent.seances_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn generer_seances(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<GenererSeancesBody>) -> Res<Json<Vec<SeanceDto>>> {
    s.ent.generer_seances_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn annuler_seance(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<AnnulerSeanceBody>) -> Res<Json<SeanceDto>> {
    s.ent.annuler_seance_activite_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn faire_appel(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<AppelBody>) -> Res<Json<SeanceAppelDto>> {
    s.ent.faire_appel_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn lire_appel(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<SeanceAppelDto>> {
    s.ent.lire_appel_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn a_facturer(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LigneAFacturerDto>>> {
    s.ent.lignes_a_facturer_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn lignes(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<LigneDto>>> {
    s.ent.lignes_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn creer_ligne(State(s): State<AppState>, se: EntSession, Json(b): Json<CreerLigneBody>) -> Res<(StatusCode, Json<LigneDto>)> {
    s.ent.creer_ligne_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn abonner(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<AbonnerBody>) -> Res<(StatusCode, Json<AbonnementDto>)> {
    s.ent.abonner_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

#[derive(Deserialize)]
struct ClotureBody {
    au: NaiveDate,
}

async fn clore(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<ClotureBody>) -> Res<Json<AbonnementDto>> {
    s.ent.clore_abonnement_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.au).await.map(Json).map_err(map_db)
}

#[derive(Deserialize)]
struct MonteesQuery {
    jour: NaiveDate,
    arret_id: Option<Uuid>,
}

async fn qui_monte(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Query(q): Query<MonteesQuery>) -> Res<Json<Vec<MonteeDto>>> {
    s.ent.qui_monte_for_actor(se.etablissement_id, se.user_id, &se.role, id, q.jour, q.arret_id).await.map(Json).map_err(map_db)
}

async fn importer(State(s): State<AppState>, se: EntSession, Json(b): Json<ImporterBody>) -> Res<Json<ResultatImportDto>> {
    s.ent.importer_abonnements_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(Json).map_err(map_db)
}

async fn avis_transport(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<AvisTransportBody>) -> Res<(StatusCode, Json<AvisTransportDto>)> {
    s.ent.avis_transport_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn appel_assiduite(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<OuvertureAppelDto>> {
    s.ent.ouvrir_appel_assiduite_for_actor(se.etablissement_id, se.user_id, &se.role, id).await.map(Json).map_err(map_db)
}

async fn facturer(State(s): State<AppState>, se: EntSession, Json(b): Json<FacturerPeriscolaireBody>) -> Res<Json<ResultatFacturationDto>> {
    s.ent.facturer_periscolaire_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(Json).map_err(map_db)
}

#[derive(Deserialize)]
struct PeriodeQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn attestation(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Query(q): Query<PeriodeQuery>) -> Res<Json<AttestationDto>> {
    s.ent.attestation_presence_for_actor(se.etablissement_id, se.user_id, &se.role, id, q.du, q.au).await.map(Json).map_err(map_db)
}

async fn activites_famille(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ActiviteFamilleDto>>> {
    s.ent.activites_famille_for_actor(se.etablissement_id, se.user_id).await.map(Json).map_err(map_db)
}

async fn demander_inscription(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<DemandeInscriptionBody>) -> Res<(StatusCode, Json<InscriptionDto>)> {
    s.ent.demander_inscription_famille_for_actor(se.etablissement_id, se.user_id, id, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn retirer_famille(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<InscriptionDto>> {
    s.ent.retirer_inscription_famille_for_actor(se.etablissement_id, se.user_id, id).await.map(Json).map_err(map_db)
}

async fn calendrier_famille(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<SeanceFamilleDto>>> {
    s.ent.calendrier_famille_for_actor(se.etablissement_id, se.user_id).await.map(Json).map_err(map_db)
}

async fn attestation_pdf(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Query(q): Query<PeriodeQuery>) -> Result<axum::response::Response, (StatusCode, String)> {
    let a = s.ent.attestation_presence_for_actor(se.etablissement_id, se.user_id, &se.role, id, q.du, q.au).await.map_err(map_db)?;
    let bytes = ent_db::periscolaire_suites::pdf_attestation(&a);
    crate::routes::attachment_response(bytes, &format!("attestation-periscolaire-{id}.pdf"), "application/pdf")
}

async fn habilitees(State(s): State<AppState>, se: EntSession, Path((id, eleve)): Path<(Uuid, Uuid)>) -> Res<Json<Vec<PersonneHabiliteeDto>>> {
    s.ent.personnes_habilitees_remise_for_actor(se.etablissement_id, se.user_id, &se.role, id, eleve).await.map(Json).map_err(map_db)
}

async fn remettre(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<RemiseBody>) -> Res<(StatusCode, Json<RemiseDto>)> {
    s.ent.remettre_eleve_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(|d| (StatusCode::CREATED, Json(d))).map_err(map_db)
}

async fn marquer_depart(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<DepartBody>) -> Res<StatusCode> {
    s.ent.marquer_depart_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(|()| StatusCode::CREATED).map_err(map_db)
}

async fn reglage_fin(State(s): State<AppState>, se: EntSession) -> Res<Json<ReglageFinDto>> {
    s.ent.reglage_fin_for_actor(se.etablissement_id, se.user_id, &se.role).await.map(Json).map_err(map_db)
}

async fn definir_reglage_fin(State(s): State<AppState>, se: EntSession, Json(b): Json<ReglageFinDto>) -> Res<StatusCode> {
    s.ent.definir_reglage_fin_for_actor(se.etablissement_id, se.user_id, &se.role, &b).await.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

async fn poser_suppleant(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>, Json(b): Json<PoserSuppleantBody>) -> Res<Json<SeanceDto>> {
    s.ent.poser_suppleant_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b).await.map(Json).map_err(map_db)
}

async fn encadrement(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<EncadrementDto>> {
    s.ent
        .encadrement_seance_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_renfort(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RenfortBody>,
) -> Res<Json<EncadrementDto>> {
    s.ent
        .poser_renfort_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn deroger_capacite(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DerogationCapaciteBody>,
) -> Res<Json<EncadrementDto>> {
    s.ent
        .deroger_capacite_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct JourQuery {
    jour: Option<NaiveDate>,
}

async fn perturbations(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<Vec<PerturbationDto>>> {
    s.ent
        .perturbations_transport_for_actor(se.etablissement_id, se.user_id, &se.role, q.jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn attendus(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<AttenduDto>>> {
    s.ent
        .attendus_seance_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_ponctuel(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoserPonctuelBody>,
) -> Res<Json<Vec<AttenduDto>>> {
    s.ent
        .poser_ponctuel_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn grille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<GrilleLigneDto>>> {
    s.ent
        .grille_soir_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn poser_grille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PoserGrilleBody>,
) -> Res<Json<GrilleLigneDto>> {
    s.ent
        .poser_grille_soir_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn hors_cours(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<JourQuery>,
) -> Res<Json<HorsCoursDto>> {
    s.ent
        .hors_cours_for_actor(se.etablissement_id, se.user_id, &se.role, q.jour)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn depart_famille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DepartAnnonceBody>,
) -> Res<StatusCode> {
    s.ent
        .exiger_appareil_reconnu(se.etablissement_id, se.user_id, se.session_id)
        .await
        .map_err(map_db)?;
    s.ent
        .depart_annonce_for_actor(se.etablissement_id, se.user_id, id, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn absence_famille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AbsenceFamilleBody>,
) -> Res<StatusCode> {
    s.ent
        .exiger_appareil_reconnu(se.etablissement_id, se.user_id, se.session_id)
        .await
        .map_err(map_db)?;
    s.ent
        .absence_famille_for_actor(se.etablissement_id, se.user_id, id, &b)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Nombre {
    nombre: i16,
}

#[derive(Debug, serde::Deserialize)]
struct Bornes {
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
}

async fn accepter_famille(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .accepter_place_famille_for_actor(se.etablissement_id, se.user_id, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn accepter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .accepter_place_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn place_reservee(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .attribuer_place_reservee_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn reservees(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::periscolaire_places::PlacesReservees>> {
    s.ent
        .places_reservees_for_actor(se.etablissement_id, se.user_id, &se.role, id, None)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn regler_reservees(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Nombre>,
) -> Res<Json<ent_db::periscolaire_places::PlacesReservees>> {
    s.ent
        .places_reservees_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            Some(b.nombre),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn delai_attente(State(s): State<AppState>, se: EntSession) -> Res<Json<Nombre>> {
    s.ent
        .delai_attente_for_actor(se.etablissement_id, se.user_id, &se.role, None)
        .await
        .map(|nombre| Json(Nombre { nombre }))
        .map_err(map_db)
}

async fn regler_delai_attente(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<Nombre>,
) -> Res<Json<Nombre>> {
    s.ent
        .delai_attente_for_actor(se.etablissement_id, se.user_id, &se.role, Some(b.nombre))
        .await
        .map(|nombre| Json(Nombre { nombre }))
        .map_err(map_db)
}

async fn etat_facturation(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Bornes>,
) -> Res<Json<Vec<ent_db::periscolaire_places::LigneFacturation>>> {
    s.ent
        .etat_facturation_periscolaire_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            q.du,
            q.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn heures(
    State(s): State<AppState>,
    se: EntSession,
    Query(q): Query<Bornes>,
) -> Res<Json<Vec<ent_db::periscolaire_places::HeuresIntervenant>>> {
    s.ent
        .heures_intervenants_for_actor(se.etablissement_id, se.user_id, &se.role, q.du, q.au)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Depuis {
    du: Option<NaiveDate>,
}

async fn historique_ligne(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Depuis>,
) -> Res<Json<Vec<ent_types::periscolaire_services::FaitLigneDto>>> {
    s.ent
        .historique_ligne_for_actor(se.etablissement_id, se.user_id, &se.role, id, q.du)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn historique_ligne_csv(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<Depuis>,
) -> Res<impl axum::response::IntoResponse> {
    let csv = s
        .ent
        .historique_ligne_csv_for_actor(se.etablissement_id, se.user_id, &se.role, id, q.du)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"ligne.csv\""),
        ],
        csv,
    ))
}

async fn noter_incident_ligne(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::periscolaire_services::IncidentLigneBody>,
) -> Res<StatusCode> {
    s.ent
        .noter_incident_ligne_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn tracer_exercice_car(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::periscolaire_services::ExerciceCarBody>,
) -> Res<StatusCode> {
    s.ent
        .tracer_exercice_car_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn covoiturage_a_regarder(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<ent_types::periscolaire_services::CompteCovoitARegarderDto>>> {
    s.ent
        .covoiturage_a_regarder_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}
