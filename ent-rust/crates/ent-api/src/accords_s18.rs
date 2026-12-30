//! Routes du socle 18, lots FO0–FO1 : objets d'accord, versions, décisions, retrait, « mes accords », port `verifier`,
//! reprise de l'existant.
//!
//! L'autorité est `ent-db` (moteur de droits D-017 : `autorisations.lire`, `autorisations.gerer`,
//! `autorisations.parametrer`) ; côté famille et élève, l'accès passe par le **lien communicant** et par le compte
//! (le décideur est calculé, jamais choisi). Ces routes ne font que traduire HTTP ↔ service. Une référence d'un autre
//! établissement ou d'une autre famille répond 404. Une famille ne reçoit jamais la décision d'un autre titulaire.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use ent_db::accords::{
    BilanReprise, DecisionDetail, DecisionSaisie, DemandeVerification, EntreeCatalogue, MaDecision,
    MesAccordsSujet, NouvelObjet, ObjetAccord, RedactionVersion, UsageAccord, VerdictEleve,
    VerdictSujet, VersionAccord,
};
use ent_db::accords_fo8::{
    CampagneVue, PlanRenouvellement, RelanceBilan, ReprendreSaisie, RevueObjet, SuiviCampagne,
};
use ent_db::accords_guichet::{SaisieAgent, SuiviEleve};
use ent_db::accords_signature::{ConclusionSaisie, DemandeSignatureVue};
use ent_db::accords_traduction::{TraductionSaisie, TraductionsObjet};
use ent_db::Acteur;
use ent_types::accords_coherence::{
    BilanControle, BilanDeclaration, CoherenceDto, DeclarerUsagesBody, MonUsageDto,
    TraiterIncoherenceBody,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::moteur_documents::MoteurDocuments;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Catalogue et objets (FRM-100 à FRM-109) : direction et secrétariat.
        .route("/accords/catalogue", get(catalogue))
        .route("/accords/objets", get(objets).post(creer_objet))
        .route("/accords/objets/{code}/activer", post(activer))
        .route("/accords/objets/{code}/desactiver", post(desactiver))
        .route("/accords/objets/{code}/signature", post(regler_signature))
        .route("/accords/objets/{code}/usages", get(usages))
        .route(
            "/accords/objets/{code}/versions",
            get(historique).post(rediger),
        )
        .route("/accords/objets/{code}/versions/publier", post(publier))
        .route(
            "/accords/objets/{code}/versions/{numero}/relire",
            post(relire),
        )
        .route("/accords/objets/{code}/apercu/{profil}", get(apercu))
        .route(
            "/accords/objets/{code}/eleves/{eleve_id}/decisions",
            get(decisions),
        )
        // Décider, retirer, mes accords (FRM-113 à FRM-117) : le décideur est calculé.
        .route("/accords/mes", get(mes_accords))
        .route("/accords/decider", post(decider))
        .route("/accords/retirer", post(retirer))
        // Renouvellement de rentrée (FO8) : « reprendre mes choix de l'an dernier », campagne, suivi, revue du catalogue.
        .route("/accords/renouvellement", get(renouvellement_plan))
        .route(
            "/accords/renouvellement/reprendre",
            post(renouvellement_reprendre),
        )
        .route(
            "/accords/campagne",
            get(campagne_suivi).post(campagne_ouvrir),
        )
        .route("/accords/campagne/cloturer", post(campagne_cloturer))
        .route("/accords/campagne/relancer", post(campagne_relancer))
        // « Qui a consenti » et saisie d'une réponse reçue sur papier ou au guichet (FO3).
        .route(
            "/accords/objets/{code}/eleves/{eleve_id}/suivi",
            get(suivi_eleve),
        )
        .route("/accords/saisie", post(saisie_agent))
        .route("/accords/revue", get(revue_catalogue))
        // Cohérence accord ↔ usage (FO5) : tableau, contrôle, traitement, saisie d'un usage ; « où mes accords servent ».
        .route("/accords/coherence", get(coherence))
        .route("/accords/coherence/controler", post(coherence_controler))
        .route("/accords/coherence/{id}/traiter", post(coherence_traiter))
        .route("/accords/usages", post(usages_declarer))
        .route("/accords/usages/{id}/retirer", post(usage_retirer))
        .route("/accords/mes/usages", get(mes_usages))
        // Signature d'un accord qui exige une preuve (FO3).
        .route("/accords/signature/preparer", post(signature_preparer))
        .route("/accords/signature/conclure", post(signature_conclure))
        // Traductions des textes (FO8), saisies par l'établissement.
        .route("/accords/objets/{code}/traductions", get(traductions))
        .route(
            "/accords/objets/{code}/traductions/{langue}",
            post(traduire),
        )
        // Port `verifier` pour un acteur humain, et grille d'une classe.
        .route("/accords/verifier", post(verifier))
        .route("/classes/{classe_id}/autorisations", get(grille_classe))
        // Reprise de l'existant (rejouable).
        .route("/accords/reprise/formulaires", post(reprise_formulaires))
        .route(
            "/accords/reprise/consentements",
            post(reprise_consentements),
        )
}

