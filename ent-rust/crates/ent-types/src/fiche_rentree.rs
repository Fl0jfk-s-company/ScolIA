//! Types JSON des routes `/fiche-rentree*` du socle 4, lot A8 « fiche de rentrée » (ADM-63 à ADM-65, INS-38).
//!
//! Aucune règle ici : le serveur décide (droits, états, bornes). La fiche ne redemande rien : elle liste les
//! sections à confirmer pour tous les enfants d'un titulaire ; « rien n'a changé » valide une section en un geste.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Sections possibles d'une campagne (codes stables).
pub const SECTIONS_FICHE_RENTREE: [&str; 8] = [
    "coordonnees",
    "adresse",
    "responsables",
    "urgence",
    "remise",
    "preferences",
    "consentements",
    "assurance",
];

/// Ouverture d'une campagne (ADM-63).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneFicheSaisieDto {
    pub annee_scolaire: String,
    /// Sections demandées aux familles (au moins une, sans doublon, parmi [`SECTIONS_FICHE_RENTREE`]).
    pub sections: Vec<String>,
    #[serde(default)]
    pub message: Option<String>,
    #[serde(default)]
    pub cloture_prevue_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CampagneFicheDto {
    pub id: Uuid,
    pub annee_scolaire: String,
    /// `ouverte` ou `close`.
    pub statut: String,
    pub sections: Vec<String>,
    pub message: Option<String>,
    pub cloture_prevue_le: Option<NaiveDate>,
    pub ouverte_le: DateTime<Utc>,
    pub close_le: Option<DateTime<Utc>>,
    /// Fiches par état : `a_faire`, `en_cours`, `envoyee`, `traitee`, `dispensee`.
    pub nb_a_faire: i64,
    pub nb_en_cours: i64,
    pub nb_envoyees: i64,
    pub nb_traitees: i64,
    pub nb_dispensees: i64,
}

/// Une section d'une fiche, avec l'état donné par la famille.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionFicheDto {
    pub section: String,
    /// `a_faire`, `inchange` ou `modifie`.
    pub etat: String,
    pub remarque: Option<String>,
    pub repondue_le: Option<DateTime<Utc>>,
}

/// Enfant couvert par une fiche (prénom seulement : la fiche est lue par le titulaire).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnfantFicheDto {
    pub eleve_id: Uuid,
    pub prenom: String,
}

/// Fiche d'un titulaire, vue par lui-même.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheRentreeDto {
    pub id: Uuid,
    pub annee_scolaire: String,
    pub message: Option<String>,
    pub cloture_prevue_le: Option<NaiveDate>,
    /// `a_faire`, `en_cours`, `envoyee`, `traitee` ou `dispensee`.
    pub etat: String,
    pub enfants: Vec<EnfantFicheDto>,
    pub sections: Vec<SectionFicheDto>,
    pub envoyee_le: Option<DateTime<Utc>>,
}

/// Réponse du titulaire pour une section : « rien n'a changé » ou une correction.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReponseSectionDto {
    /// `inchange` ou `modifie`.
    pub etat: String,
    /// Obligatoire (1 à 1000 caractères) quand l'état est `modifie`.
    #[serde(default)]
    pub remarque: Option<String>,
}

/// Ligne de la file de traitement du secrétariat (ADM-65) : un titulaire et ses enfants, sans coordonnée.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LigneFileFicheDto {
    pub fiche_id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub etat: String,
    pub nb_enfants: i64,
    pub nb_sections_modifiees: i64,
    pub envoyee_le: Option<DateTime<Utc>>,
}

/// Détail d'une fiche pour le secrétariat : les remarques de la famille.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FicheSecretariatDto {
    pub fiche: FicheRentreeDto,
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}
