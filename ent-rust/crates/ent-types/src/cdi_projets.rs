//! Projets du CDI avec élèves inscrits, paniers de commande et réception (socle 45, lot BIB11), sans lien comptable.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Natures de projet proposées `(code, libellé)`.
pub const NATURES_PROJET: [(&str, &str); 5] = [
    ("presse", "Presse et médias"),
    ("prix_litteraire", "Prix littéraire"),
    ("concours", "Concours"),
    ("exposition", "Exposition"),
    ("autre", "Autre"),
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjetDto {
    pub id: Uuid,
    pub titre: String,
    pub nature: String,
    pub description: String,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub clos: bool,
    pub inscrits: i64,
    /// La session peut inscrire et retirer des élèves, et lire leurs noms.
    pub gere_inscrits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InscritDto {
    pub eleve_id: Uuid,
    pub eleve: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailProjetDto {
    pub projet: ProjetDto,
    pub inscrits: Vec<InscritDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauProjetDto {
    pub titre: String,
    pub nature: String,
    #[serde(default)]
    pub description: String,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InscrireElevesDto {
    pub eleve_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandeDto {
    pub id: Uuid,
    pub fournisseur: String,
    pub libelle: String,
    /// `panier`, `commandee`, `recue_partiellement`, `recue` ou `annulee`.
    pub statut: String,
    pub lignes: i64,
    pub total_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneCommandeDto {
    pub id: Uuid,
    pub notice_id: Option<Uuid>,
    pub titre: String,
    pub isbn: Option<String>,
    pub quantite: i32,
    pub quantite_recue: i32,
    pub prix_unitaire_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailCommandeDto {
    pub commande: CommandeDto,
    pub lignes: Vec<LigneCommandeDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleCommandeDto {
    pub fournisseur: String,
    pub libelle: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleLigneDto {
    pub titre: String,
    #[serde(default)]
    pub isbn: String,
    pub quantite: i32,
    pub prix_unitaire_centimes: Option<i64>,
    pub notice_id: Option<Uuid>,
    /// Suggestion retenue que la ligne satisfait : elle passe « commandée » à l'envoi.
    pub suggestion_id: Option<Uuid>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReceptionnerDto {
    pub quantite: i32,
    pub localisation_id: Uuid,
    /// À donner quand la ligne n'était liée à aucune notice.
    pub notice_id: Option<Uuid>,
}

/// Ce que la réception a créé.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReceptionDto {
    pub codes_barres: Vec<String>,
}
