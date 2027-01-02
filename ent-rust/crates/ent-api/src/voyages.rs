//! Routes `/voyages/*` du socle 42, lots V0a (sorties) et V0b (budget, prix annoncé, PDF, rappels,
//! synthèse APEL) : sorties et voyages scolaires collectifs.
//!
//! Aucune règle ici (R-SV1) : droits (`voyages.*` et droits du porteur), états, préconditions,
//! version, cloisonnement (l'établissement vient de la session, jamais du corps), journal et
//! événements sont dans `ent-db` (`voyages.rs`, `voyages_repo.rs`). Le navigateur n'envoie jamais un
//! dossier entier : chaque transition est une **commande** (`/voyages/{id}/commandes/{commande}`).

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use ent_db::voyages::Commande;
use ent_db::voyages::PointAudit;
use ent_db::voyages_budget_repo::{
    BudgetVue, DocumentVue, LigneSaisie, ParamsBudget, SyntheseApel,
};
use ent_db::voyages_rappels::RappelVue;
use ent_db::voyages_repo::{
    CandidatsClasse, Circulaire, EncadrantVue, EtapeSaisie, EtapeVue, FiltreVoyages, JournalVue,
    ParamsCommande, ParticipantVue, ResultatAjout, ResultatSeance, ResultatSerie, SerieSaisie,
    SortieDetail, SortieLigne, SortieResume, SortieSaisie, TableauDirection, VoyageFamille,
};
use ent_types::voyages::ParticipantsAcceptesDto;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/voyages", get(liste).post(creer))
        .route("/voyages/series", post(serie_creer))
        .route("/voyages/series/{serie_id}/valider", post(serie_valider))
        .route("/voyages/tableau", get(tableau))
        .route("/voyages/famille", get(famille))
        .route("/voyages/famille/{id}", get(famille_detail))
        .route("/voyages/{id}", get(detail).put(modifier))
        .route("/voyages/{id}/commandes/{commande}", post(commande))
        .route("/voyages/{id}/porteur", put(porteur))
        .route("/voyages/{id}/programme", put(programme))
        .route("/voyages/{id}/audit", get(audit))
        .route("/voyages/{id}/journal", get(journal))
        .route("/voyages/{id}/candidats", get(candidats))
        .route(
            "/voyages/{id}/participants",
            get(participants).post(participants_ajouter),
        )
        .route("/voyages/{id}/participants.csv", get(participants_csv))
        .route("/voyages/{id}/participants/accepter", post(participants_accepter))
        .route(
            "/voyages/{id}/participants/{pid}/desistement",
            post(desistement),
        )
        .route("/voyages/{id}/participants/{pid}/retrait", post(retrait))
        // Lot V7a : répercussions du cœur sur la sortie (liste, décision d'une tâche « garder ou retirer »).
        .route("/voyages/{id}/repercussions", get(repercussions))
        .route(
            "/voyages/{id}/repercussions/{rid}/decision",
            post(repercussion_decider),
        )
        // Lot V10a : programmation annuelle (projets, décision, rattachement à la sortie) et indicateurs de pilotage.
        .route("/voyages-programmation", get(programmation_lister).post(programmation_proposer))
        .route("/voyages-programmation/{pid}", post(programmation_modifier))
        .route("/voyages-programmation/{pid}/decision", post(programmation_decider))
        .route("/voyages-programmation/{pid}/retrait", post(programmation_retirer))
        .route("/voyages-programmation/{pid}/sortie", post(programmation_relier))
        .route("/voyages-indicateurs", get(indicateurs))
        // Lot V3a : appel de départ (prête → en cours) et constat du retour par lots (→ rentrée quand chacun est remis).
        .route("/voyages/{id}/deliberation", get(deliberation).post(deliberation_enregistrer))
        .route("/voyages/{id}/ariane", get(ariane).post(ariane_declarer))
        .route("/voyages/{id}/ariane/retrait", post(ariane_retirer))
        // Lot V8-b : honorabilité des accompagnateurs non EN (FIJAIS) ; direction (`voyages.valider`), accord et état civil aussi pour le porteur.
        .route("/voyages-fijais/reglage", get(fijais_reglage).put(fijais_regler))
        .route("/voyages/{id}/fijais", get(fijais))
        .route("/voyages/{id}/fijais/liste-dsden", get(fijais_liste_dsden))
        .route("/voyages/{id}/fijais/transmise", post(fijais_transmise))
        .route("/voyages/{id}/fijais/avis-recu", post(fijais_avis_recu))
        .route("/voyages/{id}/fijais/derogation", post(fijais_deroger))
        .route("/voyages/{id}/fijais/{pid}/suivi", post(fijais_suivre))
        .route("/voyages/{id}/fijais/{pid}/accord", post(fijais_accord))
        .route("/voyages/{id}/fijais/{pid}/accord/retrait", post(fijais_retirer_accord))
        .route("/voyages/{id}/fijais/{pid}/exemption", post(fijais_exempter))
        .route("/voyages/{id}/appel-depart", post(appel_depart))
        .route("/voyages/{id}/retour", post(retour))
        .route("/voyages/{id}/participants/{pid}/personnes-autorisees", get(personnes_autorisees))
        // Lot V6a : appels d'étape, saisis hors ligne puis synchronisés par lots (clé d'appareil, heure du geste).
        .route("/voyages/{id}/appels-etape", get(appels_etape_lister).post(appels_etape_synchroniser))
        // Lot V5a : événements de terrain (points de situation, retard, incidents), alerte « non remis », réunion des parents.
        .route("/voyages/{id}/terrain", get(terrain_lister).post(terrain_declarer))
        .route("/voyages/{id}/terrain/{terrain_id}/avis", post(terrain_avis))
        .route("/voyages/{id}/alerte-remise", get(alerte_remise))
        .route("/voyages/{id}/reunion", get(reunion).post(reunion_planifier))
        // Lot V11a : bilan (pédagogique, coût réel, décision du solde) et clôture.
        .route("/voyages/{id}/factures", get(factures).post(facture_rattacher))
        .route("/voyages/{id}/factures/{facture}", axum::routing::delete(facture_retirer))
        .route("/voyages/natures", axum::routing::put(natures_regler))
        .route("/voyages/{id}/nature", get(nature_demande).put(nature_choisir))
        .route("/voyages/{id}/dossier-comptable", post(dossier_comptable))
        .route("/voyages/{id}/factures/{facture}/reclassement", post(facture_reclasser))
        .route("/voyages/{id}/bilan", get(bilan))
        .route("/voyages/{id}/bilan/pedagogique", post(bilan_pedagogique))
        .route("/voyages/{id}/bilan/cout-reel", post(bilan_cout_reel))
        .route("/voyages/{id}/bilan/decision", post(bilan_decision))
        .route("/voyages/{id}/cloture", post(cloture))
        // Lot V15a : conservation et purge (direction).
        .route("/voyages-conservation", get(conservation_regles))
        .route("/voyages-conservation/echeances", get(conservation_echeances))
        .route("/voyages-conservation/purges", get(conservation_purges))
        .route("/voyages-conservation/{categorie}", put(conservation_regler))
        .route("/voyages-conservation/{categorie}/purge", post(conservation_purger))
        .route("/voyages/{id}/encadrants", post(encadrant_ajouter))
        .route("/voyages/{id}/encadrants/{eid}", delete(encadrant_retirer))
        .route("/voyages/{id}/circulaire", post(circulaire))
        // Lot V0b : budget versionné en centimes, prix annoncé figé, PDF, rappels, synthèse APEL.
        .route("/voyages/{id}/budget", get(budget))
        .route("/voyages/{id}/budget/versions", post(budget_version_creer))
        .route(
            "/voyages/{id}/budget/versions/{numero}",
            put(budget_parametrer).delete(budget_version_abandonner),
        )
        .route(
            "/voyages/{id}/budget/versions/{numero}/lignes",
            post(budget_ligne_ajouter),
        )
        .route(
            "/voyages/{id}/budget/versions/{numero}/lignes/{lid}",
            put(budget_ligne_modifier).delete(budget_ligne_supprimer),
        )
        .route(
            "/voyages/{id}/budget/versions/{numero}/valider-revision",
            post(budget_valider_revision),
        )
        .route("/voyages/{id}/prix/hausse", post(prix_hausser))
        .route("/voyages/{id}/budget/pdf", post(budget_pdf))
        .route("/voyages/{id}/circulaire/pdf", post(circulaire_pdf))
        .route("/voyages/{id}/documents", get(documents))
        .route("/voyages/{id}/documents/{doc}", get(document))
        .route("/voyages/{id}/rappels", get(rappels))
        .route("/voyages/{id}/impact-cours", get(impact_cours))
        .route(
            "/voyages/{id}/chambres",
            get(chambres).put(chambres_enregistrer),
        )
        .route("/voyages/{id}/chambres.csv", get(chambres_csv))
        .route("/voyages/rappels/traiter", post(rappels_traiter))
        .route("/voyages/apel", get(apel))
        .route("/voyages/apel.csv", get(apel_csv))
        .route("/voyages/recap-communes", get(recap_communes))
        .route("/voyages/recap-communes.csv", get(recap_communes_csv))
        .merge(crate::voyages_equipe::routes())
}

