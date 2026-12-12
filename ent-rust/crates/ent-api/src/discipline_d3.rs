//! Routes du lot D3 du socle 13 : procédure disciplinaire complète (demande de la vie scolaire, engagement,
//! destinataires, pièces et exemplaires avec preuve de remise, défense, mesure conservatoire, décision du chef,
//! classement, abandon, suspension), demandes écrites de saisine, vues famille et « vos droits ».
//!
//! L'autorité est `ent-db` (`discipline_d3.rs`, actions `discipline.*` du catalogue D-017, dont
//! `discipline.procedures.engager`, `discipline.mesures_conservatoires` et `discipline.pieces.remettre`).
//! **Aucun contrôle de rôle codé en dur ici** : une référence inexistante, d'un autre établissement ou sans droit
//! donne la même réponse. Les codes (catégorie, mode de remise, état, nature…) sont lus par les listes fermées de
//! `ent-discipline` : un code inconnu est un 422, jamais une valeur par défaut silencieuse.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use ent_db::discipline_d3::{
    Decision, Defense, DefenseVue, DemandeProcedure, DemandeSaisine, DestinataireVue, EmettrePiece,
    EngagementDu, EngagerProcedure, ExemplaireVue, MesureConservatoire, MesureVue, PieceDossier,
    PieceEmise, ProcedureEnCours, ProcedureEngagee, ProcedureFamille, ProcedureVue, Remise,
    SanctionPrononcee, SanctionVue,
};
use ent_db::{AssuranceSession, ClientSession};
use ent_discipline::procedures::GesteProcedure;
use ent_discipline::{
    CategorieSanction, EtatRemise, FondementMesure, ModeRemise, NatureDefense,
    NaturePieceProcedure, Origine, ServiceAnnexe, Sursis,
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
        // Demandes de la vie scolaire au chef d'établissement (DIS-160) et engagements dus (R421-10-1)
        .route(
            "/discipline/procedures/demandes",
            get(demandes).post(demander),
        )
        .route(
            "/discipline/procedures/demandes/{id}/renoncer",
            post(renoncer),
        )
        .route(
            "/discipline/procedures/engagements-dus",
            get(engagements_dus),
        )
        // Procédures (`discipline.procedures.engager`)
        .route("/discipline/procedures", get(en_cours).post(engager))
        .route("/discipline/procedures/{id}", get(procedure))
        .route(
            "/discipline/procedures/{id}/assistants",
            post(ajouter_assistant),
        )
        .route(
            "/discipline/procedures/{id}/informer-parent",
            post(informer_parent),
        )
        .route("/discipline/procedures/{id}/pieces", post(emettre_piece))
        .route(
            "/discipline/procedures/{id}/defense",
            post(enregistrer_defense),
        )
        .route(
            "/discipline/procedures/{id}/observations",
            post(deposer_observations),
        )
        .route(
            "/discipline/procedures/{id}/silence-explique",
            post(silence_explique),
        )
        .route(
            "/discipline/procedures/{id}/referent-pps",
            post(referent_pps),
        )
        .route(
            "/discipline/procedures/{id}/protection-fonctionnelle",
            post(protection_fonctionnelle),
        )
        .route("/discipline/procedures/{id}/dossier", get(dossier))
        .route(
            "/discipline/procedures/{id}/mesures",
            post(prononcer_mesure),
        )
        .route("/discipline/procedures/{id}/decision", post(decider))
        .route("/discipline/procedures/{id}/terminer", post(terminer))
        // Exemplaires et preuve de remise (`discipline.pieces.remettre`)
        .route(
            "/discipline/exemplaires/a-suivre",
            get(exemplaires_a_suivre),
        )
        .route(
            "/discipline/exemplaires/{id}/remise",
            post(enregistrer_remise),
        )
        .route("/discipline/bordereaux", post(deposer_bordereau))
        // Pièces de l'incident : version occultée pour la consultation (R-DS38)
        .route(
            "/discipline/incidents/pieces/{id}/occulter",
            post(occulter_piece),
        )
        // Mesures conservatoires (`discipline.mesures_conservatoires`) et sanctions
        .route("/discipline/mesures/{id}/lever", post(lever_mesure))
        .route("/discipline/sanctions/{id}/annuler", post(annuler_sanction))
        // Demandes écrites de saisine (D511-30) et choix de l'élève majeur
        .route("/discipline/saisines", get(saisines).post(demander_saisine))
        .route("/discipline/saisines/{id}/repondre", post(repondre_saisine))
        .route("/discipline/choix-parents", post(choix_parents))
        // Famille (destinataires de la procédure)
        .route(
            "/eleves/{id}/discipline/procedures-famille",
            get(procedures_famille),
        )
        .route(
            "/discipline/procedures/{id}/famille",
            get(procedure_famille),
        )
        .route(
            "/discipline/procedures/{id}/famille/ouvrir",
            post(ouvrir_pieces),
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

fn origine(session: &EntSession) -> Origine {
    match session.client {
        ClientSession::Mobile => Origine::Mobile,
        ClientSession::Web => Origine::Ecran,
    }
}

fn geste(code: &str) -> Option<GesteProcedure> {
    match code {
        "classer" => Some(GesteProcedure::Classer),
        "abandonner" => Some(GesteProcedure::Abandonner),
        "suspendre" => Some(GesteProcedure::Suspendre),
        // La reprise d'une procédure suspendue (le dépôt la reconnaît à l'état suspendu).
        "reprendre" => Some(GesteProcedure::RecevoirDefense),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Demandes et engagement
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct DemandeEntree {
    eleve_id: Uuid,
    incident_id: Option<Uuid>,
    motif: String,
}

async fn demander(
    State(state): State<AppState>,
    session: EntSession,
    Json(d): Json<DemandeEntree>,
) -> Res<(StatusCode, Json<DemandeProcedure>)> {
    state
        .ent
        .discipline_demander_procedure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            d.eleve_id,
            d.incident_id,
            &d.motif,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn demandes(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<DemandeProcedure>>> {
    state
        .ent
        .discipline_demandes_procedure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct MotifEntree {
    motif: String,
}

async fn renoncer(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifEntree>,
) -> Res<Json<DemandeProcedure>> {
    state
        .ent
        .discipline_renoncer_procedure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &m.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn engagements_dus(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<EngagementDu>>> {
    state
        .ent
        .discipline_engagements_dus_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct EngagerEntree {
    eleve_id: Uuid,
    #[serde(default)]
    incident_ids: Vec<Uuid>,
    faits_reproches: String,
    demande_id: Option<Uuid>,
}

async fn engager(
    State(state): State<AppState>,
    session: EntSession,
    Json(e): Json<EngagerEntree>,
) -> Res<(StatusCode, Json<ProcedureEngagee>)> {
    let cmd = EngagerProcedure {
        etablissement_id: session.etablissement_id,
        eleve_id: e.eleve_id,
        incident_ids: e.incident_ids,
        faits_reproches: e.faits_reproches,
        demande_id: e.demande_id,
        origine: origine(&session),
    };
    state
        .ent
        .discipline_engager_procedure_for_actor(session.user_id, &session.role, cmd)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn en_cours(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ProcedureEnCours>>> {
    state
        .ent
        .discipline_procedures_en_cours_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn procedure(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ProcedureVue>> {
    state
        .ent
        .discipline_procedure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Destinataires, pièces et exemplaires
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct AssistantEntree {
    nom: String,
    qualite: String,
}

async fn ajouter_assistant(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AssistantEntree>,
) -> Res<(StatusCode, Json<DestinataireVue>)> {
    state
        .ent
        .discipline_ajouter_assistant_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &a.nom,
            &a.qualite,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct InformerParentEntree {
    parent_user_id: Uuid,
    mode: String,
}

async fn informer_parent(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(i): Json<InformerParentEntree>,
) -> Res<(StatusCode, Json<PieceEmise>)> {
    let mode = lire("mode", &i.mode, ModeRemise::parse)?;
    state
        .ent
        .discipline_informer_parent_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            i.parent_user_id,
            mode,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ModeDestinataire {
    destinataire_id: Uuid,
    mode: String,
}

#[derive(Deserialize)]
struct PieceEntree {
    nature: String,
    mode: String,
    #[serde(default)]
    modes: Vec<ModeDestinataire>,
    #[serde(default)]
    proteges: Vec<Uuid>,
}

async fn emettre_piece(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PieceEntree>,
) -> Res<(StatusCode, Json<PieceEmise>)> {
    let nature = lire("nature", &p.nature, NaturePieceProcedure::parse)?;
    let mode = lire("mode", &p.mode, ModeRemise::parse)?;
    let modes = p
        .modes
        .iter()
        .map(|m| {
            Ok((
                m.destinataire_id,
                lire("modes", &m.mode, ModeRemise::parse)?,
            ))
        })
        .collect::<Res<Vec<_>>>()?;
    let cmd = EmettrePiece {
        nature,
        mode,
        modes,
        proteges: p.proteges,
    };
    state
        .ent
        .discipline_emettre_piece_for_actor(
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
struct RemiseEntree {
    etat: String,
    le: Option<DateTime<Utc>>,
    numero_envoi: Option<String>,
    preuve_document_id: Option<Uuid>,
    temoin_user_id: Option<Uuid>,
}

async fn enregistrer_remise(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RemiseEntree>,
) -> Res<Json<ExemplaireVue>> {
    let cmd = Remise {
        etat: lire("etat", &r.etat, EtatRemise::parse)?,
        le: r.le,
        numero_envoi: r.numero_envoi,
        preuve_document_id: r.preuve_document_id,
        temoin_user_id: r.temoin_user_id,
    };
    state
        .ent
        .discipline_enregistrer_remise_for_actor(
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

async fn exemplaires_a_suivre(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ExemplaireVue>>> {
    state
        .ent
        .discipline_exemplaires_a_suivre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct EnvoiEntree {
    exemplaire_id: Uuid,
    numero_envoi: String,
}

#[derive(Deserialize)]
struct BordereauEntree {
    depose_le: NaiveDate,
    bureau: Option<String>,
    envois: Vec<EnvoiEntree>,
}

async fn deposer_bordereau(
    State(state): State<AppState>,
    session: EntSession,
    Json(b): Json<BordereauEntree>,
) -> Res<(StatusCode, Json<Value>)> {
    let envois = b
        .envois
        .into_iter()
        .map(|e| (e.exemplaire_id, e.numero_envoi))
        .collect();
    state
        .ent
        .discipline_deposer_bordereau_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            b.depose_le,
            b.bureau.as_deref(),
            envois,
        )
        .await
        .map(|id| (StatusCode::CREATED, Json(json!({ "id": id }))))
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Défense, protections et dossier
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct InterpreteEntree {
    nom: String,
    langue: String,
}

#[derive(Deserialize)]
struct DefenseEntree {
    nature: String,
    texte: Option<String>,
    presents: Option<String>,
    copie_remise: Option<bool>,
    document_id: Option<Uuid>,
    tenue_le: Option<DateTime<Utc>>,
    interprete: Option<InterpreteEntree>,
}

async fn enregistrer_defense(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DefenseEntree>,
) -> Res<(StatusCode, Json<DefenseVue>)> {
    let cmd = Defense {
        nature: lire("nature", &d.nature, NatureDefense::parse)?,
        texte: d.texte,
        presents: d.presents,
        copie_remise: d.copie_remise,
        document_id: d.document_id,
        tenue_le: d.tenue_le,
        interprete: d.interprete.map(|i| (i.nom, i.langue)),
    };
    state
        .ent
        .discipline_enregistrer_defense_for_actor(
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
struct ObservationsEntree {
    nature: String,
    texte: String,
}

/// Observations écrites ou demande de rendez-vous déposées par l'élève ou son représentant (destinataires).
async fn deposer_observations(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<ObservationsEntree>,
) -> Res<(StatusCode, Json<DefenseVue>)> {
    let nature = lire("nature", &o.nature, NatureDefense::parse)?;
    state
        .ent
        .discipline_deposer_observations_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            nature,
            &o.texte,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn silence_explique(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_silence_explique_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn referent_pps(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_referent_pps_informe_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PersonneEntree {
    personne_id: Uuid,
}

async fn protection_fonctionnelle(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PersonneEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_proposer_protection_fonctionnelle_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            p.personne_id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct OcculterEntree {
    document_id: Uuid,
}

async fn occulter_piece(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(o): Json<OcculterEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_occulter_piece_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            o.document_id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn dossier(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PieceDossier>>> {
    state
        .ent
        .discipline_dossier_partageable_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Mesure conservatoire, décision, fin de procédure
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct MesureEntree {
    fondement: String,
    fin: NaiveDate,
    motif: String,
    mode: String,
    /// Lot D4 : `etablissement` (défaut), `internat` ou `demi_pension`.
    portee: Option<String>,
}

async fn prononcer_mesure(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MesureEntree>,
) -> Res<(StatusCode, Json<MesureVue>)> {
    let cmd = MesureConservatoire {
        fondement: lire("fondement", &m.fondement, FondementMesure::parse)?,
        fin: m.fin,
        motif: m.motif,
        mode: lire("mode", &m.mode, ModeRemise::parse)?,
        portee: lire_opt(
            "portee",
            m.portee.as_deref(),
            ent_discipline::PorteeMesure::parse,
        )?
        .unwrap_or(ent_discipline::PorteeMesure::Etablissement),
    };
    state
        .ent
        .discipline_prononcer_mesure_for_actor(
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
struct LeverEntree {
    motif: String,
    mode: String,
}

async fn lever_mesure(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(l): Json<LeverEntree>,
) -> Res<Json<MesureVue>> {
    let mode = lire("mode", &l.mode, ModeRemise::parse)?;
    state
        .ent
        .discipline_lever_mesure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &l.motif,
            mode,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct DecisionEntree {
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

async fn decider(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(d): Json<DecisionEntree>,
) -> Res<(StatusCode, Json<SanctionPrononcee>)> {
    let cmd = Decision {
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
    };
    state
        .ent
        .discipline_decider_for_actor(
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
struct TerminerEntree {
    /// `classer`, `abandonner`, `suspendre` ou `reprendre`.
    geste: String,
    motif: Option<String>,
}

async fn terminer(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TerminerEntree>,
) -> Res<Json<Value>> {
    let g = lire("geste", &t.geste, geste)?;
    state
        .ent
        .discipline_terminer_procedure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            g,
            t.motif.as_deref(),
        )
        .await
        .map(|etat| Json(json!({ "etat": etat })))
        .map_err(map_db)
}

async fn annuler_sanction(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifEntree>,
) -> Res<Json<SanctionVue>> {
    state
        .ent
        .discipline_annuler_sanction_d3_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &m.motif,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Saisine et choix de l'élève majeur
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct SaisineEntree {
    eleve_id: Uuid,
    objet: String,
}

async fn demander_saisine(
    State(state): State<AppState>,
    session: EntSession,
    Json(s): Json<SaisineEntree>,
) -> Res<(StatusCode, Json<DemandeSaisine>)> {
    state
        .ent
        .discipline_demander_saisine_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            s.eleve_id,
            &s.objet,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn saisines(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<DemandeSaisine>>> {
    state
        .ent
        .discipline_demandes_saisine_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ReponseSaisineEntree {
    /// Procédure à porter devant le conseil ; absente, la demande est refusée (motivation obligatoire).
    saisir: Option<Uuid>,
    motivation: Option<String>,
}

async fn repondre_saisine(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseSaisineEntree>,
) -> Res<Json<DemandeSaisine>> {
    state
        .ent
        .discipline_repondre_saisine_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            r.saisir,
            r.motivation.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ChoixEntree {
    informer: bool,
}

async fn choix_parents(
    State(state): State<AppState>,
    session: EntSession,
    Json(c): Json<ChoixEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_choix_parents_majeur_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            c.informer,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Famille
// ---------------------------------------------------------------------------------------------------------------

async fn procedures_famille(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<ProcedureFamille>>> {
    state
        .ent
        .discipline_procedures_famille_d3_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn procedure_famille(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ProcedureFamille>> {
    state
        .ent
        .discipline_procedure_famille_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

/// Ouverture des pièces par leur destinataire : la date d'ouverture d'un exemplaire déposé dans l'espace
/// documents ne vaut notification que sous authentification forte (passkey, R-DS35).
async fn ouvrir_pieces(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ProcedureFamille>> {
    state
        .ent
        .discipline_ouvrir_pieces_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            session.assurance == AssuranceSession::Passkey,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
