//! Routes des lots DEM2 à DEM6 du socle 46 : élections au CA et internes (`/elections-ca*`), séances, votes,
//! délibérations et actes (`/seances*`, `/deliberations*`), et ce que voit un électeur ou un membre (`/mes-instances*`).
//!
//! L'autorité est `ent-db` (`elections_ca.rs`, `seances_instances.rs`). Aucun contrôle de rôle codé en dur ici.
//! Aucune réponse n'est mise en cache.

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use base64::Engine;
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::elections_materiel::MaterielVote;
use ent_db::seances_suite::{Delegations, LigneTableauInstance};
use ent_db::elections_ca::{Departager, DeposerListe, ElecteurVue, ElectionDetail, ElectionVue, MonElection, OuvrirElection, ProcesVerbal, SaisirElection};
use ent_db::actes_appliques::{ActesAppliques, Rattacher};
use ent_db::seances_instances::{AjouterPoint, CreerSeance, DelaiActe, DeliberationVue, Presence, SeanceDetail, SeanceVue, Voter};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    let up = ent_db::upload::PolitiqueFichiers::depuis_env();
    let corps_fichier = DefaultBodyLimit::max(up.limite_corps_base64(ent_db::upload::UsageFichier::Document));
    Router::new()
        .route("/referents-eleves", get(referents).post(designer_referent))
        .route("/referents-eleves/{id}/retrait", post(retirer_referent))
        .route("/elections-enchainement", get(enchainement))
        .route("/instances-reglages", get(reglage).put(regler))
        .route("/elections-ca/{id}/canal", get(canal).post(deposer_message))
        .route("/elections-ca/{id}/canal/diffusion", post(diffuser_canal))
        .route("/espaces-delegues", get(espaces))
        .route("/espaces-delegues/{id}", post(ecrire_espace))
        .route("/espaces-delegues/messages/{id}", post(decider_message))
        .route("/mes-donnees-electorales", get(mes_donnees))
        .route("/instances-alertes", get(alertes_instances))
        .route("/engagements-a-proposer", get(engagements_a_proposer))
        .route("/elections-ca/{id}/agenda", post(election_agenda))
        .route("/elections-ca/{id}/acces", get(acces_liste))
        .route("/elections-ca/{id}/affichage", get(affichage_liste))
        .route("/elections-ca/{id}/reprise", post(reprendre))
        .route("/elections-ca/{id}/incidents", post(incident))
        .route("/elections-ca/{id}/report", post(reporter))
        .route("/elections-ca/{id}/rappel", post(rappeler))
        .route("/instances/{id}/delegations", get(delegations).post(poser_delegations))
        .route("/instances/tableau", get(tableau))
        .route("/seances/{id}/agenda", post(mettre_a_l_agenda))
        .route("/elections-ca/{id}/materiel", get(materiel).post(envoyer_materiel))
        .route("/elections-ca/{id}/accord", post(accepter))
        .route("/elections-ca/listes/{id}/accord", post(accord))
        .route("/elections-ca/listes/{id}/remplacement", post(remplacer))
        .route("/elections-ca/{id}/plis", post(plis))
        .route("/elections-ca/{id}/depot-resultats", post(depot_resultats))
        .route("/seances/{id}/pieces", post(ajouter_piece).layer(corps_fichier))
        .route("/seances/pieces/{id}/depot", post(fournir_piece).layer(corps_fichier))
        .route("/seances/pieces/{id}/retrait", post(retirer_piece))
        .route("/seances/pieces/{id}/lien", post(lien_piece))
        .route("/seances/{id}/secretaire", post(secretaire))
        .route("/seances/{id}/mouvements", post(mouvement))
        .route("/seances/points/{id}/amendement", post(amender))
        .route("/seances/{id}/pv/diffusion", post(diffuser_pv))
        .route("/elections-ca", get(elections).post(ouvrir))
        .route("/elections-ca/{id}", get(election))
        .route("/elections-ca/{id}/corps", post(calculer_corps))
        .route("/elections-ca/{id}/electeurs", get(electeurs).post(ajouter_electeur))
        .route("/elections-ca/{id}/electeurs/{electeur}/retrait", post(retirer_electeur))
        .route("/elections-ca/{id}/figer", post(figer))
        .route("/elections-ca/{id}/reclamations", post(reclamer))
        .route("/elections-ca/reclamations/{id}/decision", post(decider_reclamation))
        .route("/elections-ca/{id}/listes", post(deposer_liste))
        .route("/elections-ca/listes/{id}/statut", post(statuer_liste))
        .route("/elections-ca/{id}/etape/{etape}", post(etape))
        .route("/elections-ca/{id}/emargement", post(emarger))
        .route("/elections-ca/{id}/saisies/{no}", post(saisir))
        .route("/elections-ca/{id}/calcul", post(calculer))
        .route("/elections-ca/{id}/departage", post(departager))
        .route("/elections-ca/{id}/proclamation", post(proclamer))
        .route("/elections-ca/{id}/pv", get(pv_election))
        .route("/elections-ca/{id}/recours", post(recours))
        .route("/elections-ca/recours/{id}/decision", post(decider_recours))
        .route("/seances", get(seances).post(creer_seance))
        .route("/seances/{id}", get(seance))
        .route("/seances/{id}/points", post(ajouter_point))
        .route("/seances/points/{id}/retrait", post(retirer_point))
        .route("/seances/points/{id}/deport", post(deporter))
        .route("/seances/points/{id}/vote", post(voter))
        .route("/seances/{id}/convocation", post(convoquer))
        .route("/seances/{id}/presences", post(presences))
        .route("/seances/{id}/ouverture", post(ouvrir_seance))
        .route("/seances/{id}/ajournement", post(ajourner))
        .route("/seances/{id}/cloture", post(cloturer))
        .route("/seances/{id}/pv", post(pv_seance))
        .route("/deliberations", get(deliberations))
        .route("/deliberations/publiees", get(publiees))
        .route("/deliberations/organisme", get(deliberations_organisme))
        .route("/deliberations/export", get(deliberations_csv))
        .route("/actes-appliques", get(actes_appliques))
        .route("/actes-appliques/rattachement", post(acte_rattacher))
        .route("/actes-appliques/surveillance", post(acte_surveillance))
        .route("/deliberations/delais", get(delais).post(regler_delai))
        .route("/deliberations/{id}/transmission", post(transmettre))
        .route("/deliberations/{id}/suivi", post(suivre))
        .route("/mes-instances/elections", get(mes_elections))
        .route("/mes-instances/elections/{id}/reclamation", post(ma_reclamation))
        .route("/mes-instances/seances", get(mes_seances))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-store"));
    r
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

