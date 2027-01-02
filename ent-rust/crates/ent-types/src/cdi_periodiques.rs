//! CDI (socle 45, lot BIB5) : périodiques, abonnements et bulletinage.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Codes et libellés des périodicités.
pub const PERIODICITES: [(&str, &str); 8] = [
    ("hebdomadaire", "Hebdomadaire"),
    ("bimensuel", "Deux fois par mois"),
    ("mensuel", "Mensuel"),
    ("bimestriel", "Tous les deux mois"),
    ("trimestriel", "Trimestriel"),
    ("semestriel", "Semestriel"),
    ("annuel", "Annuel"),
    ("irregulier", "Irrégulier (numéros ajoutés à la main)"),
];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelAbonnementCdi {
    /// Notice de nature « periodique ».
    pub notice_id: Uuid,
    #[serde(default)]
    pub fournisseur: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub periodicite: String,
    /// Date du premier numéro attendu ; absente : `du`.
    #[serde(default)]
    pub premier_le: Option<NaiveDate>,
    /// Numéro du premier fascicule ; absent : les numéros sont désignés par leur date.
    #[serde(default)]
    pub premier_numero: Option<i32>,
    #[serde(default)]
    pub cout_centimes: Option<i64>,
    pub conservation_mois: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AbonnementCdiDto {
    pub id: Uuid,
    pub notice_id: Uuid,
    pub titre: String,
    pub fournisseur: Option<String>,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub periodicite: String,
    pub cout_centimes: Option<i64>,
    pub conservation_mois: i32,
    /// `renouvele` ou `non_renouvele` ; absente : pas encore tranché.
    pub decision: Option<String>,
    /// Échéance à 60 jours ou dépassée, sans décision.
    pub a_decider: bool,
    /// Numéros attendus depuis plus de dix jours.
    pub en_retard: i64,
    /// Numéros marqués manquants ou réclamés.
    pub manquants: i64,
}

/// Le renouvellement se décide : rien n'est reconduit tacitement.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DecisionAbonnementCdi {
    pub renouveler: bool,
    /// Fin de la nouvelle période (obligatoire pour renouveler).
    #[serde(default)]
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub cout_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NumeroCdiDto {
    pub id: Uuid,
    pub abonnement_id: Uuid,
    pub titre: String,
    pub fournisseur: Option<String>,
    pub libelle: String,
    pub date_prevue: NaiveDate,
    /// `attendu`, `recu`, `manquant` ou `reclame`.
    pub etat: String,
    pub recu_le: Option<NaiveDate>,
    pub reclame_le: Option<NaiveDate>,
    pub nb_reclamations: i32,
    /// Attendu depuis plus de dix jours.
    pub en_retard: bool,
    /// Durée de conservation dépassée et exemplaire encore en rayon : désherbage proposé, jamais automatique.
    pub a_desherber: bool,
    pub code_barres: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AjoutNumeroCdi {
    pub libelle: String,
    pub date_prevue: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BulletinageCdi {
    /// `recu`, `manquant`, `reclame` ou `attendu` (correction d'une erreur).
    pub action: String,
    /// À la réception : créer aussi l'exemplaire prêtable dans ce rayon.
    #[serde(default)]
    pub localisation_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatBulletinageCdi {
    pub numero: NumeroCdiDto,
    /// Le numéro est bien enregistré, mais une suite n'a pas pu être faite.
    #[serde(default)]
    pub avertissement: Option<String>,
}

/// Dépouillement d'un numéro : un article devient une notice que la recherche trouve.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleCdiBody {
    pub titre: String,
    #[serde(default)]
    pub auteur_nom: Option<String>,
    #[serde(default)]
    pub auteur_prenom: Option<String>,
    #[serde(default)]
    pub resume: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArticleCdiDto {
    pub notice_id: Uuid,
    pub titre: String,
    pub auteurs: String,
    pub resume: Option<String>,
}
