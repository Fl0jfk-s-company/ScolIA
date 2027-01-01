//! Routes du lot D2 du socle 13 : punitions scolaires, retenues (gabarits, séances, affectation, liste et pointage),
//! exclusions ponctuelles de cours, confiscations, contestations et vues famille.
//!
//! L'autorité est `ent-db` (`discipline_d2.rs`, actions `discipline.*` du catalogue D-017, dont
//! `discipline.retenues.gerer`). **Aucun contrôle de rôle codé en dur ici** : une référence inexistante, d'un autre
//! établissement ou sans droit donne la même réponse. Les codes (nature, présence, objet, remise, issue…) sont lus par
//! les listes fermées de `ent-discipline` : un code inconnu est un 422, jamais une valeur par défaut silencieuse.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, NaiveTime};
use ent_db::discipline_d2::{
    BilanGeneration, BilanReport, Confiscation, Contestation, DonnerPunitions, ExclureDuCours,
    ExclusionVue, GabaritRetenue, ListeRetenue, NouveauGabarit, NouvelleSeance, Pointage,
    PunitionASuivre, PunitionDonnee, PunitionFamille, PunitionVue, SeanceRetenue, TypePunition,
};
use ent_db::ClientSession;
use ent_discipline::{
    Accompagnement, Alerte, IssueContestation, NaturePunition, ObjetConfisque, Origine,
    PresenceRetenue, RemisePrevue,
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
        // Catalogue des punitions (`discipline.parametrer` pour écrire)
        .route(
            "/discipline/punitions/types",
            get(types_punition).post(enregistrer_type),
        )
        // Punitions (`discipline.punitions.donner`, suivi `discipline.retenues.gerer`)
        .route("/discipline/punitions", post(donner))
        .route("/discipline/punitions/miennes", get(mes_punitions))
        .route("/discipline/punitions/a-suivre", get(a_suivre))
        .route("/discipline/punitions/{id}/effectuee", post(effectuee))
        .route("/discipline/punitions/{id}/annuler", post(annuler))
        .route("/discipline/punitions/{id}/lever", post(lever))
        .route("/discipline/punitions/{id}/retenue", post(affecter))
        .route("/eleves/{id}/discipline/punitions", get(punitions_eleve))
        // Retenues (`discipline.retenues.gerer` ; le surveillant pointe sa séance)
        .route(
            "/discipline/retenues/gabarits",
            get(gabarits).post(creer_gabarit),
        )
        .route(
            "/discipline/retenues/gabarits/{id}/actif",
            post(activer_gabarit),
        )
        .route(
            "/discipline/retenues/seances",
            get(planning).post(creer_seance),
        )
        .route("/discipline/retenues/generer", post(generer))
        .route(
            "/discipline/retenues/seances/{id}",
            get(liste).put(modifier_seance),
        )
        .route("/discipline/retenues/seances/{id}/pointer", post(pointer))
        .route("/discipline/retenues/seances/{id}/clore", post(clore))
        .route(
            "/discipline/retenues/seances/{id}/annuler",
            post(annuler_seance),
        )
        // Exclusion ponctuelle de cours (depuis l'appel uniquement)
        .route("/appels/{id}/discipline/exclusion", post(exclure_du_cours))
        .route("/appels/{id}/discipline/appel-vie-scolaire", post(appeler_vie_scolaire))
        .route("/discipline/exclusions", get(exclusions_du_jour))
        .route(
            "/discipline/exclusions/{id}/arrivee",
            post(confirmer_arrivee),
        )
        .route("/discipline/exclusions/{id}/rapport", post(rapport))
        // Confiscations
        .route(
            "/discipline/confiscations",
            get(non_rendus).post(confisquer),
        )
        .route("/discipline/confiscations/{id}/rendre", post(rendre))
        // Contestations (famille) et réponses (`discipline.gerer`)
        .route("/discipline/contestations", get(contestations))
        .route("/discipline/contestations/{id}", get(contestation_famille))
        .route("/discipline/contestations/{id}/repondre", post(repondre))
        .route("/discipline/punitions/{id}/contester", post(contester))
        // Famille (lien et `peut_voir_vs`)
        .route(
            "/eleves/{id}/discipline/punitions-famille",
            get(punitions_famille),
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

fn origine(session: &EntSession) -> Origine {
    match session.client {
        ClientSession::Mobile => Origine::Mobile,
        ClientSession::Web => Origine::Ecran,
    }
}

fn canal(session: &EntSession) -> &'static str {
    match session.client {
        ClientSession::Web => "web",
        _ => "mobile",
    }
}

fn vrai() -> bool {
    true
}

// ---------------------------------------------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------------------------------------------

async fn types_punition(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<TypePunition>>> {
    state
        .ent
        .discipline_types_punition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct TypeEntree {
    id: Option<Uuid>,
    nature: String,
    libelle: String,
    duree_defaut_minutes: Option<i16>,
    #[serde(default = "vrai")]
    actif: bool,
    #[serde(default)]
    ordre: i16,
}

async fn enregistrer_type(
    State(state): State<AppState>,
    session: EntSession,
    Json(t): Json<TypeEntree>,
) -> Res<Json<TypePunition>> {
    let nature = lire("nature", &t.nature, NaturePunition::parse)?;
    state
        .ent
        .discipline_enregistrer_type_punition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            t.id,
            nature,
            &t.libelle,
            t.duree_defaut_minutes,
            t.actif,
            t.ordre,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Punitions
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct EleveMotif {
    eleve_id: Uuid,
    /// Motif écrit pour la famille (RG-34), propre à chaque élève (R-DS1).
    motif_famille: String,
}

#[derive(Deserialize)]
struct DonnerEntree {
    type_id: Uuid,
    eleves: Vec<EleveMotif>,
    motif_interne: Option<String>,
    travail: Option<String>,
    echeance: Option<NaiveDate>,
    duree_minutes: Option<i16>,
    incident_id: Option<Uuid>,
    seance_id: Option<Uuid>,
}

async fn donner(
    State(state): State<AppState>,
    session: EntSession,
    Json(d): Json<DonnerEntree>,
) -> Res<(StatusCode, Json<Vec<PunitionDonnee>>)> {
    let cmd = DonnerPunitions {
        etablissement_id: session.etablissement_id,
        type_id: d.type_id,
        eleves: d
            .eleves
            .into_iter()
            .map(|e| (e.eleve_id, e.motif_famille))
            .collect(),
        motif_interne: d.motif_interne,
        travail: d.travail,
        echeance: d.echeance,
        duree_minutes: d.duree_minutes,
        incident_id: d.incident_id,
        seance_id: d.seance_id,
        origine: origine(&session),
    };
    state
        .ent
        .discipline_donner_punitions_for_actor(session.user_id, &session.role, cmd)
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn mes_punitions(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<PunitionVue>>> {
    state
        .ent
        .discipline_mes_punitions_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn a_suivre(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<PunitionASuivre>>> {
    state
        .ent
        .discipline_punitions_a_suivre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn effectuee(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_punition_effectuee_for_actor(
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

async fn annuler_ou_lever(
    state: AppState,
    session: EntSession,
    id: Uuid,
    lever: bool,
    motif: &str,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_annuler_ou_lever_punition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            lever,
            motif,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn annuler(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifEntree>,
) -> Res<StatusCode> {
    annuler_ou_lever(state, session, id, false, &m.motif).await
}

async fn lever(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<MotifEntree>,
) -> Res<StatusCode> {
    annuler_ou_lever(state, session, id, true, &m.motif).await
}

#[derive(Deserialize)]
struct AffecterEntree {
    seance_id: Uuid,
    /// Préavis de moins de deux jours ouvrés accepté explicitement (S-1305), tracé.
    #[serde(default)]
    preavis_court: bool,
}

async fn affecter(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AffecterEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_affecter_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            a.seance_id,
            a.preavis_court,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

async fn punitions_eleve(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<PunitionVue>>> {
    state
        .ent
        .discipline_punitions_eleve_for_actor(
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
// Retenues
// ---------------------------------------------------------------------------------------------------------------

async fn gabarits(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<GabaritRetenue>>> {
    state
        .ent
        .discipline_gabarits_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct GabaritEntree {
    libelle: String,
    jour_semaine: i16,
    heure_debut: NaiveTime,
    heure_fin: NaiveTime,
    salle_id: Option<Uuid>,
    lieu_texte: Option<String>,
    surveillant_user_id: Option<Uuid>,
    capacite: i16,
}

async fn creer_gabarit(
    State(state): State<AppState>,
    session: EntSession,
    Json(g): Json<GabaritEntree>,
) -> Res<(StatusCode, Json<GabaritRetenue>)> {
    let g = NouveauGabarit {
        libelle: g.libelle,
        jour_semaine: g.jour_semaine,
        heure_debut: g.heure_debut,
        heure_fin: g.heure_fin,
        salle_id: g.salle_id,
        lieu_texte: g.lieu_texte,
        surveillant_user_id: g.surveillant_user_id,
        capacite: g.capacite,
    };
    state
        .ent
        .discipline_creer_gabarit_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            g,
        )
        .await
        .map(|g| (StatusCode::CREATED, Json(g)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ActifEntree {
    actif: bool,
}

async fn activer_gabarit(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<ActifEntree>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_activer_gabarit_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            a.actif,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn planning(
    State(state): State<AppState>,
    session: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<SeanceRetenue>>> {
    state
        .ent
        .discipline_planning_retenues_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            p.du,
            p.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SeanceEntree {
    jour: NaiveDate,
    heure_debut: NaiveTime,
    heure_fin: NaiveTime,
    salle_id: Option<Uuid>,
    lieu_texte: Option<String>,
    surveillant_user_id: Option<Uuid>,
    capacite: i16,
}

async fn creer_seance(
    State(state): State<AppState>,
    session: EntSession,
    Json(s): Json<SeanceEntree>,
) -> Res<(StatusCode, Json<SeanceRetenue>)> {
    let s = NouvelleSeance {
        jour: s.jour,
        heure_debut: s.heure_debut,
        heure_fin: s.heure_fin,
        salle_id: s.salle_id,
        lieu_texte: s.lieu_texte,
        surveillant_user_id: s.surveillant_user_id,
        capacite: s.capacite,
    };
    state
        .ent
        .discipline_creer_seance_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            s,
        )
        .await
        .map(|s| (StatusCode::CREATED, Json(s)))
        .map_err(map_db)
}

async fn generer(
    State(state): State<AppState>,
    session: EntSession,
    Json(p): Json<Periode>,
) -> Res<Json<BilanGeneration>> {
    state
        .ent
        .discipline_generer_seances_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            p.du,
            p.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn liste(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ListeRetenue>> {
    state
        .ent
        .discipline_liste_retenue_for_actor(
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
struct ModifierSeanceEntree {
    surveillant_user_id: Option<Uuid>,
    capacite: i16,
}

async fn modifier_seance(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(m): Json<ModifierSeanceEntree>,
) -> Res<Json<SeanceRetenue>> {
    state
        .ent
        .discipline_modifier_seance_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            m.surveillant_user_id,
            m.capacite,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PointageEntree {
    punition_id: Uuid,
    presence: String,
    travail_rendu: Option<bool>,
}

#[derive(Deserialize)]
struct PointerEntree {
    lignes: Vec<PointageEntree>,
}

async fn pointer(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PointerEntree>,
) -> Res<Json<Value>> {
    let mut lignes = Vec::with_capacity(p.lignes.len());
    for l in p.lignes {
        lignes.push(Pointage {
            punition_id: l.punition_id,
            presence: lire("presence", &l.presence, PresenceRetenue::parse)?,
            travail_rendu: l.travail_rendu,
        });
    }
    state
        .ent
        .discipline_pointer_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &lignes,
            origine(&session),
        )
        .await
        .map(|n| Json(json!({ "pointees": n })))
        .map_err(map_db)
}

async fn clore(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_clore_seance_retenue_for_actor(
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
struct AnnulerSeanceEntree {
    motif: String,
    /// Séance vers laquelle reporter les élèves (sinon leurs punitions reviennent « à planifier »).
    report_vers: Option<Uuid>,
}

async fn annuler_seance(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AnnulerSeanceEntree>,
) -> Res<Json<BilanReport>> {
    state
        .ent
        .discipline_annuler_seance_retenue_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &a.motif,
            a.report_vers,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Exclusion ponctuelle de cours
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct ExclusionEntree {
    eleve_id: Uuid,
    type_id: Option<Uuid>,
    motif_famille: String,
    motif_interne: Option<String>,
    /// Travail donné à faire pendant l'exclusion : obligatoire (RG-34).
    travail: String,
    accompagne_par: String,
}

async fn exclure_du_cours(
    State(state): State<AppState>,
    session: EntSession,
    Path(appel_id): Path<Uuid>,
    Json(e): Json<ExclusionEntree>,
) -> Res<(StatusCode, Json<PunitionDonnee>)> {
    let cmd = ExclureDuCours {
        etablissement_id: session.etablissement_id,
        appel_id,
        eleve_id: e.eleve_id,
        type_id: e.type_id,
        motif_famille: e.motif_famille,
        motif_interne: e.motif_interne,
        travail: e.travail,
        accompagne_par: lire("accompagne_par", &e.accompagne_par, Accompagnement::parse)?,
        canal: canal(&session).to_string(),
        origine: origine(&session),
    };
    state
        .ent
        .discipline_exclure_du_cours_for_actor(session.user_id, &session.role, cmd)
        .await
        .map(|p| (StatusCode::CREATED, Json(p)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct AppelVieScolaireEntree {
    eleve_id: Option<Uuid>,
    lieu: String,
}

async fn appeler_vie_scolaire(
    State(state): State<AppState>,
    session: EntSession,
    Path(appel_id): Path<Uuid>,
    Json(e): Json<AppelVieScolaireEntree>,
) -> Res<Json<serde_json::Value>> {
    state
        .ent
        .discipline_appel_vie_scolaire_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            appel_id,
            e.eleve_id,
            &e.lieu,
        )
        .await
        .map(|n| Json(serde_json::json!({ "prevenus": n })))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Jour {
    jour: NaiveDate,
}

async fn exclusions_du_jour(
    State(state): State<AppState>,
    session: EntSession,
    Query(j): Query<Jour>,
) -> Res<Json<Vec<ExclusionVue>>> {
    state
        .ent
        .discipline_exclusions_du_jour_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j.jour,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn confirmer_arrivee(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    state
        .ent
        .discipline_confirmer_arrivee_for_actor(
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
struct TexteEntree {
    texte: String,
}

async fn rapport(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TexteEntree>,
) -> Res<Json<Vec<Alerte>>> {
    state
        .ent
        .discipline_rapport_exclusion_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &t.texte,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Confiscations
// ---------------------------------------------------------------------------------------------------------------

async fn non_rendus(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<Confiscation>>> {
    state
        .ent
        .discipline_objets_non_rendus_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ConfiscationEntree {
    eleve_id: Uuid,
    objet: String,
    description: Option<String>,
    remise_prevue: String,
    incident_id: Option<Uuid>,
}

async fn confisquer(
    State(state): State<AppState>,
    session: EntSession,
    Json(c): Json<ConfiscationEntree>,
) -> Res<(StatusCode, Json<Confiscation>)> {
    let objet = lire("objet", &c.objet, ObjetConfisque::parse)?;
    let remise = lire("remise_prevue", &c.remise_prevue, RemisePrevue::parse)?;
    state
        .ent
        .discipline_confisquer_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            c.eleve_id,
            objet,
            c.description.as_deref(),
            remise,
            c.incident_id,
            origine(&session),
        )
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RendreEntree {
    rendu_a: String,
}

async fn rendre(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RendreEntree>,
) -> Res<StatusCode> {
    let rendu_a = lire("rendu_a", &r.rendu_a, RemisePrevue::parse)?;
    state
        .ent
        .discipline_rendre_objet_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            rendu_a,
        )
        .await
        .map(|_| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Contestations et famille
// ---------------------------------------------------------------------------------------------------------------

async fn contester(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(t): Json<TexteEntree>,
) -> Res<(StatusCode, Json<Contestation>)> {
    state
        .ent
        .discipline_contester_punition_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            &t.texte,
        )
        .await
        .map(|c| (StatusCode::CREATED, Json(c)))
        .map_err(map_db)
}

async fn contestations(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<Contestation>>> {
    state
        .ent
        .discipline_contestations_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn contestation_famille(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Contestation>> {
    state
        .ent
        .discipline_contestation_famille_for_actor(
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
struct ReponseEntree {
    issue: String,
    reponse: String,
}

async fn repondre(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ReponseEntree>,
) -> Res<Json<Contestation>> {
    let issue = lire("issue", &r.issue, IssueContestation::parse)?;
    state
        .ent
        .discipline_repondre_contestation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            issue,
            &r.reponse,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn punitions_famille(
    State(state): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
) -> Res<Json<Vec<PunitionFamille>>> {
    state
        .ent
        .discipline_punitions_famille_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            eleve_id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[cfg(test)]
mod tests_contrat_mobile {
    use chrono::TimeZone;
    use ent_db::discipline_d2::{PunitionASuivre, PunitionVue};
    use std::path::PathBuf;
    use uuid::Uuid;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/mes_punitions/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    fn le(j: u32) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc.with_ymd_and_hms(2026, 12, j, 8, 0, 0).unwrap()
    }

    #[test]
    fn fixtures_punitions_identiques_aux_types() {
        let p = PunitionVue {
            id: Uuid::from_u128(1),
            numero: "P-2026-001".into(),
            eleve_id: Uuid::from_u128(2),
            eleve_nom: "Lina Durand".into(),
            type_id: Uuid::from_u128(3),
            type_libelle: "Devoir supplémentaire".into(),
            nature: "devoir".into(),
            incident_id: None,
            motif_famille: Some("Bavardages répétés".into()),
            motif_interne: None,
            controle_interne: "conforme".into(),
            travail: Some("Exercices 3 et 4".into()),
            echeance: chrono::NaiveDate::from_ymd_opt(2027, 1, 5),
            duree_minutes: None,
            donnee_par: Some(Uuid::from_u128(4)),
            donnee_le: le(14),
            fait_constate: true,
            etat: "donnee".into(),
            etat_motif: None,
            seance_id: None,
            seance_debut: None,
            seance_fin: None,
            seance_lieu: None,
        };
        verifier(
            "miennes",
            "GET /discipline/punitions/miennes",
            200,
            serde_json::to_value(vec![p]).unwrap(),
        );
        let s = PunitionASuivre {
            punition_id: Uuid::from_u128(5),
            numero: "P-2026-002".into(),
            eleve_id: Uuid::from_u128(2),
            eleve_nom: "Durand Lina".into(),
            nature: "retenue".into(),
            etat: "non_effectuee".into(),
            donnee_le: le(7),
            derniere_presence: Some("absent".into()),
        };
        verifier(
            "a_suivre",
            "GET /discipline/punitions/a-suivre",
            200,
            serde_json::to_value(vec![s]).unwrap(),
        );
        verifier(
            "effectuee",
            "POST /discipline/punitions/{id}/effectuee",
            204,
            serde_json::Value::Null,
        );
    }
}

#[cfg(test)]
mod tests_contrat_mobile_confiscations {
    use chrono::TimeZone;
    use ent_db::discipline_d2::Confiscation;
    use std::path::PathBuf;
    use uuid::Uuid;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/confiscations/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_confiscations_identiques_aux_types() {
        let c = Confiscation {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::from_u128(2),
            eleve_nom: "Lina Durand".into(),
            objet: "telephone".into(),
            description: Some("Coque bleue".into()),
            incident_id: None,
            remise_prevue: "famille".into(),
            confisque_par: Uuid::from_u128(4),
            confisque_le: chrono::Utc
                .with_ymd_and_hms(2026, 12, 14, 9, 30, 0)
                .unwrap(),
            rendu_a: None,
            rendu_le: None,
        };
        verifier(
            "liste",
            "GET /discipline/confiscations",
            200,
            serde_json::to_value(vec![c.clone()]).unwrap(),
        );
        verifier(
            "confisquer",
            "POST /discipline/confiscations",
            201,
            serde_json::to_value(c).unwrap(),
        );
        verifier(
            "rendre",
            "POST /discipline/confiscations/{id}/rendre",
            204,
            serde_json::Value::Null,
        );
    }
}
