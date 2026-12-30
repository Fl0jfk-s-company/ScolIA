//! Routes du lot D5 du socle 13 : conseil de discipline et recours (saisine, composition de l'instance, séances,
//! convocations, ouverture et quorum, report, auditions, votes à bulletin secret, décision du conseil, procès-verbal,
//! copie au recteur, dossier consulté par les membres, recours et dossier d'appel) ; lot D6 : avis du conseil
//! consultatif du privé et décision du chef après avis.
//!
//! L'autorité est `ent-db` (`discipline_d5.rs`, actions `discipline.conseil.gerer` et `discipline.recours.gerer` du
//! catalogue D-017, profil de direction pour les décisions). **Aucun contrôle de rôle codé en dur ici** : une référence
//! inexistante, d'un autre établissement ou sans droit donne la même réponse. Les codes (qualité, motif…) sont lus par
//! les listes fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use ent_db::discipline_d3::{Decision, ExemplaireVue};
use ent_db::discipline_d5::{
    AjouterMembre, AuditionVue, Auditionner, Convoquer, DecisionConseil, DecisionConseilVue,
    DossierAppel, DossierMembre, FormerRecours, MaSeanceConseil, MembreVue, MotifReport,
    OuvrirSeance, PlanifierSeance, RecoursVue, ReporterSeance, SeanceDetail, SeanceVue,
    SiegeEntree, TachesConseil, TrancherRecours, VoteVue, Voter,
};
use ent_db::discipline_d6::{AvisConseil, AvisVue, DecisionApresAvis, DecisionApresAvisVue};
use ent_discipline::{
    AuteurRecours, CategorieSanction, FormationConseil, InstanceSeance, IssueRecours, ModeRemise,
    MotifDeport, NatureRecours, QualiteAudition, QualiteMembre, ServiceAnnexe, Sursis,
};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Saisine du conseil (DIS-180)
        .route("/discipline/procedures/{id}/saisine-conseil", post(saisir))
        // Composition de l'instance (DIS-181, DIS-182)
        .route(
            "/discipline/conseil/membres",
            get(membres).post(ajouter_membre),
        )
        .route(
            "/discipline/conseil/membres/{id}/fin",
            post(terminer_membre),
        )
        // Séances (DIS-183 à DIS-196)
        .route("/discipline/conseil/seances", post(planifier))
        .route("/discipline/conseil/seances/{id}", get(seance))
        .route(
            "/discipline/conseil/seances/{id}/composition",
            post(composition),
        )
        .route(
            "/discipline/conseil/seances/{id}/convocations",
            post(convoquer),
        )
        .route("/discipline/conseil/seances/{id}/ouverture", post(ouvrir))
        .route("/discipline/conseil/seances/{id}/report", post(reporter))
        .route("/discipline/conseil/seances/{id}/annulation", post(annuler))
        .route(
            "/discipline/conseil/seances/{id}/auditions",
            post(auditionner),
        )
        .route("/discipline/conseil/seances/{id}/votes", post(voter))
        .route("/discipline/conseil/seances/{id}/decisions", post(decider))
        .route("/discipline/conseil/seances/{id}/cloture", post(clore))
        .route(
            "/discipline/conseil/seances/{id}/pv/signature",
            post(signer_pv),
        )
        .route(
            "/discipline/conseil/seances/{id}/copie-recteur",
            post(copie_recteur),
        )
        .route(
            "/discipline/conseil/seances/{id}/procedures/{pid}/dossier",
            get(dossier_membre),
        )
        .route("/discipline/conseil/taches", get(taches))
        // Porte d'entrée des membres qui siègent (DIS-204) : le siège fait foi, aucun droit d'action requis.
        .route("/discipline/conseil/mes-seances", get(mes_seances))
        // Lot D6 (privé) : avis du conseil, décision du chef après avis.
        .route("/discipline/conseil/seances/{id}/avis", post(avis))
        .route(
            "/discipline/procedures/{id}/avis-conseil",
            get(avis_procedure),
        )
        .route(
            "/discipline/procedures/{id}/decision-apres-avis",
            post(decider_apres_avis),
        )
        .route(
            "/discipline/conseil/decisions-apres-avis",
            get(decisions_apres_avis),
        )
        // Recours (DIS-200 à DIS-206)
        .route(
            "/discipline/sanctions/{id}/recours",
            get(recours_sanction).post(former_recours),
        )
        .route("/discipline/recours/{id}/issue", post(trancher))
        .route(
            "/discipline/sanctions/{id}/dossier-appel",
            get(dossier_appel),
        )
}

