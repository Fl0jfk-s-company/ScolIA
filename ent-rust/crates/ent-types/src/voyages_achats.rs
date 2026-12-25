//! Socle 42, lot V0c : prestataires, devis, commandes et file de tri des courriers, tels qu'`ent-api`
//! les échange (`voyages_achats.rs`). JSON identique aux vues d'`ent-db` (un test d'`ent-db` le vérifie).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AdresseDto {
    pub id: Uuid,
    pub email: String,
    pub domaine: String,
    pub verifiee_le: DateTime<Utc>,
    pub desactivee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrestataireDto {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siren: Option<String>,
    pub telephone: Option<String>,
    pub actif: bool,
    pub version: i32,
    pub categories: Vec<String>,
    pub adresses: Vec<AdresseDto>,
}

/// Création et modification. `adresses` n'est lu qu'à la création ; `version` qu'à la modification.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PrestataireSaisieDto {
    pub raison_sociale: String,
    #[serde(default)]
    pub siren: Option<String>,
    #[serde(default)]
    pub telephone: Option<String>,
    pub categories: Vec<String>,
    #[serde(default)]
    pub adresses: Vec<String>,
    #[serde(default)]
    pub version: Option<i32>,
    #[serde(default)]
    pub actif: Option<bool>,
}

/// Prestataire proposé à celui qui demande un devis : sans adresses.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PrestataireChoixDto {
    pub id: Uuid,
    pub raison_sociale: String,
    pub categories: Vec<String>,
    pub joignable: bool,
    pub demande_envoyee: bool,
    pub devis_recu: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvoiDto {
    pub id: Uuid,
    pub prestataire_id: Uuid,
    pub raison_sociale: String,
    #[serde(rename = "type")]
    pub type_: String,
    pub statut: String,
    pub objet: String,
    pub tentatives: i32,
    pub envoye_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DevisDto {
    pub id: Uuid,
    pub prestataire_id: Uuid,
    pub raison_sociale: String,
    pub origine: String,
    pub reference: Option<String>,
    pub montant_centimes: Option<i64>,
    /// Lecture automatique : proposée, jamais retenue sans confirmation humaine.
    pub montant_propose_centimes: Option<i64>,
    pub valide_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub perime: bool,
    pub inclus: Option<String>,
    pub conditions_annulation: Option<String>,
    pub statut: String,
    pub rev: i32,
    pub document_id: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
    /// Empreinte de ce que la direction signe.
    pub empreinte: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DevisSaisieDto {
    pub prestataire_id: Uuid,
    #[serde(default)]
    pub reference: Option<String>,
    /// Montant TTC au format français.
    #[serde(default)]
    pub montant: Option<String>,
    #[serde(default)]
    pub valide_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub inclus: Option<String>,
    #[serde(default)]
    pub conditions_annulation: Option<String>,
    #[serde(default)]
    pub piece_nom: Option<String>,
    #[serde(default)]
    pub piece_base64: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CommandeAchatDto {
    pub id: Uuid,
    pub numero: i32,
    pub devis_id: Uuid,
    pub prestataire_id: Uuid,
    pub raison_sociale: String,
    pub statut: String,
    pub montant_centimes: i64,
    pub effectif_eleves_commande: i32,
    pub effectif_adultes_commande: i32,
    pub debut_commande: DateTime<Utc>,
    pub fin_commande: DateTime<Utc>,
    pub confirmee_le: Option<DateTime<Utc>>,
    pub signe_le: DateTime<Utc>,
    pub niveau_signature: String,
    pub nb_avenants: i64,
    /// « Bon pour accord » produit à la signature.
    #[serde(default)]
    pub bon_pour_accord_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AchatsDto {
    pub sortie_id: Uuid,
    pub peut_gerer: bool,
    pub peut_signer: bool,
    pub devis: Vec<DevisDto>,
    pub envois: Vec<EnvoiDto>,
    pub commandes: Vec<CommandeAchatDto>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContactsTransportDto {
    pub commande_id: Uuid,
    pub numero: i32,
    pub raison_sociale: String,
    pub chauffeur_nom: Option<String>,
    pub chauffeur_tel: Option<String>,
    pub confirmee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AvenantSaisieDto {
    pub motif: String,
    pub effectif_eleves: i32,
    pub effectif_adultes: i32,
    #[serde(default)]
    pub debut: Option<DateTime<Utc>>,
    #[serde(default)]
    pub fin: Option<DateTime<Utc>>,
    pub confirme: bool,
}

/// Courrier entrant resté à trier.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourrierDto {
    pub id: Uuid,
    pub recu_le: DateTime<Utc>,
    pub expediteur_email: String,
    pub objet: String,
    pub extrait: String,
    pub nb_pieces: i64,
    pub pieces_refusees: i32,
    pub alerte_domaine_voisin: bool,
    pub raison: Option<String>,
    pub prestataire_connu_id: Option<Uuid>,
    pub prestataire_connu: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PieceCourrierDto {
    pub id: Uuid,
    pub nom: String,
    pub taille: i32,
}
