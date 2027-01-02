//! Socle 44 : traitement des demandes d'intervention (RSM-167 à 179) et fiche des biens (RSM-103, 106, 114, 116).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une demande ouverte vue par qui la traite.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementDto {
    pub id: Uuid,
    pub ou: String,
    pub description: String,
    pub urgence: String,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    /// Délai dépassé : 2 jours (haute), 10 (normale), 30 (basse).
    pub en_retard: bool,
    #[serde(default)]
    pub affecte_user_id: Option<Uuid>,
    #[serde(default)]
    pub affecte_nom: Option<String>,
    #[serde(default)]
    pub attente_motif: Option<String>,
    #[serde(default)]
    pub temps_minutes: Option<i32>,
    #[serde(default)]
    pub cout_centimes: Option<i64>,
    #[serde(default)]
    pub transmise_a: Option<String>,
    #[serde(default)]
    pub transmise_le: Option<NaiveDate>,
}

/// Saisie du traitement : la ligne entière (un champ vide efface).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraitementSaisieDto {
    pub affecte_user_id: Option<Uuid>,
    #[serde(default)]
    pub attente_motif: String,
    pub temps_minutes: Option<i32>,
    pub cout_centimes: Option<i64>,
    #[serde(default)]
    pub transmise_a: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FicheBienDto {
    pub salle_id: Option<Uuid>,
    pub garantie_fin: Option<NaiveDate>,
    pub valeur_centimes: Option<i64>,
}

/// Un bien avec sa salle, sa garantie et sa valeur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BienFicheDto {
    pub id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub etat: String,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub salle: Option<String>,
    #[serde(default)]
    pub acquis_le: Option<NaiveDate>,
    #[serde(default)]
    pub garantie_fin: Option<NaiveDate>,
    #[serde(default)]
    pub valeur_centimes: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SalleMaterielDto {
    pub id: Uuid,
    pub libelle: String,
}

/// RSM-119 : une fourniture suivie en quantité.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockDto {
    pub id: Uuid,
    pub libelle: String,
    pub lieu: String,
    pub quantite: i32,
    /// En dessous ou égal, à réapprovisionner.
    pub seuil: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockSaisieDto {
    pub libelle: String,
    #[serde(default)]
    pub lieu: String,
    pub quantite: i32,
    pub seuil: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouvementStockDto {
    /// Positif : entrée ; négatif : sortie.
    pub delta: i32,
    #[serde(default)]
    pub motif: String,
}

/// RSM-198, 263 : un état des lieux et son constat par un second personnel.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatLieuxDto {
    pub id: Uuid,
    pub lieu: String,
    /// « entree » ou « sortie ».
    pub moment: String,
    pub observations: String,
    pub fait_le: DateTime<Utc>,
    pub fait_par: String,
    #[serde(default)]
    pub contre_signe_par: Option<String>,
    /// Je peux le constater à mon tour (je ne l'ai pas écrit et personne ne l'a fait).
    pub a_contresigner: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatLieuxSaisieDto {
    /// Ignoré quand `chambre_id` est donné : le lieu est alors le nom de la chambre.
    pub lieu: String,
    #[serde(default)]
    pub chambre_id: Option<Uuid>,
    pub moment: String,
    pub observations: String,
}

/// Durée de prêt habituelle d'une catégorie de biens ; `jours` absent : aucune.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DureePretDto {
    pub categorie: String,
    #[serde(default)]
    pub jours: Option<i32>,
}

/// Une chambre d'internat et ses états des lieux depuis le 1er septembre. Aucun nom d'occupant.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChambreEtatDto {
    pub chambre_id: Uuid,
    pub libelle: String,
    pub occupants: i64,
    pub entree_le: Option<DateTime<Utc>>,
    pub sortie_le: Option<DateTime<Utc>>,
}
