//! Annuaire téléphonique « Qui appeler ? » : numéros professionnels et d'urgence de l'établissement.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumeroDto {
    pub id: Uuid,
    pub libelle: String,
    /// `urgence`, `service` ou `personne`.
    pub categorie: String,
    #[serde(default)]
    pub poste: Option<String>,
    #[serde(default)]
    pub ligne_directe: Option<String>,
    #[serde(default)]
    pub portable: Option<String>,
    #[serde(default)]
    pub synonymes: Option<String>,
    #[serde(default)]
    pub agent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnregistrerNumeroBody {
    pub libelle: String,
    #[serde(default)]
    pub categorie: String,
    #[serde(default)]
    pub poste: Option<String>,
    #[serde(default)]
    pub ligne_directe: Option<String>,
    #[serde(default)]
    pub portable: Option<String>,
    #[serde(default)]
    pub synonymes: Option<String>,
    #[serde(default)]
    pub agent_id: Option<Uuid>,
}

/// Tableau collé depuis un tableur ; une entrée du même libellé est mise à jour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportNumerosBody {
    pub contenu: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportNumerosResultat {
    pub ajoutes: u32,
    pub mis_a_jour: u32,
    /// Lignes refusées, avec leur numéro et la raison.
    pub refusees: Vec<String>,
}
