//! Socle 49 (paie), lot RH19c : écritures comptables de la paie, transmises en brouillard au socle 48. Montants en centimes.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Le compte d'un rôle du schéma de paie : valeur par défaut du schéma usuel, ou choix de l'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompteSchemaDto {
    pub role: String,
    pub libelle: String,
    pub compte_numero: String,
    /// Vrai si l'établissement n'a rien choisi : la valeur par défaut du schéma usuel s'applique (À CONFIRMER par l'expert-comptable).
    pub par_defaut: bool,
}

/// Corps de `PUT /paie/schema-comptable/{role}` (`comptabilite.parametrer`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefinirCompteBody {
    pub compte_numero: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneEcriturePaieDto {
    pub compte_numero: String,
    pub libelle: String,
    pub debit_centimes: i64,
    pub credit_centimes: i64,
}

/// Aperçu de l'écriture d'un journal de paie ou d'une provision, et état de sa transmission.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcriturePaieDto {
    pub lignes: Vec<LigneEcriturePaieDto>,
    /// Débits moins crédits : doit être nul pour transmettre.
    pub ecart_centimes: i64,
    /// Comptes du schéma absents du plan de l'entité : à créer avant de transmettre.
    pub comptes_manquants: Vec<String>,
    /// Écriture en brouillard déjà créée dans la comptabilité, le cas échéant.
    pub ecriture_id: Option<Uuid>,
}
