//! Espace famille d'une sortie : page d'information, pièces demandées, panier-repas et téléphone.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Ce que l'organisateur saisit pour les familles (les champs vides ne s'affichent pas).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct InfoFamilleDto {
    pub programme: Option<String>,
    pub valise: Option<String>,
    pub argent_prevoir: Option<String>,
    pub demander_panier: bool,
    pub demander_telephone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PieceDemandeeDto {
    pub id: Uuid,
    pub libelle: String,
    pub consigne: Option<String>,
    pub date_limite: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PieceDemandeeSaisieDto {
    pub libelle: String,
    #[serde(default)]
    pub consigne: Option<String>,
    #[serde(default)]
    pub date_limite: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DepotDto {
    pub id: Uuid,
    pub piece_id: Uuid,
    /// Nom du fichier ; absent pour la famille quand c'est un autre compte qui l'a déposé.
    pub nom: Option<String>,
    pub depose_le: DateTime<Utc>,
}

/// Une ligne de suivi pour l'organisateur.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SuiviFamilleDto {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `etablissement`, `famille` ou absent.
    pub panier: Option<String>,
    pub telephones: Vec<String>,
    pub depots: Vec<DepotDto>,
    /// Aucun responsable avec un compte : la famille ne peut rien faire en ligne, à joindre autrement.
    pub sans_compte: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct GestionFamilleDto {
    pub info: InfoFamilleDto,
    pub pieces: Vec<PieceDemandeeDto>,
    /// Vide pour qui ne gère pas les participants.
    pub suivi: Vec<SuiviFamilleDto>,
    pub peut_modifier: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EtapePageDto {
    pub debut: DateTime<Utc>,
    pub lieu: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct EnfantPageDto {
    pub participant_id: Uuid,
    pub prenom: String,
    /// Responsable légal d'un mineur, ou élève majeur ; sinon consultation seule.
    pub peut_repondre: bool,
    pub panier: Option<String>,
    /// Le téléphone donné par CE compte.
    pub telephone: Option<String>,
    pub depots: Vec<DepotDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PageFamilleDto {
    pub sortie_id: Uuid,
    pub titre: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub point_rendez_vous: Option<String>,
    pub consignes_transport: Option<String>,
    pub prix_centimes: Option<i64>,
    pub paiement_modalites: Option<String>,
    pub etapes: Vec<EtapePageDto>,
    pub info: InfoFamilleDto,
    pub pieces: Vec<PieceDemandeeDto>,
    pub enfants: Vec<EnfantPageDto>,
    /// Faux après le départ : plus de dépôt ni de choix de panier.
    pub reponses_ouvertes: bool,
    /// Réunion d'information des parents, si l'organisateur en a planifié une (socle 42, V5) : l'avis est lisible ici, rien n'est
    /// envoyé de lui-même (R-SV3) ; un envoi aux familles reste un geste confirmé de la direction.
    #[serde(default)]
    pub reunion: Option<ReunionPageDto>,
}

/// Date et lieu de la réunion d'information des parents.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReunionPageDto {
    pub planifiee_le: DateTime<Utc>,
    pub lieu: String,
    /// La réunion a été déplacée au moins une fois.
    pub deplacee: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct ReponseFamilleDto {
    /// `etablissement`, `famille` ; absent = inchangé.
    #[serde(default)]
    pub panier: Option<String>,
    /// Absent = inchangé ; vide = effacé.
    #[serde(default)]
    pub telephone: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DepotSaisieDto {
    pub nom: String,
    pub contenu_base64: String,
}
