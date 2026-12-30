//! Socle 9 : ce que les écrans d'imports et d'exports affichent (lots X2c, X7).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un lot d'import déjà déposé (sans ses lignes).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotImportResumeDto {
    pub id: Uuid,
    pub format: String,
    pub nom_fichier: String,
    /// `previsualise`, `applique` ou `annule`.
    pub statut: String,
    pub cree_le: DateTime<Utc>,
    pub nb_lignes: i64,
    pub nb_creees: i64,
    pub nb_rejets: i64,
}

/// Un élève à qui il manque une donnée attendue par les applications nationales.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveIncompletDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub manques: Vec<String>,
}

/// Contrôle fait avant de produire un export : rien n'est écrit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreControleExportDto {
    pub nb_eleves: i64,
    pub sans_ine: i64,
    pub sans_date_naissance: i64,
    pub sans_sexe: i64,
    /// Les premiers élèves à corriger (50 au plus).
    pub incomplets: Vec<EleveIncompletDto>,
    pub classes: Vec<String>,
}

/// Une ligne du registre des exports produits.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportTraceDto {
    pub type_export: String,
    pub perimetre: String,
    pub nb_personnes: Option<i32>,
    pub par: Option<String>,
    pub le: DateTime<Utc>,
}

/// Résultat de l'annulation d'un lot appliqué.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulationImportDto {
    pub annules: i64,
    /// Élèves gardés parce que leur fiche a servi depuis l'import.
    pub gardes: Vec<String>,
}

/// Fichier de retour de la banque (pain.002) à traiter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourBanqueBody {
    pub contenu: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourBanqueDto {
    /// Rejets enregistrés.
    pub enregistres: i64,
    /// Lignes non refusées par la banque.
    pub acceptes: i64,
    /// Ce qui n'a pas pu être enregistré, à traiter à la main : référence et raison.
    pub a_voir: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImportAgendaBody {
    pub texte: String,
    /// Type d'événement de l'agenda donné à tout ce qui est repris.
    pub type_code: String,
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LigneImportAgendaDto {
    pub titre: String,
    pub jour: chrono::NaiveDate,
    /// `a_ajouter`, `ajoute`, `deja_la`, `repete` ou `illisible`.
    pub etat: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct RapportImportAgendaDto {
    pub lignes: Vec<LigneImportAgendaDto>,
    pub ajoutes: i64,
    pub ecrit: bool,
}

/// X2b : un champ où le fichier déposé et la fiche ne disent pas la même chose.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EcartImportDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub champ: String,
    /// `ecart_initial`, `source_modifiee`, `correction_locale`, `conflit` ou `nouveau`.
    pub classe: String,
    pub valeur_fichier: String,
    pub valeur_scolia: String,
}

/// Parties du paquet de réversibilité : code et libellé.
pub const PARTIES_REVERSIBILITE: [(&str, &str); 6] = [
    ("eleves", "Élèves et scolarité"),
    ("responsables", "Responsables, foyers et adresses"),
    ("structure", "Années, classes, matières et personnels"),
    ("vie_scolaire", "Appels, absences et retards"),
    ("evaluations", "Évaluations et bulletins"),
    ("finances", "Factures, règlements et comptabilité"),
];

/// Une transmission de données (ITP-56, ITP-131) : quoi et quand, jamais de valeur.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TransmissionDto {
    pub type_export: String,
    pub le: chrono::DateTime<chrono::Utc>,
    /// Absent pour les familles et les élèves.
    pub par: Option<String>,
    pub personne: String,
}

/// Paquet de réversibilité chiffré : l'archive (base64) et le mot de passe, montré une seule fois.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct PaquetChiffreDto {
    pub mot_de_passe: String,
    pub contenu_base64: String,
}

/// Une ligne rapprochée d'un élève par son identité seule : « même élève ? »
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RapprochementLigneDto {
    pub ligne_id: uuid::Uuid,
    pub numero: i32,
    pub ligne: String,
    pub eleve_id: uuid::Uuid,
    pub eleve: String,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct CorrespondanceDto {
    pub id: uuid::Uuid,
    pub eleve_id: uuid::Uuid,
    pub eleve: String,
    pub meme: bool,
    pub le: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DeciderEcartBody {
    pub eleve_id: uuid::Uuid,
    pub champ: String,
    /// Vrai : reprendre la valeur du fichier ; faux : garder ScolIA.
    pub reprendre: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RapprocherBody {
    pub meme: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct LeverGardeFouBody {
    pub motif: String,
}
