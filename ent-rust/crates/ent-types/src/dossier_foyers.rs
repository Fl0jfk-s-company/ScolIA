//! Types JSON du socle 4, lot A3a : foyers datés, adresses structurées, résidence de l'élève et foyer du jour.
//!
//! Aucune règle ici : le serveur décide (droits, périodes, cohérence des rythmes). Une adresse n'apparaît dans une réponse que si
//! le lecteur a le groupe F2 (`responsables.adresses.lire`) ; sinon `adresses_masquees` vaut `true` et aucune adresse n'est envoyée.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Adresse saisie. France (`pays_cog` absent ou `99100`) : voie, code postal et commune ; étranger : `lignes_libres` (1 à 6).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdresseSaisie {
    #[serde(default)]
    pub pays_cog: Option<String>,
    #[serde(default)]
    pub numero: Option<String>,
    #[serde(default)]
    pub indice_repetition: Option<String>,
    #[serde(default)]
    pub voie: Option<String>,
    #[serde(default)]
    pub complement_1: Option<String>,
    #[serde(default)]
    pub complement_2: Option<String>,
    #[serde(default)]
    pub code_postal: Option<String>,
    #[serde(default)]
    pub commune_cog: Option<String>,
    #[serde(default)]
    pub commune_libelle: Option<String>,
    #[serde(default)]
    pub lignes_libres: Option<Vec<String>>,
    /// `non` (défaut) ou `forcee` : la personne confirme une adresse que la base d'adresses ne connaît pas.
    #[serde(default)]
    pub normalisee: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdresseDto {
    pub id: Uuid,
    pub pays_cog: String,
    pub numero: Option<String>,
    pub indice_repetition: Option<String>,
    pub voie: Option<String>,
    pub complement_1: Option<String>,
    pub complement_2: Option<String>,
    pub code_postal: Option<String>,
    pub commune_cog: Option<String>,
    pub commune_libelle: Option<String>,
    pub lignes_libres: Option<Vec<String>>,
    pub normalisee: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdresseFoyerDto {
    /// `lieu_de_vie` ou `domiciliation` (R-A5).
    pub usage: String,
    pub du: NaiveDate,
    pub nature: String,
    pub adresse: AdresseDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MembreFoyerDto {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub du: NaiveDate,
    /// Une adresse de courrier à soi, différente de celle du foyer : non cochée par défaut.
    #[serde(default)]
    pub adresse_differente: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoyerDto {
    pub id: Uuid,
    pub libelle: Option<String>,
    /// `famille`, `personne_seule`, `accueil_ase`, `internat_tiers`, `organisme` ou `sans_domicile_stable`.
    pub nature: String,
    pub ferme_le: Option<NaiveDate>,
    pub membres: Vec<MembreFoyerDto>,
    /// Adresses ouvertes aujourd'hui ; vide si `adresses_masquees`.
    pub adresses: Vec<AdresseFoyerDto>,
    pub adresses_masquees: bool,
}

/// `POST /dossier/foyers` (`personnes.gerer`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreerFoyerBody {
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub nature: Option<String>,
    /// Personnes membres dès la création (une personne n'est membre que d'un foyer à une date).
    #[serde(default)]
    pub membres: Vec<Uuid>,
    #[serde(default)]
    pub adresse: Option<AdresseSaisie>,
    /// Date d'effet (défaut : aujourd'hui, fuseau de l'établissement).
    #[serde(default)]
    pub du: Option<NaiveDate>,
}

/// `POST /dossier/foyers/{id}/membres`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterMembreBody {
    pub personne_id: Uuid,
    #[serde(default)]
    pub du: Option<NaiveDate>,
}

/// `POST /dossier/foyers/{id}/membres/{personne_id}/retirer`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetirerMembreBody {
    /// Dernier jour d'appartenance (défaut : hier).
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

/// `POST /dossier/foyers/{id}/demenager` (ADM-23) et `POST /dossier/foyers/{id}/adresse-corrigee` (ADM-24).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdresseFoyerBody {
    pub adresse: AdresseSaisie,
    /// `lieu_de_vie` (défaut) ou `domiciliation`.
    #[serde(default)]
    pub usage: Option<String>,
    /// Déménagement : date d'effet (défaut : aujourd'hui). Ignorée pour une correction.
    #[serde(default)]
    pub date_effet: Option<NaiveDate>,
    /// Déménagement : membres dont l'adresse de courrier suit. Absent : ceux qui n'ont pas
    /// d'adresse à eux (vide, ou celle que le foyer quitte).
    #[serde(default)]
    pub personnes: Option<Vec<Uuid>>,
}