fn fait(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|()| StatusCode::NO_CONTENT).map_err(map_db)
}

macro_rules! acteur {
    ($s:expr) => {
        ($s.etablissement_id, $s.user_id, $s.role.as_str())
    };
}

#[derive(Debug, Deserialize)]
struct Filtre {
    instance: Option<Uuid>,
}

async fn elections(State(st): State<AppState>, s: EntSession, Query(f): Query<Filtre>) -> Res<Json<Vec<ElectionVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.elections_liste_for_actor(e, u, r, f.instance).await)
}

async fn ouvrir(State(st): State<AppState>, s: EntSession, Json(c): Json<OuvrirElection>) -> Res<(StatusCode, Json<ElectionVue>)> {
    let (e, u, r) = acteur!(s);
    cree(st.ent.election_ouvrir_for_actor(e, u, r, c).await)
}

async fn election(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ElectionDetail>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_detail_for_actor(e, u, r, id).await)
}

async fn calculer_corps(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ElecteurVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_corps_calculer_for_actor(e, u, r, id).await)
}

async fn electeurs(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ElecteurVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_electeurs_for_actor(e, u, r, id).await)
}

#[derive(Debug, Deserialize)]
struct Personne {
    personne_id: Uuid,
}

async fn ajouter_electeur(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Personne>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_electeur_ajouter_for_actor(e, u, r, id, c.personne_id).await)
}

