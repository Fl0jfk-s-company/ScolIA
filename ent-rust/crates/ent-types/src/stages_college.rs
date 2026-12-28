//! Socle 39 (stages), lot ST8 : « paquet 3e » (suivi collectif, rapport, oral, relances), conventions signées
//! ailleurs (import en PDF, contrôle case par case des signatures, R-SG18) et immersion d'élèves extérieurs.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Sources d'une convention signée ailleurs.
pub const SOURCES_IMPORT: [(&str, &str); 3] = [
    ("plateforme_nationale", "Plateforme nationale"),
    ("autre_outil", "Autre outil"),
    ("papier", "Papier"),
];

/// Signatures qu'un humain constate une à une sur une convention importée.
pub const PARTIES_CONVENTION: [(&str, &str); 6] = [
    ("etablissement", "Chef d'établissement"),
    ("organisme", "Représentant de l'organisme d'accueil"),
    ("responsables", "Responsables légaux"),
    ("eleve", "Élève majeur"),
    ("tuteur", "Tuteur dans l'organisme"),
    ("referent", "Enseignant référent"),
];

/// Situation d'un élève dans le suivi d'une période.
pub const SITUATIONS_PAQUET: [(&str, &str); 5] = [
    ("sans_dossier", "Dossier non ouvert"),
    ("sans_lieu", "Sans lieu de stage"),
    ("incomplet", "Stage incomplet"),
    ("trouve", "Lieu trouvé, convention à signer"),
    ("signe", "Convention signée"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LignePaquetDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub classe: Option<String>,
    /// Voir [`SITUATIONS_PAQUET`].
    pub situation: String,
    /// Jours ouvrables (lundi à vendredi) de la période couverts par les stages trouvés.
    pub jours_couverts: u32,
    pub jours_attendus: u32,
    /// Stages non annulés de l'élève sur la période (deux lieux d'une même séquence compris).
    pub stages: Vec<Uuid>,
    /// `depose`, `satisfaisant` ou `a_reprendre`.
    pub rapport: Option<String>,
    pub oral_le: Option<NaiveDate>,
    pub derniere_relance: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaquetDto {
    pub periode_id: Uuid,
    pub libelle: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub dispositif_code: String,
    /// L'appelant peut ouvrir les dossiers de la classe.
    pub peut_ouvrir: bool,
    pub lignes: Vec<LignePaquetDto>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OuvertureLotDto {
    pub ouverts: u32,
    pub deja_ouverts: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelancesPaquetDto {
    /// Familles à qui un courriel est parti.
    pub relancees: u32,
    /// Élèves sans aucune adresse connue, ou dont l'envoi a échoué.
    pub sans_adresse: Vec<String>,
    /// Déjà relancés il y a moins de trois jours.
    pub deja_relancees: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OralStageDto {
    pub le: NaiveDate,
    /// Minutes depuis minuit.
    pub heure_min: u16,
    pub lieu: String,
    pub jury: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportStageDto {
    pub nom_fichier: String,
    pub depose_le: DateTime<Utc>,
    /// `satisfaisant` ou `a_reprendre` ; absent tant que l'établissement n'a pas répondu.
    pub avis: Option<String>,
    pub appreciation: Option<String>,
    pub avis_le: Option<DateTime<Utc>>,
}

/// Rapport et oral d'un stage, tels que les voient l'équipe, l'élève et ses responsables.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RapportOralDto {
    pub stage_id: Uuid,
    pub eleve: String,
    pub organisme: Option<String>,
    pub peut_deposer: bool,
    pub rapport: Option<RapportStageDto>,
    pub oral: Option<OralStageDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerRapportBody {
    pub nom_fichier: String,
    pub fichier_base64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisRapportBody {
    /// `satisfaisant` ou `a_reprendre`.
    pub avis: String,
    pub appreciation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FichierImportBody {
    pub nom_fichier: String,
    pub fichier_base64: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImporterConventionsBody {
    /// Voir [`SOURCES_IMPORT`].
    pub source: String,
    /// Restreint le rapprochement proposé aux élèves de cette période.
    pub periode_id: Option<Uuid>,
    pub fichiers: Vec<FichierImportBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatImportDto {
    pub nom_fichier: String,
    pub id: Option<Uuid>,
    /// Motif du refus de ce fichier (les autres sont importés).
    pub refus: Option<String>,
    pub eleve_propose: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportConventionDto {
    pub id: Uuid,
    pub nom_fichier: String,
    pub source: String,
    /// `a_verifier`, `confirmee`, `rejetee`.
    pub etat: String,
    pub periode_id: Option<Uuid>,
    /// Proposition d'après le nom du fichier, à confirmer par un humain.
    pub eleve_propose_id: Option<Uuid>,
    pub eleve_propose: Option<String>,
    pub eleve_id: Option<Uuid>,
    pub eleve: Option<String>,
    pub stage_id: Option<Uuid>,
    /// Signatures constatées (voir [`PARTIES_CONVENTION`]).
    pub signatures: Vec<String>,
    /// Signatures exigées qui ne sont pas constatées (vide tant que l'élève n'est pas choisi).
    pub manquantes: Vec<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmerImportBody {
    pub eleve_id: Uuid,
    pub periode_id: Option<Uuid>,
    /// Sans période : le dispositif du stage.
    pub dispositif_code: Option<String>,
    pub entreprise_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Signatures que la personne voit sur le document.
    pub signatures: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RejeterImportBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerImmersionBody {
    pub nom: String,
    pub prenom: String,
    pub majeur: bool,
    pub etablissement_origine: String,
    pub contact_origine: Option<String>,
    /// Formation ou atelier qui accueille.
    pub accueil: String,
    pub referent_personne_id: Option<Uuid>,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConventionImmersionBody {
    /// Absent : on complète seulement les signatures du fichier déjà déposé.
    pub fichier_base64: Option<String>,
    pub signe_origine: bool,
    pub signe_accueil: bool,
    pub signe_responsables: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceImmersionBody {
    pub jour: NaiveDate,
    pub present: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerImmersionBody {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresenceImmersionDto {
    pub jour: NaiveDate,
    pub present: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImmersionDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub majeur: bool,
    pub etablissement_origine: String,
    pub contact_origine: Option<String>,
    pub accueil: String,
    pub referent_personne_id: Option<Uuid>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `attendue` (convention incomplète ou absente), `convention_signee`, `annulee`.
    pub etat: String,
    pub convention_deposee: bool,
    pub signe_origine: bool,
    pub signe_accueil: bool,
    pub signe_responsables: bool,
    pub presences: Vec<PresenceImmersionDto>,
}
