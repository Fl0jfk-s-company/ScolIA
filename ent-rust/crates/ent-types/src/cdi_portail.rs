//! Portail du CDI (socle 45, lots BIB10 et BIB13) : sélections, avis d'élèves modérés, listes personnelles, suggestions
//! d'achat et accès à ses propres données.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Réglages du portail, par établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagesPortailDto {
    pub avis_actifs: bool,
    /// Un élève peut signer « anonyme ».
    pub avis_anonymes: bool,
    pub suggestions_eleves: bool,
    /// Tout membre du personnel (et pas seulement le documentaliste) peut créer une sélection.
    pub selections_personnels: bool,
    /// Tout membre du personnel peut inscrire des élèves à un projet.
    pub inscriptions_projets_personnels: bool,
}

/// Ce que le compte de la session peut faire au portail (affichage seulement : le serveur juge chaque geste).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilPortailDto {
    pub eleve: bool,
    pub moderateur: bool,
    pub personnel: bool,
    pub peut_creer_selection: bool,
    pub peut_suggerer: bool,
    pub reglages: ReglagesPortailDto,
}

/// Une notice vue du portail : aucune donnée d'emprunteur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoticePortailDto {
    pub id: Uuid,
    pub titre: String,
    pub auteurs: String,
    pub exemplaires: i64,
    pub disponibles: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SelectionDto {
    pub id: Uuid,
    pub titre: String,
    pub description: String,
    pub publiee: bool,
    /// La session peut la modifier, la publier ou la retirer.
    pub modifiable: bool,
    pub documents: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentSelectionDto {
    pub notice_id: Uuid,
    pub titre: String,
    pub commentaire: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetailSelectionDto {
    pub selection: SelectionDto,
    pub documents: Vec<DocumentSelectionDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleSelectionDto {
    pub titre: String,
    pub description: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AjouterDocumentDto {
    pub notice_id: Uuid,
    #[serde(default)]
    pub commentaire: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PublierSelectionDto {
    pub publier: bool,
}

/// Un avis publié, tel que les autres le lisent : ni identifiant ni compte de l'auteur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisPublieDto {
    pub id: Uuid,
    pub texte: String,
    pub coup_de_coeur: bool,
    /// « Léa, 4e B », ou « Un élève » quand l'avis est anonyme.
    pub signature: String,
}

/// Un avis vu par son auteur (tous états) ou par le modérateur (en attente).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AvisDto {
    pub id: Uuid,
    pub notice_id: Uuid,
    pub titre: String,
    pub texte: String,
    pub coup_de_coeur: bool,
    pub anonyme: bool,
    /// `en_attente`, `publie` ou `refuse`.
    pub statut: String,
    pub motif_refus: Option<String>,
    /// Renseigné pour le modérateur seulement.
    pub auteur: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeposerAvisDto {
    pub texte: String,
    #[serde(default)]
    pub coup_de_coeur: bool,
    #[serde(default)]
    pub anonyme: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModererAvisDto {
    pub publier: bool,
    #[serde(default)]
    pub motif: String,
    /// Le texte que le modérateur a lu : un avis réécrit entre-temps ne se juge pas à l'aveugle.
    pub texte_lu: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeDto {
    pub id: Uuid,
    pub titre: String,
    pub documents: Vec<DocumentSelectionDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleListeDto {
    pub titre: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuggestionDto {
    pub id: Uuid,
    pub titre: String,
    pub auteur_ouvrage: String,
    pub isbn: Option<String>,
    pub motif: String,
    /// `recue`, `retenue`, `commandee` ou `refusee`.
    pub statut: String,
    pub reponse: Option<String>,
    /// Renseigné pour qui traite les suggestions.
    pub auteur: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleSuggestionDto {
    pub titre: String,
    #[serde(default)]
    pub auteur_ouvrage: String,
    #[serde(default)]
    pub isbn: String,
    #[serde(default)]
    pub motif: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepondreSuggestionDto {
    /// `retenue` ou `refusee`.
    pub statut: String,
    pub reponse: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonPretDto {
    pub titre: String,
    pub code_barres: String,
    pub ouvert_le: DateTime<Utc>,
    pub echeance: NaiveDate,
    pub rendu_le: Option<DateTime<Utc>>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaVenueDto {
    pub jour: NaiveDate,
    pub statut: String,
}

/// BIB13, droit d'accès : tout ce que le CDI détient encore sur le compte de la session.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesDonneesCdiDto {
    /// Seuls les prêts encore liés à la personne (les prêts clos sont déliés après le délai de l'établissement).
    pub prets: Vec<MonPretDto>,
    pub reservations: Vec<String>,
    /// Catégories des cartes d'emprunteur actives.
    pub cartes: Vec<String>,
    pub manuels: Vec<String>,
    pub series_classe: Vec<String>,
    pub venues: Vec<MaVenueDto>,
    pub avis: Vec<AvisDto>,
    pub listes: Vec<ListeDto>,
    pub suggestions: Vec<SuggestionDto>,
    pub selections: Vec<String>,
    pub projets: Vec<String>,
}