async fn retirer_electeur(State(st): State<AppState>, s: EntSession, Path((id, electeur)): Path<(Uuid, Uuid)>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_electeur_retirer_for_actor(e, u, r, id, electeur).await)
}

async fn figer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ElectionVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_figer_for_actor(e, u, r, id).await)
}

#[derive(Debug, Deserialize)]
struct Reclamation {
    objet: String,
    personne_id: Option<Uuid>,
}

async fn reclamer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Reclamation>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_reclamer(e, u, r, id, &c.objet, c.personne_id).await)
}

/// Réclamation d'un électeur sur sa propre inscription (web des familles, mobile).
async fn ma_reclamation(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Reclamation>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_reclamer(e, u, r, id, &c.objet, None).await)
}

#[derive(Debug, Deserialize)]
struct Decision {
    acceptee: bool,
    /// Acceptée pour **retirer** la personne de la liste (sinon elle est inscrite si elle manque, ou reste inscrite).
    #[serde(default)]
    retirer: bool,
    motif: Option<String>,
}

async fn decider_reclamation(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Decision>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_reclamation_decider_for_actor(e, u, r, id, c.acceptee, c.retirer, c.motif).await)
}

async fn deposer_liste(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<DeposerListe>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_liste_deposer_for_actor(e, u, r, id, c).await)
}

#[derive(Debug, Deserialize)]
struct Statut {
    etat: String,
    motif: Option<String>,
}

async fn statuer_liste(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Statut>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_liste_statuer_for_actor(e, u, r, id, &c.etat, c.motif).await)
}

async fn etape(State(st): State<AppState>, s: EntSession, Path((id, etape)): Path<(Uuid, String)>) -> Res<Json<ElectionVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_etape_for_actor(e, u, r, id, &etape).await)
}

#[derive(Debug, Deserialize)]
struct Emargement {
    electeur_id: Uuid,
    modalite: String,
}

async fn emarger(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Emargement>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_emarger_for_actor(e, u, r, id, c.electeur_id, &c.modalite).await)
}

async fn saisir(State(st): State<AppState>, s: EntSession, Path((id, no)): Path<(Uuid, i16)>, Json(c): Json<SaisirElection>) -> Res<Json<ElectionVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_saisir_for_actor(e, u, r, id, no, c).await)
}

async fn calculer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ElectionDetail>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_calculer_for_actor(e, u, r, id).await)
}

async fn departager(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Departager>) -> Res<Json<ElectionDetail>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_departager_for_actor(e, u, r, id, c).await)
}

async fn proclamer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ElectionDetail>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_proclamer_for_actor(e, u, r, id).await)
}

async fn pv_election(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ProcesVerbal>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_pv_for_actor(e, u, r, id).await)
}

#[derive(Debug, Deserialize)]
struct Recours {
    depose_par: String,
    objet: String,
    depose_le: NaiveDate,
}

async fn recours(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Recours>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_recours_enregistrer_for_actor(e, u, r, id, &c.depose_par, &c.objet, c.depose_le).await)
}

#[derive(Debug, Deserialize)]
struct SuiteRecours {
    annulation: bool,
}

async fn decider_recours(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<SuiteRecours>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_recours_decider_for_actor(e, u, r, id, c.annulation).await)
}

async fn seances(State(st): State<AppState>, s: EntSession, Query(f): Query<Filtre>) -> Res<Json<Vec<SeanceVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seances_liste_for_actor(e, u, r, f.instance).await)
}

async fn creer_seance(State(st): State<AppState>, s: EntSession, Json(c): Json<CreerSeance>) -> Res<(StatusCode, Json<SeanceVue>)> {
    let (e, u, r) = acteur!(s);
    cree(st.ent.seance_creer_for_actor(e, u, r, c).await)
}

