//! Routes de la brique discipline (socle 13, lot D1) : profil, catégories de faits, observations, incidents à
//! plusieurs personnes, file de traitement, suites par élève, rapports demandés, pièces, texte famille, retour au
//! déclarant, vues famille.
//!
//! L'autorité est `ent-db` (`discipline_d1.rs`, actions `discipline.*` du catalogue D-017). **Aucun contrôle de rôle
//! codé en dur ici** : une référence inexistante, d'un autre établissement ou sans droit donne la même réponse. Les
//! codes (rôle, lieu, gravité, nature…) sont lus par les listes fermées de `ent-discipline` : un code inconnu est un
//! 422, jamais une valeur par défaut silencieuse.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{DateTime, NaiveDate, Utc};
use ent_db::discipline_d1::{
    CategorieFait, DeclarerIncidentD1, IncidentDeLEleve, IncidentDeclare, IncidentVue, LigneFile,
    Observation, PersonneDeclaree, ProfilDiscipline, RapportAttendu,
    TexteFamilleVue,
};
use ent_db::ClientSession;
use ent_discipline::{
    CodeFait, FaitFamille, Gravite, LieuType, NaturePiece, NatureSuite, Origine, Precision,
    RetourDeclarant, RoleImplique, SensObservation,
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
        // Paramétrage (`discipline.parametrer`)
        .route("/discipline/profil", get(profil).put(definir_profil))
        .route(
            "/discipline/categories",
            get(categories).post(enregistrer_categorie),
        )
        // Observations (`discipline.observer`)
        .route("/discipline/observations", post(observer))
        .route(
            "/discipline/observations/{id}/retirer",
            post(retirer_observation),
        )
        .route(
            "/eleves/{id}/discipline/observations",
            get(observations_eleve),
        )
        // Incidents : déclaration (`incidents.declarer`), file et traitement (`discipline.incidents.traiter`)
        .route("/discipline/incidents", post(declarer))
        .route("/discipline/file", get(file))
        .route("/discipline/mes-declarations", get(mes_declarations))
        .route("/discipline/incidents/{id}", get(incident))
        .route(
            "/discipline/incidents/{id}/prise-en-charge",
            post(prendre_en_charge),
        )
        .route(
            "/discipline/incidents/{id}/personnes",
            post(ajouter_personne),
        )
        .route("/discipline/impliques/{id}/clore", post(clore_role))
        .route("/discipline/impliques/{id}/suites", post(decider_suite))
        .route(
            "/discipline/incidents/{id}/texte-famille",
            post(rediger_texte_famille),
        )
        .route(
            "/discipline/incidents/{id}/rapports",
            post(demander_rapport),
        )
        .route("/discipline/rapports/a-rendre", get(rapports_a_rendre))
        .route("/discipline/rapports/{id}/rendre", post(rendre_rapport))
        .route("/discipline/incidents/{id}/pieces", post(joindre_piece))
        .route("/discipline/incidents/{id}/clore", post(clore_incident))
        .route("/discipline/incidents/{id}/classer", post(classer_incident))
        .route("/discipline/incidents/{id}/fusionner", post(fusionner))
        .route("/eleves/{id}/discipline/incidents", get(incidents_eleve))
        // Famille (lien et `peut_voir_vs`)
        .route("/eleves/{id}/discipline/faits", get(faits_famille))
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

fn origine(session: &EntSession) -> Origine {
    match session.client {
        ClientSession::Mobile => Origine::Mobile,
        ClientSession::Web => Origine::Ecran,
    }
}

// ---------------------------------------------------------------------------------------------------------------
// Paramétrage
// ---------------------------------------------------------------------------------------------------------------

async fn profil(State(state): State<AppState>, session: EntSession) -> Res<Json<ProfilDiscipline>> {
    state
        .ent
        .discipline_profil_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ProfilEntree {
    cadre: String,
    delai_defense_jours: i16,
    jours_mode: String,
    delai_convocation_jours: i16,
    conseil_consultatif: bool,
    recours_interne: bool,
    exclusion_cours_alerte_minutes: i16,
}

async fn definir_profil(
    State(state): State<AppState>,
    session: EntSession,
    Json(p): Json<ProfilEntree>,
) -> Res<Json<ProfilDiscipline>> {
    let p = ProfilDiscipline {
        cadre: p.cadre,
        delai_defense_jours: p.delai_defense_jours,
        jours_mode: p.jours_mode,
        delai_convocation_jours: p.delai_convocation_jours,
        conseil_consultatif: p.conseil_consultatif,
        recours_interne: p.recours_interne,
        exclusion_cours_alerte_minutes: p.exclusion_cours_alerte_minutes,
    };
    state
        .ent
        .discipline_definir_profil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            p,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn categories(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<CategorieFait>>> {
    state
        .ent
        .discipline_categories_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct CategorieEntree {
    id: Option<Uuid>,
    code_scolia: String,
    libelle: String,
    #[serde(default = "vrai")]
    actif: bool,
    #[serde(default)]
    ordre: i16,
}

fn vrai() -> bool {
    true
}

async fn enregistrer_categorie(
    State(state): State<AppState>,
    session: EntSession,
    Json(c): Json<CategorieEntree>,
) -> Res<Json<CategorieFait>> {
    let code = lire("code_scolia", &c.code_scolia, CodeFait::parse)?;
    state
        .ent
        .discipline_enregistrer_categorie_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            c.id,
            code,
            &c.libelle,
            c.actif,
            c.ordre,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Observations
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct ObservationEntree {
    eleves: Vec<Uuid>,
    sens: String,
    categorie_id: Option<Uuid>,
    texte: String,
    /// Absent : réglage par défaut de l'établissement.
    visible_famille: Option<bool>,
    seance_ref: Option<Uuid>,
}

async fn observer(
    State(state): State<AppState>,
    session: EntSession,
    Json(o): Json<ObservationEntree>,
) -> Res<(StatusCode, Json<Vec<Observation>>)> {
    let sens = lire("sens", &o.sens, SensObservation::parse)?;
    state
        .ent
        .discipline_observer_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            &o.eleves,
            sens,
            o.categorie_id,
            &o.texte,
            o.visible_famille,
            o.seance_ref,
            origine(&session),
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer_observation(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_retirer_observation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn observations_eleve(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<Observation>>> {
    state
        .ent
        .discipline_observations_eleve_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Incidents
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct PersonneEntree {
    eleve_id: Option<Uuid>,
    personne_id: Option<Uuid>,
    externe: Option<String>,
    role: String,
    anonymat_motif: Option<String>,
}

impl PersonneEntree {
    fn lire(self) -> Res<PersonneDeclaree> {
        Ok(PersonneDeclaree {
            eleve_id: self.eleve_id,
            personne_id: self.personne_id,
            externe: self.externe,
            role: lire("role", &self.role, RoleImplique::parse)?,
            anonymat_motif: self.anonymat_motif,
        })
    }
}

#[derive(Deserialize)]
struct DeclarationEntree {
    survenu_le: DateTime<Utc>,
    #[serde(default = "precision_exacte")]
    precision: String,
    lieu_type: String,
    lieu_texte: Option<String>,
    seance_ref: Option<Uuid>,
    faits_internes: String,
    mesures_immediates: Option<String>,
    #[serde(default = "gravite_ordinaire")]
    gravite: String,
    #[serde(default)]
    categories: Vec<Uuid>,
    personnes: Vec<PersonneEntree>,
}

fn precision_exacte() -> String {
    Precision::TOUS[0].code().to_string()
}

fn gravite_ordinaire() -> String {
    Gravite::TOUS[0].code().to_string()
}

async fn declarer(
    State(state): State<AppState>,
    session: EntSession,
    Json(d): Json<DeclarationEntree>,
) -> Res<(StatusCode, Json<IncidentDeclare>)> {
    let personnes = d
        .personnes
        .into_iter()
        .map(PersonneEntree::lire)
        .collect::<Res<Vec<_>>>()?;
    let cmd = DeclarerIncidentD1 {
        etablissement_id: session.etablissement_id,
        survenu_le: d.survenu_le,
        precision: lire("precision", &d.precision, Precision::parse)?,
        lieu_type: lire("lieu_type", &d.lieu_type, LieuType::parse)?,
        lieu_texte: d.lieu_texte,
        seance_ref: d.seance_ref,
        faits_internes: d.faits_internes,
        mesures_immediates: d.mesures_immediates,
        gravite: lire("gravite", &d.gravite, Gravite::parse)?,
        categories: d.categories,
        personnes,
        origine: origine(&session),
    };
    state
        .ent
        .discipline_declarer_incident_for_actor(session.user_id, &session.role, cmd)
        .await
        .map(|i| (StatusCode::CREATED, Json(i)))
        .map_err(map_db)
}

async fn file(State(state): State<AppState>, session: EntSession) -> Res<Json<Vec<LigneFile>>> {
    state
        .ent
        .discipline_file_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_declarations(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<RetourDeclarant>>> {
    state
        .ent
        .discipline_mes_declarations_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn incident(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<IncidentVue>> {
    state
        .ent
        .discipline_incident_for_actor(session.etablissement_id, session.user_id, &session.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize, Default)]
struct PriseEntree {
    implique_id: Option<Uuid>,
}

async fn prendre_en_charge(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<PriseEntree>>,
) -> Res<StatusCode> {
    let implique_id = body.map(|Json(b)| b).unwrap_or_default().implique_id;
    state
        .ent
        .discipline_prendre_en_charge_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            implique_id,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn ajouter_personne(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PersonneEntree>,
) -> Res<(StatusCode, Json<Value>)> {
    let p = p.lire()?;
    state
        .ent
        .discipline_ajouter_personne_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            p,
        )
        .await
        .map(|iid| (StatusCode::CREATED, Json(json!({ "implique_id": iid }))))
        .map_err(map_db)
}

#[derive(Deserialize, Default)]
struct ClotureRoleEntree {
    /// Nouveau rôle (requalification) ; absent : la personne est retirée de l'incident.
    nouveau_role: Option<String>,
}

async fn clore_role(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    body: Option<Json<ClotureRoleEntree>>,
) -> Res<Json<Value>> {
    let b = body.map(|Json(b)| b).unwrap_or_default();
    let nouveau = match b.nouveau_role.as_deref() {
        Some(c) => Some(lire("nouveau_role", c, RoleImplique::parse)?),
        None => None,
    };
    state
        .ent
        .discipline_clore_role_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            nouveau,
        )
        .await
        .map(|iid| Json(json!({ "implique_id": iid })))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SuiteEntree {
    nature: String,
    motif: Option<String>,
    objet_id: Option<Uuid>,
}

async fn decider_suite(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(s): Json<SuiteEntree>,
) -> Res<(StatusCode, Json<Value>)> {
    let nature = lire("nature", &s.nature, NatureSuite::parse)?;
    state
        .ent
        .discipline_decider_suite_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            nature,
            s.motif.as_deref(),
            s.objet_id,
        )
        .await
        .map(|sid| (StatusCode::CREATED, Json(json!({ "suite_id": sid }))))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct TexteFamilleEntree {
    /// Absent : texte commun aux familles de l'incident.
    implique_id: Option<Uuid>,
    texte: String,
}

async fn rediger_texte_famille(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TexteFamilleEntree>,
) -> Res<(StatusCode, Json<TexteFamilleVue>)> {
    state
        .ent
        .discipline_rediger_texte_famille_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            t.implique_id,
            &t.texte,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RapportEntree {
    agent_user_id: Uuid,
    echeance: NaiveDate,
}

async fn demander_rapport(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RapportEntree>,
) -> Res<(StatusCode, Json<Value>)> {
    state
        .ent
        .discipline_demander_rapport_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            r.agent_user_id,
            r.echeance,
        )
        .await
        .map(|rid| (StatusCode::CREATED, Json(json!({ "rapport_id": rid }))))
        .map_err(map_db)
}

async fn rapports_a_rendre(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<RapportAttendu>>> {
    state
        .ent
        .discipline_rapports_a_rendre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct TexteEntree {
    texte: String,
}

async fn rendre_rapport(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TexteEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_rendre_rapport_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &t.texte,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PieceEntree {
    document_id: Uuid,
    nature: String,
}

async fn joindre_piece(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PieceEntree>,
) -> Res<(StatusCode, Json<Value>)> {
    let nature = lire("nature", &p.nature, NaturePiece::parse)?;
    state
        .ent
        .discipline_joindre_piece_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            p.document_id,
            nature,
        )
        .await
        .map(|pid| (StatusCode::CREATED, Json(json!({ "piece_id": pid }))))
        .map_err(map_db)
}

async fn clore_incident(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_clore_incident_for_actor(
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
struct MotifEntree {
    motif: String,
}

async fn classer_incident(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_classer_incident_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &m.motif,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct FusionEntree {
    /// L'incident qui absorbe celui du chemin.
    dans: Uuid,
}

async fn fusionner(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(f): Json<FusionEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_fusionner_incidents_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            f.dans,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn incidents_eleve(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<IncidentDeLEleve>>> {
    state
        .ent
        .discipline_incidents_eleve_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Famille
// ---------------------------------------------------------------------------------------------------------------

async fn faits_famille(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<FaitFamille>>> {
    state
        .ent
        .discipline_faits_famille_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}
