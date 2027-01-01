//! Demandes de changement d'enseignement ou de classe (STR-100, STR-108).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DemandeStructureDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    /// « Prénom Nom ».
    pub eleve_nom: String,
    /// `enseignement` ou `classe`.
    pub nature: String,
    #[serde(default)]
    pub offre_ajout: Option<String>,
    #[serde(default)]
    pub offre_retrait: Option<String>,
    pub motif: String,
    /// `famille`, `eleve` ou `personnel`.
    pub demandeur_qualite: String,
    /// `deposee`, `acceptee`, `refusee`, `retiree`.
    pub etat: String,
    #[serde(default)]
    pub avis: Option<String>,
    #[serde(default)]
    pub avis_texte: Option<String>,
    #[serde(default)]
    pub decision_motif: Option<String>,
    #[serde(default)]
    pub effet: Option<NaiveDate>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DemandeStructureOffreDto {
    pub id: Uuid,
    pub libelle: String,
}

/// Ce qu'il faut pour remplir une demande : ce que l'élève suit et ce qui est proposé.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DemandeStructureContexteDto {
    pub suivis: Vec<DemandeStructureOffreDto>,
    pub offres: Vec<DemandeStructureOffreDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemandeStructureSaisie {
    pub eleve_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub offre_ajout_id: Option<Uuid>,
    #[serde(default)]
    pub offre_retrait_id: Option<Uuid>,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemandeStructureAvisSaisie {
    /// `favorable`, `defavorable` ou `reserve`.
    pub avis: String,
    #[serde(default)]
    pub texte: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DemandeStructureDecisionSaisie {
    /// `accepter` ou `refuser`.
    pub decision: String,
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub effet: Option<NaiveDate>,
    /// Changement de classe accepté : la classe d'arrivée, obligatoire.
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    /// Montre les conséquences du changement de classe sans rien écrire.
    #[serde(default)]
    pub apercu: bool,
    /// Groupes à rejoindre, choisis dans l'aperçu.
    #[serde(default)]
    pub entrer_dans: Vec<Uuid>,
}

/// Ce que le changement de classe ferait, avant de le confirmer.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ApercuDemandeClasseDto {
    #[serde(default)]
    pub classe_avant: Option<String>,
    pub classe_apres: String,
    pub groupes_quittes: Vec<String>,
    /// Un seul groupe possible pour l'enseignement : proposé, coché.
    pub groupes_proposes: Vec<DemandeStructureOffreDto>,
    /// Une liste par choix à faire (au plus un groupe par liste).
    pub groupes_a_choisir: Vec<Vec<DemandeStructureOffreDto>>,
    pub cours_quittes: usize,
    pub cours_rejoints: usize,
    #[serde(default)]
    pub avertissements: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DemandeStructureDecisionDto {
    /// Faux quand des règles de choix bloquent : la demande reste en attente.
    pub decidee: bool,
    #[serde(default)]
    pub blocages: Vec<String>,
    #[serde(default)]
    pub apercu: Option<ApercuDemandeClasseDto>,
}