async fn seance(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<SeanceDetail>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_detail_for_actor(e, u, r, id).await)
}

async fn actes_appliques(State(st): State<AppState>, s: EntSession) -> Res<Json<ActesAppliques>> {
    json(st.ent.actes_appliques_for_actor(s.etablissement_id, s.user_id, &s.role).await)
}

async fn acte_rattacher(State(st): State<AppState>, s: EntSession, Json(c): Json<Rattacher>) -> Res<StatusCode> {
    st.ent.acte_rattacher_for_actor(s.etablissement_id, s.user_id, &s.role, c).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(serde::Deserialize)]
struct ReglerSurveillance {
    objet_type: String,
    surveiller: bool,
}

async fn acte_surveillance(State(st): State<AppState>, s: EntSession, Json(c): Json<ReglerSurveillance>) -> Res<StatusCode> {
    st.ent.actes_surveillance_regler_for_actor(s.etablissement_id, s.user_id, &s.role, &c.objet_type, c.surveiller).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn ajouter_point(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<AjouterPoint>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_point_ajouter_for_actor(e, u, r, id, c).await)
}

async fn retirer_point(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_point_retirer_for_actor(e, u, r, id).await)
}

#[derive(Debug, Deserialize)]
struct Deport {
    mandat_id: Uuid,
    motif: String,
}

async fn deporter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Deport>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_deport_for_actor(e, u, r, id, c.mandat_id, &c.motif).await)
}

async fn voter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Voter>) -> Res<Json<Option<DeliberationVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_voter_for_actor(e, u, r, id, c).await)
}

#[derive(Debug, Serialize)]
struct Prevenus {
    prevenus: u32,
}

async fn convoquer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Prevenus>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_convoquer_for_actor(e, u, r, id).await.map(|prevenus| Prevenus { prevenus }))
}

#[derive(Debug, Deserialize)]
struct Presences {
    presences: Vec<Presence>,
}

async fn presences(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Presences>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_presences_for_actor(e, u, r, id, c.presences).await)
}

async fn ouvrir_seance(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<SeanceVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_ouvrir_for_actor(e, u, r, id).await)
}

async fn ajourner(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<SeanceVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_fin_for_actor(e, u, r, id, true).await)
}

async fn cloturer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<SeanceVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_fin_for_actor(e, u, r, id, false).await)
}

#[derive(Debug, Deserialize)]
struct Texte {
    texte: Option<String>,
}

#[derive(Debug, Serialize)]
struct Pv {
    texte: String,
}

async fn pv_seance(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Texte>) -> Res<Json<Pv>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_pv_for_actor(e, u, r, id, c.texte).await.map(|texte| Pv { texte }))
}

fn decoder(b64: &str) -> Res<Vec<u8>> {
    base64::engine::general_purpose::STANDARD.decode(b64.trim()).map_err(|_| (StatusCode::BAD_REQUEST, "contenu_base64 invalide".to_string()))
}

#[derive(Debug, Deserialize)]
struct NouvellePiece {
    intitule: String,
    #[serde(default)]
    nominative: bool,
    /// Absent : la pièce est seulement annoncée et la convocation l'attendra.
    contenu_base64: Option<String>,
    nom_fichier: Option<String>,
}

#[derive(Debug, Serialize)]
struct PieceCreee {
    id: Uuid,
}

async fn ajouter_piece(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<NouvellePiece>) -> Res<(StatusCode, Json<PieceCreee>)> {
    let (e, u, r) = acteur!(s);
    let fichier = c.contenu_base64.as_deref().map(decoder).transpose()?.map(|o| (c.nom_fichier.clone().unwrap_or_else(|| "piece".into()), o));
    cree(st.ent.seance_piece_ajouter_for_actor(e, u, r, id, &c.intitule, c.nominative, fichier).await.map(|id| PieceCreee { id }))
}

#[derive(Debug, Deserialize)]
struct Fichier {
    contenu_base64: String,
    nom_fichier: String,
}

