//! Partenariats et offres : catalogue public, inscriptions des familles, gestion par l'équipe.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PartOffreBody {
    pub titre: String,
    #[serde(default)]
    pub partenaire: String,
    #[serde(default)]
    pub resume: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub categorie: String,
    /// Niveaux visés (ceux des classes) ; vide : tous.
    #[serde(default)]
    pub niveaux: Vec<String>,
    #[serde(default)]
    pub tarif: String,
    #[serde(default)]
    pub contact: String,
    #[serde(default)]
    pub engagement: String,
    #[serde(default)]
    pub signature_requise: bool,
    #[serde(default)]
    pub questions: Vec<String>,
    #[serde(default)]
    pub places_max: Option<i32>,
    #[serde(default)]
    pub ouverture_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub cloture_le: Option<DateTime<Utc>>,
    /// Faux : simple information, sans inscription.
    #[serde(default)]
    pub inscription_en_ligne: bool,
    #[serde(default)]
    pub catalogue_public: bool,
    #[serde(default)]
    pub destinataires: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartDateDto {
    pub id: Uuid,
    /// `reunion` ou `creneau`.
    pub nature: String,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: String,
    pub places: Option<i32>,
    pub annule: bool,
    /// Inscriptions actives sur ce créneau.
    pub pris: i64,
    /// La date a commencé : la famille ne peut plus la choisir.
    #[serde(default)]
    pub passe: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartDateBody {
    pub nature: String,
    #[serde(default)]
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    #[serde(default)]
    pub lieu: String,
    #[serde(default)]
    pub places: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartOffreDto {
    pub id: Uuid,
    pub slug: String,
    /// `brouillon`, `publie` ou `archive`.
    pub statut: String,
    pub fiche: PartOffreBody,
    /// Inscriptions soumises ou validées.
    pub inscrits: i64,
    pub a_valider: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartInscriptionDto {
    pub id: Uuid,
    pub offre_id: Uuid,
    pub offre: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub classe: String,
    pub creneau_id: Option<Uuid>,
    /// `soumise`, `validee`, `refusee` ou `annulee`.
    pub statut: String,
    /// `attente`, `regle`, `exonere` ou `rembourse`.
    pub paiement: String,
    pub reponses: Vec<String>,
    pub signature: String,
    pub contact_email: String,
    /// Note de l'établissement, visible de la famille.
    pub note: String,
    pub cree_le: DateTime<Utc>,
    /// Texte d'engagement tel qu'il a été accepté (vide : aucun, ou inscription saisie par l'établissement).
    #[serde(default)]
    pub engagement_texte: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartDetailDto {
    /// Inscriptions d'élèves protégés que cet agent ne voit pas.
    #[serde(default)]
    pub masques: i64,
    pub offre: PartOffreDto,
    pub dates: Vec<PartDateDto>,
    pub inscriptions: Vec<PartInscriptionDto>,
    /// Classes et niveaux de l'établissement, pour cibler et inscrire.
    pub classes: Vec<String>,
    pub niveaux: Vec<String>,
}

/// Offre telle que la voient le public et les familles : pas d'adresses de l'équipe, pas de nom d'inscrit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartPubliqueDto {
    pub id: Uuid,
    pub slug: String,
    pub titre: String,
    pub partenaire: String,
    pub resume: String,
    pub description: String,
    pub categorie: String,
    pub niveaux: Vec<String>,
    pub tarif: String,
    pub contact: String,
    pub engagement: String,
    pub signature_requise: bool,
    pub questions: Vec<String>,
    pub places_restantes: Option<i64>,
    pub inscription_en_ligne: bool,
    pub ouverte: bool,
    pub ouverture_le: Option<DateTime<Utc>>,
    pub cloture_le: Option<DateTime<Utc>>,
    pub dates: Vec<PartDateDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartEnfantDto {
    pub eleve_id: Uuid,
    pub prenom: String,
    pub niveau: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartOffreFamilleDto {
    pub offre: PartPubliqueDto,
    /// Enfants visés par l'offre et pas encore inscrits.
    pub enfants: Vec<PartEnfantDto>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PartFamilleDto {
    pub offres: Vec<PartOffreFamilleDto>,
    pub inscriptions: Vec<PartInscriptionDto>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PartInscrireBody {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub creneau_id: Option<Uuid>,
    #[serde(default)]
    pub reponses: Vec<String>,
    #[serde(default)]
    pub engagement_accepte: bool,
    #[serde(default)]
    pub signature: String,
    #[serde(default)]
    pub contact_email: String,
}

/// Inscription en lot par l'équipe.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PartLotBody {
    #[serde(default)]
    pub classes: Vec<String>,
    #[serde(default)]
    pub eleves: Vec<Uuid>,
}

/// Décision ou correction de l'équipe ; un champ absent ne change pas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PartDecisionBody {
    #[serde(default)]
    pub statut: Option<String>,
    #[serde(default)]
    pub paiement: Option<String>,
    #[serde(default)]
    pub creneau_id: Option<Uuid>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PartCreneauBody {
    #[serde(default)]
    pub creneau_id: Option<Uuid>,
}