/// Effet d'un déménagement ou d'une correction : ce qu'il touche, sans montrer l'adresse.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffetAdresseDto {
    pub foyer_id: Uuid,
    pub membres: i64,
    /// Élèves dont une résidence ouverte est dans ce foyer.
    pub eleves_residents: i64,
    /// La commune a changé (les consommateurs — transport, tarif, secteur — sont prévenus).
    pub commune_changee: bool,
    /// Fiches de membres dont l'adresse de courrier a suivi le déménagement.
    #[serde(default)]
    pub fiches_mises_a_jour: i64,
}

/// Rythme d'une résidence alternée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RythmeBody {
    /// `semaines`, `jours` ou `libre`.
    pub type_: String,
    #[serde(default)]
    pub cycle: Option<u16>,
    /// Semaines : rang de ce foyer dans le cycle (0 à cycle − 1).
    #[serde(default)]
    pub rang: Option<u8>,
    #[serde(default)]
    pub ref_date: Option<NaiveDate>,
    /// Semaines : `lundi` ou `vendredi_soir`.
    #[serde(default)]
    pub bascule: Option<String>,
    /// Jours : positions du cycle gardées par ce foyer (0 = `ref_date`).
    #[serde(default)]
    pub jours: Option<Vec<u16>>,
}

/// `POST /dossier/eleves/{id}/residences` (ADM-26).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidenceBody {
    pub foyer_id: Uuid,
    /// `principale`, `alternee`, `secondaire`, `temporaire`, `internat_tiers` ou `accueil`.
    pub mode: String,
    #[serde(default)]
    pub rythme: Option<RythmeBody>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    /// `declaration`, `decision`, `accord_parents` ou `import`.
    pub fondement: String,
    /// Résidence temporaire : `hospitalisation_parent`, `hebergement_provisoire` ou `autre`.
    #[serde(default)]
    pub motif_temporaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidenceDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub mode: String,
    pub rythme: Option<RythmeBody>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub fondement: String,
    pub motif_temporaire: Option<String>,
}

/// `POST /dossier/eleves/{id}/residences/{rid}/fermer`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FermerResidenceBody {
    pub au: NaiveDate,
}

/// `POST /dossier/eleves/{id}/exceptions-residence` (ADM-78, R-A2).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExceptionResidenceBody {
    pub foyer_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExceptionResidenceDto {
    pub id: Uuid,
    pub foyer_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// `active`, `contestee` ou `annulee`.
    pub statut: String,
}

/// Foyer du jour : `un` (un foyer), `plusieurs` (on ne sait pas : joindre tous), `aucun` (aucune résidence connue).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoyerDuJourDto {
    pub resultat: String,
    pub foyers: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JourApercuDto {
    pub jour: NaiveDate,
    pub foyer: FoyerDuJourDto,
}

/// Résidence d'un élève : ses lignes, ses exceptions, le foyer d'aujourd'hui et l'aperçu des quatre prochaines semaines.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResidenceEleveDto {
    pub residences: Vec<ResidenceDto>,
    pub exceptions: Vec<ExceptionResidenceDto>,
    pub aujourdhui: FoyerDuJourDto,
    pub apercu: Vec<JourApercuDto>,
    /// Aucune résidence connue : à signaler en qualité, jamais bloquant.
    pub sans_residence: bool,
}