async fn fournir_piece(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Fichier>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    let octets = decoder(&c.contenu_base64)?;
    fait(st.ent.seance_piece_fournir_for_actor(e, u, r, id, &c.nom_fichier, octets).await)
}

async fn retirer_piece(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_piece_retirer_for_actor(e, u, r, id).await)
}

#[derive(Debug, Serialize)]
struct Lien {
    url: String,
    expires_at: i64,
}

async fn lien_piece(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Lien>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_piece_lien_for_actor(e, u, r, id).await.map(|l| Lien { url: l.url, expires_at: l.expires_at }))
}

#[derive(Debug, Deserialize)]
struct Secretaire {
    mandat_id: Option<Uuid>,
}

async fn secretaire(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Secretaire>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_secretaire_for_actor(e, u, r, id, c.mandat_id).await)
}

#[derive(Debug, Deserialize)]
struct Mouvement {
    mandat_id: Uuid,
    depart: bool,
}

async fn mouvement(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Mouvement>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_mouvement_for_actor(e, u, r, id, c.mandat_id, c.depart).await)
}

async fn amender(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Texte>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_point_amender_for_actor(e, u, r, id, c.texte.as_deref().unwrap_or_default()).await)
}

#[derive(Debug, Deserialize)]
struct Incident {
    texte: String,
}

async fn incident(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Incident>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_incident_for_actor(e, u, r, id, &c.texte).await)
}

#[derive(Debug, Deserialize)]
struct Report {
    date_scrutin: NaiveDate,
    motif: String,
}

async fn reporter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Report>) -> Res<Json<Diffusion>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_reporter_for_actor(e, u, r, id, c.date_scrutin, &c.motif).await.map(|prevenus| Diffusion { prevenus }))
}

async fn rappeler(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Diffusion>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_rappeler_for_actor(e, u, r, id).await.map(|prevenus| Diffusion { prevenus }))
}

async fn delegations(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Delegations>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.instance_delegations_for_actor(e, u, r, id).await)
}

#[derive(Debug, Deserialize)]
struct PoserDelegations {
    objets: Vec<String>,
    votee_le: NaiveDate,
    #[serde(default)]
    libres: bool,
}

async fn poser_delegations(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<PoserDelegations>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.instance_delegations_poser_for_actor(e, u, r, id, &c.objets, c.votee_le, c.libres).await)
}

#[derive(Debug, Deserialize)]
struct FiltreAnnee {
    annee: Uuid,
}

async fn tableau(State(st): State<AppState>, s: EntSession, Query(f): Query<FiltreAnnee>) -> Res<Json<Vec<LigneTableauInstance>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.instances_tableau_for_actor(e, u, r, f.annee).await)
}

async fn mettre_a_l_agenda(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.seance_agenda_for_actor(e, u, r, id).await.map(|_| ()))
}

#[derive(Debug, Serialize)]
struct Diffusion {
    prevenus: u32,
}

async fn materiel(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<MaterielVote>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_materiel_for_actor(e, u, r, id).await)
}

async fn envoyer_materiel(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Diffusion>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_materiel_envoyer_for_actor(e, u, r, id).await.map(|prevenus| Diffusion { prevenus }))
}

async fn accepter(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    fait(st.ent.election_accepter(s.etablissement_id, s.user_id, id).await)
}

#[derive(Debug, Deserialize)]
struct Accord {
    personne_id: Uuid,
}

async fn accord(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Accord>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_accord_for_actor(e, u, r, id, c.personne_id).await)
}

#[derive(Debug, Deserialize)]
struct Remplacement {
    sortant: Uuid,
    entrant: Uuid,
}

async fn remplacer(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Remplacement>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_remplacer_for_actor(e, u, r, id, c.sortant, c.entrant).await)
}

#[derive(Debug, Deserialize)]
struct Plis {
    classe: String,
}

async fn plis(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Plis>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_plis_for_actor(e, u, r, id, &c.classe).await)
}

