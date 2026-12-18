//! Types JSON des routes `/internat/bilans/*` du socle 41, lot I7a « Bilan de la semaine » (INT-203, INT-204, INT-202,
//! INT-207) : brouillon calculé par le serveur, relu et publié par une personne, lu des titulaires et de l'élève.
//!
//! Aucune règle ici : le serveur décide. Aucune donnée de santé (R-IT6) ; un fait de liaison n'est vu d'une famille
//! que publié dans le bilan (R-IT9).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Génération du brouillon d'un élève pour une semaine (le lundi).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BilanGenererDto {
    pub eleve_id: Uuid,
    pub semaine_du: NaiveDate,
}

/// Génération des brouillons de tous les internes d'une semaine (INT-203).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BilanSemaineGenererDto {
    pub semaine_du: NaiveDate,
}

/// Résultat de la génération en lot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanSemaineResultatDto {
    pub semaine_du: NaiveDate,
    pub generes: i64,
    /// Bilans déjà publiés, laissés intacts.
    pub deja_publies: i64,
}

/// Ajout d'un fait de liaison au bilan (publication d'un fait, INT-204).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BilanFaitAjoutDto {
    pub liaison_id: Uuid,
    /// Texte relu ; à défaut le libellé du fait (jamais le texte libre de liaison sans relecture).
    #[serde(default)]
    pub texte: Option<String>,
}

/// Correction du texte d'une ligne.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BilanLigneTexteDto {
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanLigneDto {
    pub id: Uuid,
    /// `nuits`, `absence`, `retard`, `fait_publie`, `sortie_a_venir`.
    pub nature: String,
    pub texte: String,
    #[serde(default)]
    pub liaison_id: Option<Uuid>,
}

/// Bilan vu du personnel de l'internat.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub semaine_du: NaiveDate,
    /// `brouillon` ou `publie`.
    pub etat: String,
    pub genere_le: DateTime<Utc>,
    #[serde(default)]
    pub publie_le: Option<DateTime<Utc>>,
    pub lignes: Vec<BilanLigneDto>,
}

/// Bilan publié, vu d'un titulaire ou de l'élève : aucun identifiant de fait de liaison.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanPublieDto {
    pub id: Uuid,
    pub semaine_du: NaiveDate,
    pub publie_le: DateTime<Utc>,
    pub lignes: Vec<BilanPublieLigneDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BilanPublieLigneDto {
    pub nature: String,
    pub texte: String,
}
