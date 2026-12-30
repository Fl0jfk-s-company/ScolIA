//! Socle 7, lot D5 : pièces demandées aux familles et aux personnels, hors inscriptions.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un type de pièce du catalogue qu'on peut demander pour un élève.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypePieceDto {
    pub code: String,
    pub libelle: String,
    pub conseil: String,
}

/// `POST /documents/pieces/demandes` : la même pièce demandée à un ou plusieurs élèves.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderPieceBody {
    pub type_code: String,
    pub eleve_ids: Vec<Uuid>,
    /// Affiché à la famille (3 à 300 caractères).
    pub motif: String,
    #[serde(default)]
    pub echeance: Option<NaiveDate>,
    #[serde(default)]
    pub obligatoire: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandesCreeesDto {
    pub creees: usize,
    /// Une demande du même type était déjà ouverte.
    pub deja_ouvertes: usize,
    /// Une pièce valable est déjà au dossier : à vérifier avant de relancer la famille.
    pub deja_au_dossier: usize,
}

/// Une pièce attendue et son état : `a_fournir`, `en_analyse`, `a_controler`, `refusee`, `perimee`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceManquanteDto {
    pub demande_id: Uuid,
    pub type_code: String,
    pub libelle: String,
    pub obligatoire: bool,
    pub echeance: Option<NaiveDate>,
    pub motif: String,
    pub etat: String,
    pub refus_motif: Option<String>,
    pub conseil: String,
}

/// Les pièces d'un sujet de la famille connectée (`prenom` vide : ses propres pièces).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PiecesSujetDto {
    pub prenom: String,
    pub lignes: Vec<PieceManquanteDto>,
}

/// `POST /documents/pieces/demandes/{id}/depot` : un PDF, ou une à cinquante photos, en base64.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeposerPieceBody {
    pub fichiers: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceAControlerDto {
    pub piece_id: Uuid,
    pub libelle: String,
    pub sujet_nom: String,
    pub deposee_le: DateTime<Utc>,
    pub nb_pages: i32,
    pub attendu: Option<String>,
    pub desarmement: Option<String>,
}

/// `POST /documents/pieces/{id}/controle`. `decision` : `accepter`, `refuser` ou `sans_objet`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlerPieceBody {
    pub decision: String,
    #[serde(default)]
    pub valable_jusqu_au: Option<NaiveDate>,
    /// Refus : `illisible`, `incomplet`, `perime`, `ne_correspond_pas`, `mauvais_document`, `autre`.
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
}

/// `POST /documents/pieces/demandes/{id}/annuler`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnnulerDemandePieceBody {
    pub motif: String,
}