#[derive(Debug, Deserialize)]
struct DepotResultats {
    date: NaiveDate,
}

async fn depot_resultats(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<DepotResultats>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.election_depot_resultats_for_actor(e, u, r, id, c.date).await)
}

async fn diffuser_pv(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Diffusion>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.seance_pv_diffuser_for_actor(e, u, r, id).await.map(|prevenus| Diffusion { prevenus }))
}

async fn deliberations(State(st): State<AppState>, s: EntSession, Query(f): Query<Filtre>) -> Res<Json<Vec<DeliberationVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.deliberations_for_actor(e, u, r, f.instance).await)
}

async fn deliberations_organisme(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DeliberationVue>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.deliberations_organisme_for_actor(e, u, r).await)
}

async fn referents(State(st): State<AppState>, s: EntSession) -> Res<Json<ent_db::delegues_libres::Referents>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.referents_for_actor(e, u, r).await)
}

#[derive(serde::Deserialize)]
struct DesignerReferent {
    nature: String,
    eleve_id: Uuid,
}

async fn designer_referent(State(st): State<AppState>, s: EntSession, Json(b): Json<DesignerReferent>) -> Res<StatusCode> {
    st.ent.referent_designer_for_actor(s.etablissement_id, s.user_id, &s.role, &b.nature, b.eleve_id).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn retirer_referent(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.referent_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn enchainement(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::delegues_libres::EtapeElection>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.elections_enchainement_for_actor(e, u, r).await)
}

async fn alertes_instances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<String>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.instances_alertes_for_actor(e, u, r).await)
}

async fn engagements_a_proposer(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::vie_lyceenne_suivi::EngagementPropose>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.engagements_a_proposer_for_actor(e, u, r).await)
}

async fn election_agenda(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<u32>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_agenda_for_actor(e, u, r, id).await)
}

async fn mes_donnees(State(st): State<AppState>, s: EntSession) -> Res<axum::response::Response> {
    use axum::response::IntoResponse;
    let texte = st.ent.mes_donnees_electorales(s.etablissement_id, s.user_id).await.map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "private, no-store"),
        ],
        texte,
    )
        .into_response())
}

async fn reglage(State(st): State<AppState>, s: EntSession) -> Res<Json<ent_db::campagne_espace::ReglageInstances>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.instance_reglage_for_actor(e, u, r).await)
}

async fn regler(State(st): State<AppState>, s: EntSession, Json(b): Json<ent_db::campagne_espace::ReglageInstances>) -> Res<StatusCode> {
    st.ent.instance_reglage_regler_for_actor(s.etablissement_id, s.user_id, &s.role, b).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn canal(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::campagne_espace::Canal>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_canal_for_actor(e, u, r, id).await)
}

#[derive(serde::Deserialize)]
struct MessageCanal {
    liste_id: Uuid,
    texte: String,
}

async fn deposer_message(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<MessageCanal>) -> Res<StatusCode> {
    st.ent.election_message_deposer_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.liste_id, &b.texte).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn diffuser_canal(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    st.ent.election_canal_diffuser_for_actor(s.etablissement_id, s.user_id, &s.role, id).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn espaces(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<ent_db::campagne_espace::EspaceClasse>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.espaces_delegues_for_actor(e, u, r).await)
}

#[derive(serde::Deserialize)]
struct MessageEspace {
    texte: String,
}

async fn ecrire_espace(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<MessageEspace>) -> Res<StatusCode> {
    st.ent.espace_delegues_ecrire_for_actor(s.etablissement_id, s.user_id, &s.role, id, &b.texte).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

#[derive(serde::Deserialize)]
struct DecisionMessage {
    valider: bool,
}

async fn decider_message(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(b): Json<DecisionMessage>) -> Res<StatusCode> {
    st.ent.espace_delegues_decider_for_actor(s.etablissement_id, s.user_id, &s.role, id, b.valider).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn acces_liste(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<Vec<ent_db::elections_listes::AccesListe>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_acces_for_actor(e, u, r, id).await)
}

async fn affichage_liste(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<axum::response::Response> {
    use axum::response::IntoResponse;
    let (e, u, r) = acteur!(s);
    let texte = st.ent.election_affichage_for_actor(e, u, r, id).await.map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (axum::http::header::CACHE_CONTROL, "private, no-store"),
        ],
        texte,
    )
        .into_response())
}

