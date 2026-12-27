//! Personnels, lot P8 : préparation de l'année suivante (PRS-51, PRS-127 à PRS-132).
//!
//! Vœux de service, scénarios et propositions de répartition, publication prévisionnelle, service dû, état de service,
//! rémunération indicative des missions. Jamais de grade, d'échelon ni de montant (R-P11) ; jamais d'élève (R-P17).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Composantes du service dû : code, libellé.
pub const COMPOSANTES_SERVICE: &[(&str, &str)] = &[
    ("decharge", "Décharge"),
    ("reduction", "Réduction de service"),
    ("complement_ailleurs", "Complément de service ailleurs"),
    ("ponderation", "Pondération"),
    ("autre", "Autre"),
];

/// Rémunération indicative d'une mission : code, libellé.
pub const REMUNERATIONS_MISSION: &[(&str, &str)] = &[
    ("aucune", "Aucune"),
    ("imp", "Indemnité pour mission particulière"),
    (
        "part_modulable_pp",
        "Part modulable de professeur principal",
    ),
    ("pacte", "Pacte enseignant"),
    ("hse", "Heures supplémentaires effectives"),
    ("ogec", "Payée par l'établissement"),
    ("autre", "Autre"),
];

pub const UNITES_REMUNERATION: &[(&str, &str)] = &[
    ("heures", "Heures"),
    ("taux", "Taux"),
    ("forfait", "Forfait"),
];

pub const ETATS_SCENARIO: &[(&str, &str)] = &[
    ("brouillon", "Brouillon"),
    ("propose", "Proposé"),
    ("retenu", "Retenu"),
    ("ecarte", "Écarté"),
];

/// Libellé d'un code dans l'une des listes de ce module ; le code lui-même s'il est inconnu.
pub fn libelle_code(liste: &[(&'static str, &'static str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

// ───────────────────────────── Vœux (PRS-127) ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReferenceDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneVoeuxDto {
    pub annee_id: Uuid,
    pub annee: String,
    pub ouverte_du: NaiveDate,
    pub ouverte_au: NaiveDate,
    pub consigne: Option<String>,
    /// Dépôt possible aujourd'hui (jour de l'établissement).
    pub ouverte: bool,
}

/// `PUT /personnels/voeux/{annee}/campagne`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct OuvrirCampagneBody {
    pub ouverte_du: NaiveDate,
    pub ouverte_au: NaiveDate,
    #[serde(default)]
    pub consigne: Option<String>,
}

/// `PUT /mes-voeux/{annee}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DeposerVoeuxBody {
    #[serde(default)]
    pub niveau_ids: Vec<Uuid>,
    #[serde(default)]
    pub matiere_ids: Vec<Uuid>,
    #[serde(default)]
    pub options: Option<String>,
    #[serde(default)]
    pub heures_sup_acceptees: Option<f64>,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuDto {
    pub agent_id: Uuid,
    pub agent: String,
    pub niveaux: Vec<ReferenceDto>,
    pub matieres: Vec<ReferenceDto>,
    pub options: Option<String>,
    pub heures_sup_acceptees: Option<f64>,
    pub commentaire: Option<String>,
    pub depose_le: DateTime<Utc>,
}

/// `GET /mes-voeux` : les campagnes à venir ou ouvertes, avec les choix possibles et ma réponse.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MesVoeuxDto {
    pub campagnes: Vec<MaCampagneDto>,
    /// Disciplines que je coordonne : j'en lis les vœux et j'en propose la répartition.
    #[serde(default)]
    pub disciplines: Vec<String>,
    pub niveaux: Vec<ReferenceDto>,
    pub matieres: Vec<ReferenceDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaCampagneDto {
    pub campagne: CampagneVoeuxDto,
    pub mon_voeu: Option<VoeuDto>,
}

/// `GET /personnels/voeux/{annee}` : la direction voit tout, le coordinateur sa discipline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoeuxDto {
    pub campagne: Option<CampagneVoeuxDto>,
    pub voeux: Vec<VoeuDto>,
    /// Enseignants en poste qui n'ont pas encore répondu (même périmètre que les vœux).
    pub sans_reponse: Vec<ReferenceDto>,
    /// L'appelant peut ouvrir et dater la campagne.
    pub peut_ouvrir: bool,
}

// ───────────────────────────── Scénarios et propositions (PRS-51, PRS-128) ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenarioResumeDto {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nom: String,
    pub note: Option<String>,
    /// Présente : proposition d'un coordinateur pour sa discipline.
    pub discipline_code: Option<String>,
    pub propose_par: Option<String>,
    pub etat: String,
    pub motif_arbitrage: Option<String>,
    pub services: i64,
    pub sans_titulaire: i64,
    /// L'appelant peut encore le modifier.
    pub modifiable: bool,
}

/// `GET /personnels/scenarios/{annee}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenariosDto {
    pub annee: String,
    pub scenarios: Vec<ScenarioResumeDto>,
    /// L'appelant arbitre (direction) ; sinon il propose pour ses disciplines.
    pub arbitre: bool,
    pub mes_disciplines: Vec<String>,
}