async fn liste(
    State(s): State<AppState>,
    session: EntSession,
    Query(f): Query<FiltreVoyages>,
) -> Res<Json<Vec<SortieResume>>> {
    Ok(Json(
        s.ent
            .voyages_liste(&acteur(&session), f)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SortieSaisie>,
) -> Res<(StatusCode, Json<SortieLigne>)> {
    let v = s
        .ent
        .voyage_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn serie_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<SerieSaisie>,
) -> Res<(StatusCode, Json<ResultatSerie>)> {
    let v = s
        .ent
        .voyage_serie_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn serie_valider(
    State(s): State<AppState>,
    session: EntSession,
    Path(serie_id): Path<Uuid>,
) -> Res<Json<Vec<ResultatSeance>>> {
    Ok(Json(
        s.ent
            .voyage_serie_valider(&acteur(&session), serie_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn tableau(State(s): State<AppState>, session: EntSession) -> Res<Json<TableauDirection>> {
    Ok(Json(
        s.ent
            .voyages_tableau(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn famille(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<VoyageFamille>>> {
    Ok(Json(
        s.ent
            .voyages_famille(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn famille_detail(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::voyages_repo::VoyageFamilleDetail>> {
    Ok(Json(
        s.ent
            .voyage_famille_detail(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn detail(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SortieDetail>> {
    Ok(Json(
        s.ent
            .voyage_detail(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ModifBody {
    /// Version lue : refusée si le dossier a changé depuis (verrou optimiste).
    version: i32,
    #[serde(flatten)]
    saisie: SortieSaisie,
}

async fn modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifBody>,
) -> Res<Json<SortieLigne>> {
    Ok(Json(
        s.ent
            .voyage_modifier(&acteur(&session), id, b.version, b.saisie)
            .await
            .map_err(map_db)?,
    ))
}

fn commande_de(code: &str) -> Option<Commande> {
    Some(match code {
        "soumettre" => Commande::Soumettre,
        "valider-pedagogie" => Commande::ValiderPedagogie,
        "demander-modifications" => Commande::DemanderModifications,
        "annuler-demande" => Commande::AnnulerDemande,
        "renvoyer" => Commande::Renvoyer,
        "refuser" => Commande::Refuser,
        "demander-signature" => Commande::DemanderSignature,
        "signer-devis" => Commande::SignerDevis,
        "passer-finances" => Commande::PasserAuxFinances,
        "valider-budget" => Commande::ValiderBudget,
        "autoriser" => Commande::Autoriser,
        "confirmer-liste" => Commande::ConfirmerListe,
        "rouvrir" => Commande::Rouvrir,
        "annuler" => Commande::Annuler,
        "requalifier" => Commande::Requalifier,
        _ => return None,
    })
}

async fn commande(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, cmd)): Path<(Uuid, String)>,
    body: Option<Json<ParamsCommande>>,
) -> Res<Json<SortieLigne>> {
    let cmd = commande_de(&cmd).ok_or((StatusCode::NOT_FOUND, "commande inconnue".to_string()))?;
    let p = body.map(|Json(p)| p).unwrap_or_default();
    Ok(Json(
        s.ent
            .voyage_commande(&acteur(&session), id, cmd, p)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct PorteurBody {
    /// Agent du personnel (annuaire du socle 6).
    agent_id: Uuid,
}

async fn porteur(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PorteurBody>,
) -> Res<Json<SortieLigne>> {
    Ok(Json(
        s.ent
            .voyage_changer_porteur(&acteur(&session), id, b.agent_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn programme(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Vec<EtapeSaisie>>,
) -> Res<Json<Vec<EtapeVue>>> {
    Ok(Json(
        s.ent
            .voyage_etapes_remplacer(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn audit(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PointAudit>>> {
    Ok(Json(
        s.ent
            .voyage_audit(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn journal(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<JournalVue>>> {
    Ok(Json(
        s.ent
            .voyage_journal(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct CandidatsQuery {
    #[serde(default)]
    classe_id: Option<Uuid>,
}

async fn candidats(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<CandidatsQuery>,
) -> Res<Json<Vec<CandidatsClasse>>> {
    Ok(Json(
        s.ent
            .voyage_candidats(&acteur(&session), id, q.classe_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn participants(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ParticipantVue>>> {
    Ok(Json(
        s.ent
            .voyage_participants(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AjoutBody {
    eleve_ids: Vec<Uuid>,
}

async fn participants_ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<AjoutBody>,
) -> Res<Json<ResultatAjout>> {
    Ok(Json(
        s.ent
            .voyage_participants_ajouter(&acteur(&session), id, b.eleve_ids)
            .await
            .map_err(map_db)?,
    ))
}

/// La direction accepte les élèves et les classes ajoutés par le porteur (leur santé s'ouvre à l'encadrement).
async fn participants_accepter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ParticipantsAcceptesDto>> {
    let acceptes = s
        .ent
        .voyage_participants_accepter(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(ParticipantsAcceptesDto { acceptes }))
}

async fn participants_csv(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let csv = s
        .ent
        .voyage_participants_csv(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"participants.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}

#[derive(Debug, Deserialize)]
struct MotifBody {
    motif_code: String,
    #[serde(default)]
    motif_texte: Option<String>,
}

async fn desistement(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<MotifBody>,
) -> Res<StatusCode> {
    s.ent
        .voyage_participant_desister(
            &acteur(&session),
            id,
            pid,
            &b.motif_code,
            b.motif_texte.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn retrait(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<MotifBody>,
) -> Res<StatusCode> {
    s.ent
        .voyage_participant_retirer(
            &acteur(&session),
            id,
            pid,
            &b.motif_code,
            b.motif_texte.as_deref(),
        )
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn repercussions(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::voyages_repercussions::RepercussionVue>>> {
    Ok(Json(
        s.ent
            .voyage_repercussions(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct DecisionBody {
    /// `garder`, `retirer` ou `ecarter`.
    decision: String,
}

async fn repercussion_decider(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, rid)): Path<(Uuid, Uuid)>,
    Json(b): Json<DecisionBody>,
) -> Res<StatusCode> {
    s.ent
        .voyage_repercussion_decider(&acteur(&session), id, rid, &b.decision)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn programmation_lister(
    State(s): State<AppState>,
    session: EntSession,
    axum::extract::Query(q): axum::extract::Query<AnneeQuery>,
) -> Res<Json<ent_db::voyages_programmation::ProgrammationListe>> {
    Ok(Json(
        s.ent.voyage_programmation_lister(&acteur(&session), q.annee_id).await.map_err(map_db)?,
    ))
}

async fn programmation_proposer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ent_db::voyages_programmation::ProgrammationSaisie>,
) -> Res<(StatusCode, Json<ent_db::voyages_programmation::ProgrammationVue>)> {
    let v = s.ent.voyage_programmation_proposer(&acteur(&session), b).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

#[derive(Debug, Deserialize)]
struct ProgrammationModifBody {
    version: i32,
    #[serde(flatten)]
    saisie: ent_db::voyages_programmation::ProgrammationSaisie,
}

async fn programmation_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
    Json(b): Json<ProgrammationModifBody>,
) -> Res<Json<ent_db::voyages_programmation::ProgrammationVue>> {
    Ok(Json(
        s.ent
            .voyage_programmation_modifier(&acteur(&session), pid, b.version, b.saisie)
            .await
            .map_err(map_db)?,
    ))
}

async fn programmation_decider(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
    Json(b): Json<ent_db::voyages_programmation::DecisionProgrammation>,
) -> Res<Json<ent_db::voyages_programmation::ProgrammationVue>> {
    Ok(Json(s.ent.voyage_programmation_decider(&acteur(&session), pid, b).await.map_err(map_db)?))
}

async fn programmation_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
) -> Res<Json<ent_db::voyages_programmation::ProgrammationVue>> {
    Ok(Json(s.ent.voyage_programmation_retirer(&acteur(&session), pid).await.map_err(map_db)?))
}

#[derive(Debug, Deserialize)]
struct RelierBody {
    sortie_id: Uuid,
}

async fn programmation_relier(
    State(s): State<AppState>,
    session: EntSession,
    Path(pid): Path<Uuid>,
    Json(b): Json<RelierBody>,
) -> Res<Json<ent_db::voyages_programmation::ProgrammationVue>> {
    Ok(Json(
        s.ent.voyage_programmation_relier(&acteur(&session), pid, b.sortie_id).await.map_err(map_db)?,
    ))
}

async fn indicateurs(
    State(s): State<AppState>,
    session: EntSession,
    axum::extract::Query(q): axum::extract::Query<AnneeQuery>,
) -> Res<Json<ent_db::voyages_programmation::Indicateurs>> {
    Ok(Json(s.ent.voyage_indicateurs(&acteur(&session), q.annee_id).await.map_err(map_db)?))
}

async fn deliberation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::voyages_deliberation::DeliberationEtat>> {
    Ok(Json(s.ent.voyage_deliberation(&acteur(&session), id).await.map_err(map_db)?))
}

async fn deliberation_enregistrer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_deliberation::DeliberationSaisie>,
) -> Res<(StatusCode, Json<ent_db::voyages_deliberation::DeliberationEtat>)> {
    let v = s.ent.voyage_deliberation_enregistrer(&acteur(&session), id, b).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn ariane(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::voyages_ariane::ArianeEtat>> {
    Ok(Json(s.ent.voyage_ariane(&acteur(&session), id).await.map_err(map_db)?))
}

async fn ariane_declarer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_ariane::ArianeSaisie>,
) -> Res<(StatusCode, Json<ent_db::voyages_ariane::ArianeEtat>)> {
    let v = s.ent.voyage_ariane_declarer(&acteur(&session), id, b).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn ariane_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_ariane::ArianeRetrait>,
) -> Res<Json<ent_db::voyages_ariane::ArianeEtat>> {
    Ok(Json(s.ent.voyage_ariane_retirer(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn fijais_reglage(State(s): State<AppState>, session: EntSession) -> Res<Json<ent_db::voyages_fijais::ReglageVue>> {
    Ok(Json(s.ent.voyage_fijais_reglage(&acteur(&session)).await.map_err(map_db)?))
}

async fn fijais_regler(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ent_db::voyages_fijais::ReglageSaisie>,
) -> Res<Json<ent_db::voyages_fijais::ReglageVue>> {
    Ok(Json(s.ent.voyage_fijais_regler(&acteur(&session), b).await.map_err(map_db)?))
}

async fn fijais(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais(&acteur(&session), id).await.map_err(map_db)?))
}

async fn fijais_liste_dsden(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::voyages_fijais::ListeDsden>> {
    Ok(Json(s.ent.voyage_fijais_liste_dsden(&acteur(&session), id).await.map_err(map_db)?))
}

async fn fijais_transmise(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_fijais::GesteSaisie>,
) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais_transmise(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn fijais_avis_recu(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_fijais::GesteSaisie>,
) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais_avis_recu(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn fijais_deroger(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_fijais::DerogationSaisie>,
) -> Res<(StatusCode, Json<ent_db::voyages_fijais::FijaisEtat>)> {
    let v = s.ent.voyage_fijais_deroger(&acteur(&session), id, b).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn fijais_suivre(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais_suivre(&acteur(&session), id, pid).await.map_err(map_db)?))
}

async fn fijais_accord(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<ent_db::voyages_fijais::AccordSaisie>,
) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais_accord(&acteur(&session), id, pid, b).await.map_err(map_db)?))
}

async fn fijais_retirer_accord(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais_retirer_accord(&acteur(&session), id, pid).await.map_err(map_db)?))
}

async fn fijais_exempter(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
    Json(b): Json<ent_db::voyages_fijais::ExemptionSaisie>,
) -> Res<Json<ent_db::voyages_fijais::FijaisEtat>> {
    Ok(Json(s.ent.voyage_fijais_exempter(&acteur(&session), id, pid, b).await.map_err(map_db)?))
}

async fn personnes_autorisees(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let p = s.ent.voyage_personnes_autorisees(&acteur(&session), id, pid).await.map_err(map_db)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "no-store")], Json(p)).into_response())
}

async fn appel_depart(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_appel::AppelDepartSaisie>,
) -> Res<Json<ent_db::voyages_appel::ResultatDepart>> {
    Ok(Json(s.ent.voyage_appel_depart(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn retour(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Vec<ent_db::voyages_appel::RemiseSaisie>>,
) -> Res<Json<ent_db::voyages_appel::ResultatRetour>> {
    Ok(Json(s.ent.voyage_retour(&acteur(&session), id, b).await.map_err(map_db)?))
}

#[derive(Debug, Deserialize)]
struct EncadrantBody {
    /// Agent du personnel (annuaire du socle 6) : jamais un nom libre.
    agent_id: Uuid,
    role: String,
}

async fn encadrant_ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<EncadrantBody>,
) -> Res<(StatusCode, Json<EncadrantVue>)> {
    let v = s
        .ent
        .voyage_encadrant_ajouter(&acteur(&session), id, b.agent_id, &b.role)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn encadrant_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, eid)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    s.ent
        .voyage_encadrant_retirer(&acteur(&session), id, eid)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn circulaire(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Circulaire>> {
    Ok(Json(
        s.ent
            .voyage_circulaire(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

// ───────────────────────── Lot V0b : budget, prix annoncé, PDF, rappels, APEL ─────────────────────────

async fn budget(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_budget(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Default, Deserialize)]
struct VersionBody {
    #[serde(default)]
    motif: Option<String>,
}

async fn budget_version_creer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<VersionBody>>,
) -> Res<(StatusCode, Json<BudgetVue>)> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    let v = s
        .ent
        .voyage_budget_version_creer(&acteur(&session), id, b.motif.as_deref())
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

/// Version d'écritures lue par l'appelant (verrou optimiste du budget).
#[derive(Debug, Deserialize)]
struct RevQuery {
    rev: i32,
}

async fn budget_version_abandonner(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, numero)): Path<(Uuid, i32)>,
    Query(q): Query<RevQuery>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_budget_version_abandonner(&acteur(&session), id, numero, q.rev)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ParamsBody {
    rev: i32,
    #[serde(flatten)]
    params: ParamsBudget,
}

async fn budget_parametrer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, numero)): Path<(Uuid, i32)>,
    Json(b): Json<ParamsBody>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_budget_parametrer(&acteur(&session), id, numero, b.rev, b.params)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct LigneBody {
    rev: i32,
    #[serde(flatten)]
    ligne: LigneSaisie,
}

async fn budget_ligne_ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, numero)): Path<(Uuid, i32)>,
    Json(b): Json<LigneBody>,
) -> Res<(StatusCode, Json<BudgetVue>)> {
    let v = s
        .ent
        .voyage_budget_ligne_ajouter(&acteur(&session), id, numero, b.rev, b.ligne)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn budget_ligne_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, numero, lid)): Path<(Uuid, i32, Uuid)>,
    Json(b): Json<LigneBody>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_budget_ligne_modifier(&acteur(&session), id, numero, b.rev, lid, b.ligne)
            .await
            .map_err(map_db)?,
    ))
}

async fn budget_ligne_supprimer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, numero, lid)): Path<(Uuid, i32, Uuid)>,
    Query(q): Query<RevQuery>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_budget_ligne_supprimer(&acteur(&session), id, numero, q.rev, lid)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct RevBody {
    rev: i32,
}

async fn budget_valider_revision(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, numero)): Path<(Uuid, i32)>,
    Json(b): Json<RevBody>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_budget_valider_revision(&acteur(&session), id, numero, b.rev)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct HausseBody {
    motif: String,
}

async fn prix_hausser(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<HausseBody>,
) -> Res<Json<BudgetVue>> {
    Ok(Json(
        s.ent
            .voyage_prix_hausser(&acteur(&session), id, &b.motif)
            .await
            .map_err(map_db)?,
    ))
}

async fn budget_pdf(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<DocumentVue>)> {
    let d = s
        .ent
        .voyage_budget_pdf(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn circulaire_pdf(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<(StatusCode, Json<DocumentVue>)> {
    let d = s
        .ent
        .voyage_circulaire_pdf(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(d)))
}

async fn documents(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<DocumentVue>>> {
    Ok(Json(
        s.ent
            .voyage_documents(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

/// Le document sort **par l'application**, après contrôle du droit et de l'empreinte : jamais
/// d'URL publique du magasin d'objets (R-SV28).
async fn document(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, doc)): Path<(Uuid, Uuid)>,
) -> Res<axum::response::Response> {
    let (nom, octets) = s
        .ent
        .voyage_document_lire(&acteur(&session), id, doc)
        .await
        .map_err(map_db)?;
    crate::routes::attachment_response(octets, &nom, "application/pdf")
}

async fn rappels(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RappelVue>>> {
    Ok(Json(
        s.ent
            .voyage_rappels(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn impact_cours(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_types::voyages::ImpactCoursDto>> {
    s.ent
        .voyage_impact_cours(&acteur(&session), id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, serde::Serialize)]
struct RappelsCrees {
    crees: usize,
}

async fn rappels_traiter(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<RappelsCrees>> {
    let crees = s
        .ent
        .voyages_rappels_declencher(&acteur(&session), chrono::Utc::now())
        .await
        .map_err(map_db)?;
    Ok(Json(RappelsCrees { crees }))
}

#[derive(Debug, Deserialize)]
struct AnneeQuery {
    #[serde(default)]
    annee_id: Option<Uuid>,
}

async fn apel(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<SyntheseApel>> {
    Ok(Json(
        s.ent
            .voyages_synthese_apel(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn recap_communes(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<impl IntoResponse> {
    let r = s.ent.voyages_recap_communes(&acteur(&session), q.annee_id).await.map_err(map_db)?;
    Ok(([(header::CACHE_CONTROL, "no-store")], Json(r)))
}

async fn recap_communes_csv(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<impl IntoResponse> {
    let csv = s.ent.voyages_recap_communes_csv(&acteur(&session), q.annee_id).await.map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (header::CONTENT_DISPOSITION, "attachment; filename=\"sorties-par-commune.csv\""),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}

async fn apel_csv(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<impl IntoResponse> {
    let csv = s
        .ent
        .voyages_synthese_apel_csv(&acteur(&session), q.annee_id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"synthese-apel.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}

async fn terrain_lister(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::voyages_terrain::TerrainVue>>> {
    Ok(Json(s.ent.voyage_terrain_lister(&acteur(&session), id).await.map_err(map_db)?))
}

async fn terrain_declarer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_terrain::TerrainSaisie>,
) -> Res<(StatusCode, Json<ent_db::voyages_terrain::TerrainVue>)> {
    let v = s.ent.voyage_terrain_declarer(&acteur(&session), id, b).await.map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn terrain_avis(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, terrain_id)): Path<(Uuid, Uuid)>,
) -> Res<Json<serde_json::Value>> {
    let nb = s.ent.voyage_terrain_avis_familles(&acteur(&session), id, terrain_id).await.map_err(map_db)?;
    Ok(Json(serde_json::json!({ "destinataires": nb })))
}

async fn alerte_remise(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::voyages_terrain::AlerteRemise>> {
    Ok(Json(s.ent.voyage_alerte_remise(&acteur(&session), id).await.map_err(map_db)?))
}

async fn reunion(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Option<ent_db::voyages_terrain::ReunionVue>>> {
    Ok(Json(s.ent.voyage_reunion(&acteur(&session), id).await.map_err(map_db)?))
}

async fn reunion_planifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_terrain::ReunionSaisie>,
) -> Res<Json<ent_db::voyages_terrain::ReunionVue>> {
    Ok(Json(s.ent.voyage_reunion_planifier(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn bilan(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::voyages_bilan::BilanVue>> {
    Ok(Json(s.ent.voyage_bilan(&acteur(&session), id).await.map_err(map_db)?))
}

#[derive(Debug, serde::Deserialize)]
struct NatureChoisie {
    nature: Option<String>,
}

#[derive(Debug, serde::Deserialize)]
struct NaturesReglees {
    libelles: Vec<String>,
}

#[derive(Debug, serde::Deserialize)]
struct Reclassement {
    #[serde(default)]
    confirme: bool,
}

async fn nature_demande(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::voyages_natures::NatureDemandeVue>> {
    Ok(Json(s.ent.voyage_nature_demande(&acteur(&session), id).await.map_err(map_db)?))
}

async fn nature_choisir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<NatureChoisie>,
) -> Res<StatusCode> {
    s.ent.voyage_nature_demande_choisir(&acteur(&session), id, b.nature).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn natures_regler(State(s): State<AppState>, session: EntSession, Json(b): Json<NaturesReglees>) -> Res<StatusCode> {
    s.ent.voyages_natures_regler(&acteur(&session), b.libelles).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn dossier_comptable(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<StatusCode> {
    s.ent.voyage_dossier_comptable_deposer(&acteur(&session), id).await.map_err(map_db)?;
    Ok(StatusCode::CREATED)
}

async fn facture_reclasser(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, facture)): Path<(Uuid, Uuid)>,
    Json(b): Json<Reclassement>,
) -> Res<Json<ent_db::voyages_reclassement::ReclassementVue>> {
    let jour = domain_eleve::heure_paris(chrono::Utc::now()).date();
    Ok(Json(
        s.ent
            .voyage_facture_reclasser(&acteur(&session), id, facture, b.confirme, jour)
            .await
            .map_err(map_db)?,
    ))
}

async fn bilan_pedagogique(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_bilan::BilanPedagogiqueSaisie>,
) -> Res<Json<ent_db::voyages_bilan::BilanVue>> {
    Ok(Json(s.ent.voyage_bilan_pedagogique(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn factures(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_db::voyages_factures::FacturesSortieVue>> {
    Ok(Json(s.ent.voyage_factures(&acteur(&session), id).await.map_err(map_db)?))
}

async fn facture_rattacher(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_factures::RattachementFacture>,
) -> Res<Json<ent_db::voyages_factures::FacturesSortieVue>> {
    Ok(Json(s.ent.voyage_facture_rattacher(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn facture_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, facture)): Path<(Uuid, Uuid)>,
) -> Res<Json<ent_db::voyages_factures::FacturesSortieVue>> {
    Ok(Json(s.ent.voyage_facture_retirer(&acteur(&session), id, facture).await.map_err(map_db)?))
}

async fn bilan_cout_reel(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_bilan::CoutReelSaisie>,
) -> Res<Json<ent_db::voyages_bilan::BilanVue>> {
    Ok(Json(s.ent.voyage_bilan_cout_reel(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn bilan_decision(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_db::voyages_bilan::DecisionSaisie>,
) -> Res<Json<ent_db::voyages_bilan::BilanVue>> {
    Ok(Json(s.ent.voyage_bilan_decider(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn cloture(State(s): State<AppState>, session: EntSession, Path(id): Path<Uuid>) -> Res<Json<ent_db::voyages_bilan::BilanVue>> {
    Ok(Json(s.ent.voyage_cloturer(&acteur(&session), id).await.map_err(map_db)?))
}

// ───────────────────────── Lot V15a : conservation ─────────────────────────

async fn conservation_regles(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ent_db::voyages_conservation::RegleVue>>> {
    Ok(Json(s.ent.voyage_conservation_regles(&acteur(&session)).await.map_err(map_db)?))
}

async fn conservation_echeances(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ent_db::voyages_conservation::EcheanceVue>>> {
    Ok(Json(s.ent.voyage_conservation_echeances(&acteur(&session)).await.map_err(map_db)?))
}

async fn conservation_purges(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<ent_db::voyages_conservation::PurgeTrace>>> {
    Ok(Json(s.ent.voyage_conservation_purges(&acteur(&session)).await.map_err(map_db)?))
}

async fn conservation_regler(
    State(s): State<AppState>,
    session: EntSession,
    Path(categorie): Path<String>,
    Json(b): Json<ent_db::voyages_conservation::RegleSaisie>,
) -> Res<StatusCode> {
    s.ent.voyage_conservation_regler(&acteur(&session), &categorie, b).await.map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn conservation_purger(State(s): State<AppState>, session: EntSession, Path(categorie): Path<String>) -> Res<Json<ent_db::voyages_conservation::PurgeVue>> {
    Ok(Json(s.ent.voyage_conservation_purger(&acteur(&session), &categorie).await.map_err(map_db)?))
}

async fn appels_etape_synchroniser(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Vec<ent_db::voyages_appel_etape::AppelEtapeSaisie>>,
) -> Res<Json<Vec<ent_db::voyages_appel_etape::AppelEtapeResultat>>> {
    Ok(Json(s.ent.voyage_appels_etape_synchroniser(&acteur(&session), id, b).await.map_err(map_db)?))
}

async fn appels_etape_lister(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ent_db::voyages_appel_etape::AppelEtapeVue>>> {
    Ok(Json(s.ent.voyage_appels_etape_lister(&acteur(&session), id).await.map_err(map_db)?))
}

async fn chambres(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_types::voyages::PlanChambresDto>> {
    let v = s
        .ent
        .voyage_chambres(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(v))
}

async fn chambres_enregistrer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(corps): Json<ent_types::voyages::ChambresBody>,
) -> Res<Json<ent_types::voyages::PlanChambresDto>> {
    let v = s
        .ent
        .voyage_chambres_enregistrer(&acteur(&session), id, corps.chambres)
        .await
        .map_err(map_db)?;
    Ok(Json(v))
}

async fn chambres_csv(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<impl IntoResponse> {
    let csv = s
        .ent
        .voyage_chambres_csv(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"chambres.csv\"",
            ),
            (header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}