fn code_inconnu(champ: &str) -> (StatusCode, String) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{champ} : valeur inconnue"),
    )
}

fn lire<T>(champ: &str, code: &str, parse: fn(&str) -> Option<T>) -> Res<T> {
    parse(code).ok_or_else(|| code_inconnu(champ))
}

fn lire_opt<T>(champ: &str, code: Option<&str>, parse: fn(&str) -> Option<T>) -> Res<Option<T>> {
    code.map(|c| lire(champ, c, parse)).transpose()
}

// ---------------------------------------------------------------------------------------------------------------
// Saisine et composition de l'instance
// ---------------------------------------------------------------------------------------------------------------

async fn saisir(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Value>> {
    state
        .ent
        .discipline_saisir_conseil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(|etat| Json(json!({ "procedure_id": id, "etat": etat })))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct MembresQuery {
    le: Option<NaiveDate>,
}

async fn membres(
    State(state): State<AppState>,
    session: EntSession,
    Query(q): Query<MembresQuery>,
) -> Res<Json<Vec<MembreVue>>> {
    state
        .ent
        .discipline_membres_conseil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            q.le,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct MembreEntree {
    user_id: Uuid,
    qualite: String,
    suppleant_de: Option<Uuid>,
    debut: Option<NaiveDate>,
    fin: Option<NaiveDate>,
}

async fn ajouter_membre(
    State(state): State<AppState>,
    session: EntSession,
    Json(e): Json<MembreEntree>,
) -> Res<(StatusCode, Json<MembreVue>)> {
    let cmd = AjouterMembre {
        user_id: e.user_id,
        qualite: lire("qualite", &e.qualite, QualiteMembre::parse)?,
        suppleant_de: e.suppleant_de,
        debut: e.debut,
        fin: e.fin,
    };
    state
        .ent
        .discipline_ajouter_membre_conseil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FinMembreEntree {
    fin: NaiveDate,
    motif: String,
}

async fn terminer_membre(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FinMembreEntree>,
) -> Res<Json<MembreVue>> {
    state
        .ent
        .discipline_terminer_membre_conseil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            e.fin,
            &e.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Séances
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct SeanceEntree {
    instance: String,
    formation: String,
    debut: DateTime<Utc>,
    lieu: String,
    delocalisation_motif: Option<String>,
    procedures: Vec<Uuid>,
}

async fn planifier(
    State(state): State<AppState>,
    session: EntSession,
    Json(e): Json<SeanceEntree>,
) -> Res<(StatusCode, Json<SeanceVue>)> {
    let cmd = PlanifierSeance {
        instance: lire("instance", &e.instance, InstanceSeance::parse)?,
        formation: lire("formation", &e.formation, FormationConseil::parse)?,
        debut: e.debut,
        lieu: e.lieu,
        delocalisation_motif: e.delocalisation_motif,
        procedures: e.procedures,
    };
    state
        .ent
        .discipline_planifier_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn seance(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceDetail>> {
    state
        .ent
        .discipline_seance_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SiegeJson {
    membre_id: Uuid,
    deport: Option<String>,
    deport_detail: Option<String>,
}

#[derive(Deserialize)]
struct CompositionEntree {
    sieges: Vec<SiegeJson>,
}

async fn composition(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<CompositionEntree>,
) -> Res<Json<SeanceDetail>> {
    let entrees = e
        .sieges
        .into_iter()
        .map(|s| {
            Ok(SiegeEntree {
                membre_id: s.membre_id,
                deport: lire_opt("deport", s.deport.as_deref(), MotifDeport::parse)?,
                deport_detail: s.deport_detail,
            })
        })
        .collect::<Res<Vec<_>>>()?;
    state
        .ent
        .discipline_arreter_composition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            entrees,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ConvocationEntree {
    procedure_id: Uuid,
    mode_parties: String,
    mode_membres: String,
    #[serde(default)]
    temoins: Vec<Uuid>,
}

async fn convoquer(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ConvocationEntree>,
) -> Res<(StatusCode, Json<Vec<ExemplaireVue>>)> {
    let cmd = Convoquer {
        procedure_id: e.procedure_id,
        mode_parties: lire("mode_parties", &e.mode_parties, ModeRemise::parse)?,
        mode_membres: lire("mode_membres", &e.mode_membres, ModeRemise::parse)?,
        temoins: e.temoins,
    };
    state
        .ent
        .discipline_convoquer_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct OuvertureEntree {
    secretaire_user_id: Uuid,
    presents: Vec<Uuid>,
}

async fn ouvrir(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<OuvertureEntree>,
) -> Res<Json<SeanceVue>> {
    let cmd = OuvrirSeance {
        secretaire_user_id: e.secretaire_user_id,
        presents: e.presents,
    };
    state
        .ent
        .discipline_ouvrir_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ReportEntree {
    /// `quorum` ou `autre`.
    motif: String,
    detail: String,
    debut: DateTime<Utc>,
    lieu: Option<String>,
    #[serde(default)]
    presents: Vec<Uuid>,
    urgence_motif: Option<String>,
}

async fn reporter(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ReportEntree>,
) -> Res<(StatusCode, Json<SeanceVue>)> {
    let motif = match e.motif.as_str() {
        "quorum" => MotifReport::Quorum,
        "autre" => MotifReport::Autre,
        _ => return Err(code_inconnu("motif")),
    };
    let cmd = ReporterSeance {
        motif,
        detail: e.detail,
        debut: e.debut,
        lieu: e.lieu,
        presents: e.presents,
        urgence_motif: e.urgence_motif,
    };
    state
        .ent
        .discipline_reporter_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct MotifEntree {
    motif: String,
}

async fn annuler(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<Json<SeanceVue>> {
    state
        .ent
        .discipline_annuler_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &e.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct AuditionEntree {
    procedure_id: Uuid,
    qualite: String,
    user_id: Option<Uuid>,
    libelle: Option<String>,
    resume: Option<String>,
    #[serde(default)]
    silence: bool,
}

async fn auditionner(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<AuditionEntree>,
) -> Res<(StatusCode, Json<AuditionVue>)> {
    let cmd = Auditionner {
        procedure_id: e.procedure_id,
        qualite: lire("qualite", &e.qualite, QualiteAudition::parse)?,
        user_id: e.user_id,
        libelle: e.libelle,
        resume: e.resume,
        silence: e.silence,
    };
    state
        .ent
        .discipline_auditionner_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct VoteEntree {
    procedure_id: Uuid,
    categorie: String,
    duree_jours: Option<i16>,
    #[serde(default)]
    avec_sursis: bool,
    pour: i16,
    contre: i16,
    #[serde(default)]
    blancs_nuls: i16,
    preponderante_pour: Option<bool>,
}

async fn voter(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<VoteEntree>,
) -> Res<(StatusCode, Json<VoteVue>)> {
    let cmd = Voter {
        procedure_id: e.procedure_id,
        categorie: lire("categorie", &e.categorie, CategorieSanction::parse)?,
        duree_jours: e.duree_jours,
        avec_sursis: e.avec_sursis,
        pour: e.pour,
        contre: e.contre,
        blancs_nuls: e.blancs_nuls,
        preponderante_pour: e.preponderante_pour,
    };
    state
        .ent
        .discipline_voter_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SanctionJson {
    categorie: String,
    service: Option<String>,
    duree_jours: Option<i16>,
    debut: Option<NaiveDate>,
    heures: Option<i16>,
    sursis: String,
    sursis_jours: Option<i16>,
    revocable_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    alternative_proposee: bool,
    motivation: String,
}

fn decision(d: SanctionJson) -> Res<Decision> {
    Ok(Decision {
        categorie: lire("categorie", &d.categorie, CategorieSanction::parse)?,
        service: lire_opt("service", d.service.as_deref(), ServiceAnnexe::parse)?,
        duree_jours: d.duree_jours,
        debut: d.debut,
        heures: d.heures,
        sursis: lire("sursis", &d.sursis, Sursis::parse)?,
        sursis_jours: d.sursis_jours,
        revocable_jusqu_au: d.revocable_jusqu_au,
        alternative_proposee: d.alternative_proposee,
        motivation: d.motivation,
    })
}

#[derive(Deserialize)]
struct DecisionEntree {
    procedure_id: Uuid,
    vote_id: Option<Uuid>,
    sanction: Option<SanctionJson>,
    motif_sans_sanction: Option<String>,
    #[serde(default)]
    remise_en_seance: bool,
}

async fn decider(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<DecisionEntree>,
) -> Res<(StatusCode, Json<DecisionConseilVue>)> {
    let cmd = DecisionConseil {
        procedure_id: e.procedure_id,
        vote_id: e.vote_id,
        sanction: e.sanction.map(decision).transpose()?,
        motif_sans_sanction: e.motif_sans_sanction,
        remise_en_seance: e.remise_en_seance,
    };
    state
        .ent
        .discipline_conseil_decider_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn clore(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceVue>> {
    state
        .ent
        .discipline_clore_seance_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signer_pv(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceVue>> {
    state
        .ent
        .discipline_signer_pv_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn copie_recteur(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SeanceVue>> {
    state
        .ent
        .discipline_copie_recteur_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_membre(
    State(state): State<AppState>,
    session: EntSession,
    Path((id, pid)): Path<(Uuid, Uuid)>,
) -> Res<Json<DossierMembre>> {
    state
        .ent
        .discipline_dossier_membre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            pid,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Lot D6 : conseil consultatif du privé
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct AvisEntree {
    procedure_id: Uuid,
    vote_id: Option<Uuid>,
    motif_sans_sanction: Option<String>,
}

async fn avis(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<AvisEntree>,
) -> Res<(StatusCode, Json<AvisVue>)> {
    let cmd = AvisConseil {
        procedure_id: e.procedure_id,
        vote_id: e.vote_id,
        motif_sans_sanction: e.motif_sans_sanction,
    };
    state
        .ent
        .discipline_conseil_avis_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn avis_procedure(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AvisVue>> {
    state
        .ent
        .discipline_avis_procedure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DecisionApresAvisEntree {
    sanction: Option<SanctionJson>,
    motif_sans_sanction: Option<String>,
    motif_ecart: Option<String>,
    #[serde(default)]
    remise_main_propre: bool,
}

async fn decider_apres_avis(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<DecisionApresAvisEntree>,
) -> Res<(StatusCode, Json<DecisionApresAvisVue>)> {
    let cmd = DecisionApresAvis {
        sanction: e.sanction.map(decision).transpose()?,
        motif_sans_sanction: e.motif_sans_sanction,
        motif_ecart: e.motif_ecart,
        remise_main_propre: e.remise_main_propre,
    };
    state
        .ent
        .discipline_decider_apres_avis_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn decisions_apres_avis(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<AvisVue>>> {
    state
        .ent
        .discipline_decisions_apres_avis_dues_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_seances(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<MaSeanceConseil>>> {
    state
        .ent
        .discipline_mes_seances_conseil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn taches(State(state): State<AppState>, session: EntSession) -> Res<Json<TachesConseil>> {
    state
        .ent
        .discipline_taches_conseil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Recours
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct RecoursEntree {
    nature: String,
    auteur: String,
    forme_le: NaiveDate,
}

async fn former_recours(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<RecoursEntree>,
) -> Res<(StatusCode, Json<RecoursVue>)> {
    let cmd = FormerRecours {
        sanction_id: id,
        nature: lire("nature", &e.nature, NatureRecours::parse)?,
        auteur: lire("auteur", &e.auteur, AuteurRecours::parse)?,
        forme_le: e.forme_le,
    };
    state
        .ent
        .discipline_former_recours_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn recours_sanction(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<RecoursVue>>> {
    state
        .ent
        .discipline_recours_sanction_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct IssueEntree {
    issue: String,
    issue_le: NaiveDate,
    motif: String,
    reforme: Option<SanctionJson>,
}

async fn trancher(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<IssueEntree>,
) -> Res<Json<RecoursVue>> {
    let cmd = TrancherRecours {
        issue: lire("issue", &e.issue, IssueRecours::parse)?,
        issue_le: e.issue_le,
        motif: e.motif,
        reforme: e.reforme.map(decision).transpose()?,
    };
    state
        .ent
        .discipline_trancher_recours_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier_appel(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<DossierAppel>> {
    state
        .ent
        .discipline_dossier_appel_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