/// `POST /personnels/scenarios/{annee}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CreerScenarioBody {
    pub nom: String,
    #[serde(default)]
    pub note: Option<String>,
    /// Obligatoire pour un coordinateur, interdit à la direction.
    #[serde(default)]
    pub discipline_code: Option<String>,
    /// Repartir d'un scénario existant ; sinon de la répartition actuelle.
    #[serde(default)]
    pub copie_de: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneScenarioDto {
    pub service_id: Uuid,
    /// Classe ou groupe.
    pub cible: String,
    pub matiere: String,
    pub heures_service: Option<f64>,
    pub agent_id: Option<Uuid>,
    pub agent: Option<String>,
    pub heures_hebdo: Option<f64>,
    /// Titulaire de la répartition actuelle, s'il diffère du scénario.
    pub titulaire_actuel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChargeScenarioDto {
    pub agent_id: Uuid,
    pub agent: String,
    pub heures: f64,
    pub heures_dues: Option<f64>,
    pub heures_sup_acceptees: Option<f64>,
}

/// `GET /personnels/scenarios/detail/{id}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenarioDto {
    pub resume: ScenarioResumeDto,
    pub lignes: Vec<LigneScenarioDto>,
    pub charges: Vec<ChargeScenarioDto>,
    /// Agents que l'on peut choisir.
    pub agents: Vec<ReferenceDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LigneScenarioBody {
    pub service_id: Uuid,
    /// Absent : ce service reste sans titulaire.
    #[serde(default)]
    pub agent_id: Option<Uuid>,
    #[serde(default)]
    pub heures_hebdo: Option<f64>,
}

/// `PUT /personnels/scenarios/detail/{id}` : les lignes données remplacent celles de mêmes services.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ModifierScenarioBody {
    #[serde(default)]
    pub lignes: Vec<LigneScenarioBody>,
}

/// `POST /personnels/scenarios/detail/{id}/arbitrage`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArbitrerScenarioBody {
    pub retenir: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

/// Ce que retenir un scénario a changé dans la répartition.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ArbitrageDto {
    pub etat: String,
    pub titulaires_poses: i64,
    pub titulaires_retires: i64,
    pub inchanges: i64,
}

// ───────────────────────────── Publication prévisionnelle (PRS-129) ─────────────────────────────

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublicationPrevisionDto {
    pub annee_id: Uuid,
    pub publiee_le: Option<DateTime<Utc>>,
    /// Enseignants prévenus par la publication demandée ; à défaut, enseignants ayant au moins un cours prévu.
    pub enseignants: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CoursPrevuDto {
    pub service_id: Uuid,
    pub libelle: String,
    pub heures_hebdo: Option<f64>,
    /// `inchange`, `ajoute`, `modifie`, `retire` depuis la publication.
    pub changement: String,
}

/// `GET /ma-prevision` : mes cours de l'année à venir. Prévisionnel, sans élèves.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaPrevisionDto {
    pub annee_id: Uuid,
    pub annee: String,
    pub publiee_le: DateTime<Utc>,
    pub cours: Vec<CoursPrevuDto>,
    pub heures: f64,
}

// ───────────────────────────── Service dû et état de service (PRS-130, PRS-131) ─────────────────────────────

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ComposanteServiceDto {
    pub nature: String,
    pub libelle: String,
    pub heures: f64,
}

/// `PUT /personnels/service-du/{annee}/{agent}`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ServiceDuBody {
    pub obligation_hebdo: f64,
    #[serde(default)]
    pub composantes: Vec<ComposanteServiceDto>,
}

/// Calcul du service d'un agent. Aucun grade, aucun montant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceDuDto {
    pub agent_id: Uuid,
    pub agent: String,
    /// `false` : aucune saisie, l'obligation vient de l'engagement (ou manque).
    pub saisi: bool,
    pub obligation_hebdo: Option<f64>,
    pub composantes: Vec<ComposanteServiceDto>,
    /// Obligation moins décharges, réductions, compléments et autres.
    pub du_ici: Option<f64>,
    pub attribuees: f64,
    /// Heures attribuées et pondérations.
    pub comptees: f64,
    /// `comptees - du_ici` : négatif, il manque des heures.
    pub ecart: Option<f64>,
    pub heures_sup_annee: f64,
    pub etat: Option<EtatServiceDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EtatServiceDto {
    pub id: Uuid,
    pub version: i32,
    pub prepare_le: DateTime<Utc>,
    pub document_id: Option<Uuid>,
    /// `a_envoyer`, `a_signer`, `a_contresigner`, `signe`, `refuse`, `caduc`.
    pub statut: String,
    pub reserves: Option<String>,
    /// Le service a changé depuis cette version : en préparer une nouvelle.
    pub depasse: bool,
}

/// `GET /personnels/service-du/{annee}`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServicesDusDto {
    pub annee_id: Uuid,
    pub annee: String,
    pub agents: Vec<ServiceDuDto>,
}

/// `GET /mon-service` : l'agent voit son propre calcul, par année non clôturée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonServiceDto {
    pub annee_id: Uuid,
    pub annee: String,
    pub service: ServiceDuDto,
}

/// `POST /mon-service/etats/{id}/reserves`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ReservesBody {
    pub reserves: String,
}

// ───────────────────────────── Rémunération indicative d'une mission (PRS-132) ─────────────────────────────

/// `PUT /personnels/missions/{id}/remuneration`. Jamais de montant.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RemunerationMissionBody {
    #[serde(default)]
    pub nature: Option<String>,
    #[serde(default)]
    pub volume: Option<f64>,
    #[serde(default)]
    pub unite: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MissionRemunereeDto {
    pub mission_id: Uuid,
    pub agent: String,
    pub mission: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub nature: Option<String>,
    pub volume: Option<f64>,
    pub unite: Option<String>,
}

// ───────────────────────────── Signature d'un état de service ─────────────────────────────

/// `POST /mon-service/etats/{id}/signature/defi`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DefiEtatServiceDto {
    pub defi_id: Uuid,
    /// Phrase de l'intention signée, affichée avant la passkey.
    pub intention: String,
    /// `RequestChallengeResponse` WebAuthn.
    pub options: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignerEtatServiceBody {
    pub defi_id: Uuid,
    pub credential: serde_json::Value,
}

/// `POST /personnels/scenarios/{annee}` : identifiant du brouillon créé.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScenarioCreeDto {
    pub id: Uuid,
}