async fn reprendre(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::elections_ca::ElectionVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.election_reprendre_for_actor(e, u, r, id).await)
}

/// IVD-210 : le registre des actes en tableau. Le texte d'un acte nominatif n'est jamais exporté (R-IVD22).
async fn deliberations_csv(State(st): State<AppState>, s: EntSession, Query(f): Query<Filtre>) -> Res<axum::response::Response> {
    use axum::response::IntoResponse;
    let (e, u, r) = acteur!(s);
    let actes = st.ent.deliberations_for_actor(e, u, r, f.instance).await.map_err(map_db)?;
    let mut csv = String::from("\u{feff}Référence;Instance;Intitulé;Portée;État;Transmis le;Accusé;Exécutoire le;Publié le;Texte\r\n");
    let jour = |d: Option<chrono::NaiveDate>| d.map(|d| d.to_string()).unwrap_or_default();
    for a in &actes {
        let texte = if a.nominative { "(acte nominatif)".to_string() } else { a.texte.clone() };
        let cellules = [
            a.reference.clone(),
            a.instance_libelle.clone(),
            a.intitule.clone(),
            a.portee.clone(),
            a.etat.clone(),
            jour(a.transmise_le),
            a.accuse_ref.clone().unwrap_or_default(),
            jour(a.executoire_le),
            jour(a.publiee_le),
            texte,
        ];
        let ligne: Vec<String> = cellules.iter().map(|v| domain_eleve::csv_travail::cellule_csv(v)).collect();
        csv.push_str(&ligne.join(";"));
        csv.push_str("\r\n");
    }
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (axum::http::header::CONTENT_DISPOSITION, "attachment; filename=\"registre-des-actes.csv\""),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    )
        .into_response())
}

async fn publiees(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DeliberationVue>>> {
    json(st.ent.deliberations_publiees(s.etablissement_id).await)
}

async fn delais(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<DelaiActe>>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.actes_delais_for_actor(e, u, r).await)
}

#[derive(Debug, Deserialize)]
struct Delai {
    objet_type: String,
    delai_jours: i64,
}

async fn regler_delai(State(st): State<AppState>, s: EntSession, Json(c): Json<Delai>) -> Res<StatusCode> {
    let (e, u, r) = acteur!(s);
    fait(st.ent.actes_delai_regler_for_actor(e, u, r, &c.objet_type, c.delai_jours).await)
}

#[derive(Debug, Deserialize)]
struct Transmission {
    transmise_le: NaiveDate,
    accuse_ref: Option<String>,
}

async fn transmettre(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Transmission>) -> Res<Json<DeliberationVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.deliberation_transmettre_for_actor(e, u, r, id, c.transmise_le, c.accuse_ref).await)
}

#[derive(Debug, Deserialize)]
struct Suivi {
    etat: Option<String>,
    observation: Option<String>,
    #[serde(default)]
    publier: bool,
}

async fn suivre(State(st): State<AppState>, s: EntSession, Path(id): Path<Uuid>, Json(c): Json<Suivi>) -> Res<Json<DeliberationVue>> {
    let (e, u, r) = acteur!(s);
    json(st.ent.deliberation_suivre_for_actor(e, u, r, id, c.etat, c.observation, c.publier).await)
}

async fn mes_elections(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<MonElection>>> {
    json(st.ent.mes_elections_for_actor(s.etablissement_id, s.user_id).await)
}

async fn mes_seances(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<SeanceDetail>>> {
    json(st.ent.mes_seances_for_actor(s.etablissement_id, s.user_id).await)
}