async fn catalogue(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<EntreeCatalogue>>> {
    s.ent
        .accords_catalogue(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn objets(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ObjetAccord>>> {
    s.ent
        .accords_objets(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_objet(
    State(s): State<AppState>,
    se: EntSession,
    Json(n): Json<NouvelObjet>,
) -> Res<(StatusCode, Json<ObjetAccord>)> {
    s.ent
        .accords_creer_objet(se.etablissement_id, se.user_id, &se.role, n)
        .await
        .map(|o| (StatusCode::CREATED, Json(o)))
        .map_err(map_db)
}

async fn activer(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<Json<ObjetAccord>> {
    s.ent
        .accords_activer_objet(se.etablissement_id, se.user_id, &se.role, &code)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn desactiver(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<StatusCode> {
    s.ent
        .accords_desactiver_objet(se.etablissement_id, se.user_id, &se.role, &code)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SignatureReglage {
    exigee: bool,
}

async fn regler_signature(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<SignatureReglage>,
) -> Res<Json<ObjetAccord>> {
    s.ent
        .accords_regler_signature(se.etablissement_id, se.user_id, &se.role, &code, b.exigee)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn usages(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<Json<Vec<UsageAccord>>> {
    s.ent
        .accords_usages(se.etablissement_id, se.user_id, &se.role, &code)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn historique(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<Json<Vec<VersionAccord>>> {
    s.ent
        .accords_historique(se.etablissement_id, se.user_id, &se.role, &code)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn rediger(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(r): Json<RedactionVersion>,
) -> Res<Json<VersionAccord>> {
    s.ent
        .accords_rediger_version(se.etablissement_id, se.user_id, &se.role, &code, r)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Publication {
    /// `forme`, `fond` ou `restriction` ; absent : `fond` (prudence), sauf pour une première version.
    #[serde(default)]
    changement: Option<String>,
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    body: Option<Json<Publication>>,
) -> Res<Json<VersionAccord>> {
    let changement = body.and_then(|Json(p)| p.changement);
    s.ent
        .accords_publier_version(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            changement.as_deref(),
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn relire(
    State(s): State<AppState>,
    se: EntSession,
    Path((code, numero)): Path<(String, i32)>,
) -> Res<Json<VersionAccord>> {
    s.ent
        .accords_relire_version(se.etablissement_id, se.user_id, &se.role, &code, numero)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Serialize)]
struct Apercu {
    texte: String,
    usages: Vec<UsageAccord>,
    texte_provisoire: bool,
}

async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Path((code, profil)): Path<(String, String)>,
) -> Res<Json<Apercu>> {
    s.ent
        .accords_apercu(se.etablissement_id, se.user_id, &se.role, &code, &profil)
        .await
        .map(|(texte, usages, texte_provisoire)| {
            Json(Apercu {
                texte,
                usages,
                texte_provisoire,
            })
        })
        .map_err(map_db)
}

async fn decisions(
    State(s): State<AppState>,
    se: EntSession,
    Path((code, eleve_id)): Path<(String, Uuid)>,
) -> Res<Json<Vec<DecisionDetail>>> {
    s.ent
        .accords_lire_decisions(se.etablissement_id, se.user_id, &se.role, &code, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_accords(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MesAccordsSujet>>> {
    s.ent
        .accords_mes_accords(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn decider(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<DecisionSaisie>,
) -> Res<Json<MaDecision>> {
    s.ent
        .accords_decider(se.etablissement_id, se.user_id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct Retrait {
    objet_code: String,
    #[serde(default)]
    eleve_id: Option<Uuid>,
    /// Usages à retirer ; absent : tout l'accord.
    #[serde(default)]
    usages: Option<Vec<String>>,
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Json(r): Json<Retrait>,
) -> Res<Json<MaDecision>> {
    s.ent
        .accords_retirer(
            se.etablissement_id,
            se.user_id,
            &r.objet_code,
            r.eleve_id,
            r.usages,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn verifier(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<DemandeVerification>,
) -> Res<Json<Vec<VerdictSujet>>> {
    s.ent
        .accords_verifier_pour_acteur(se.etablissement_id, se.user_id, &se.role, &d)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct ParamsGrille {
    objet: String,
    usage: String,
}

async fn grille_classe(
    State(s): State<AppState>,
    se: EntSession,
    Path(classe_id): Path<Uuid>,
    Query(p): Query<ParamsGrille>,
) -> Res<Json<Vec<VerdictEleve>>> {
    s.ent
        .accords_verdicts_classe(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &p.objet,
            &p.usage,
            classe_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reprise_formulaires(State(s): State<AppState>, se: EntSession) -> Res<Json<BilanReprise>> {
    s.ent
        .accords_reprendre_formulaires(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn reprise_consentements(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<BilanReprise>> {
    s.ent
        .accords_reprendre_consentements_personnes(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------
// Renouvellement de rentrée (FO8)
// ---------------------------------------------------------------------------

async fn renouvellement_plan(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<PlanRenouvellement>> {
    s.ent
        .accords_renouvellement_plan(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn renouvellement_reprendre(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<ReprendreSaisie>,
) -> Res<Json<MaDecision>> {
    s.ent
        .accords_renouveler(se.etablissement_id, se.user_id, d)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Debug, Deserialize)]
struct OuvertureCampagne {
    #[serde(default)]
    message: Option<String>,
}

async fn campagne_ouvrir(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<OuvertureCampagne>,
) -> Res<(StatusCode, Json<CampagneVue>)> {
    s.ent
        .accords_campagne_ouvrir(se.etablissement_id, se.user_id, &se.role, b.message)
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn campagne_cloturer(State(s): State<AppState>, se: EntSession) -> Res<Json<CampagneVue>> {
    s.ent
        .accords_campagne_cloturer(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_suivi(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Option<SuiviCampagne>>> {
    s.ent
        .accords_campagne_suivi(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn campagne_relancer(State(s): State<AppState>, se: EntSession) -> Res<Json<RelanceBilan>> {
    s.ent
        .accords_campagne_relancer(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn suivi_eleve(
    State(s): State<AppState>,
    se: EntSession,
    Path((code, eleve_id)): Path<(String, Uuid)>,
) -> Res<Json<SuiviEleve>> {
    s.ent
        .accords_suivi_eleve(se.etablissement_id, se.user_id, &se.role, &code, eleve_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn saisie_agent(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<SaisieAgent>,
) -> Res<Json<MaDecision>> {
    s.ent
        .accords_saisir_agent(se.etablissement_id, se.user_id, &se.role, d)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn revue_catalogue(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RevueObjet>>> {
    s.ent
        .accords_revue_catalogue(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------
// Signature (FO3) et traductions (FO8)
// ---------------------------------------------------------------------------

async fn signature_preparer(
    State(s): State<AppState>,
    se: EntSession,
    Json(d): Json<DecisionSaisie>,
) -> Res<Json<DemandeSignatureVue>> {
    let moteur = MoteurDocuments::depuis_env();
    let acteur = Acteur {
        etablissement_id: se.etablissement_id,
        user_id: se.user_id,
        role: &se.role,
    };
    s.ent
        .accords_preparer_signature(&acteur, d, &moteur.moteur())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn signature_conclure(
    State(s): State<AppState>,
    se: EntSession,
    Json(c): Json<ConclusionSaisie>,
) -> Res<Json<MaDecision>> {
    s.ent
        .accords_conclure_signature(se.etablissement_id, se.user_id, c.demande_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn traductions(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
) -> Res<Json<TraductionsObjet>> {
    s.ent
        .accords_traductions(se.etablissement_id, se.user_id, &se.role, &code)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn traduire(
    State(s): State<AppState>,
    se: EntSession,
    Path((code, langue)): Path<(String, String)>,
    Json(t): Json<TraductionSaisie>,
) -> Res<StatusCode> {
    s.ent
        .accords_traduire(se.etablissement_id, se.user_id, &se.role, &code, &langue, t)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn coherence(State(s): State<AppState>, se: EntSession) -> Res<Json<CoherenceDto>> {
    s.ent
        .accords_coherence(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn coherence_controler(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<BilanControle>> {
    s.ent
        .accords_coherence_controler(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn coherence_traiter(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TraiterIncoherenceBody>,
) -> Res<StatusCode> {
    s.ent
        .accords_traiter_incoherence(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn usages_declarer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<DeclarerUsagesBody>,
) -> Res<Json<BilanDeclaration>> {
    s.ent
        .accords_declarer_classe(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn usage_retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .accords_retirer_usage(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn mes_usages(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<MonUsageDto>>> {
    s.ent
        .accords_mes_usages(se.etablissement_id, se.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}
