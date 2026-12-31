//! Frais et acompte d'inscription (I7) : la pièce se facture depuis le dossier, la condition de confirmation se
//! remplit quand elle est réglée.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /inscriptions/dossiers/{id}/frais`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FraisInscriptionBody {
    /// `frais` (frais d'inscription) ou `acompte`.
    pub nature: String,
    pub article_id: Uuid,
    pub montant_centimes: i64,
}

/// Une nature déjà facturée au titre du dossier (tous payeurs confondus).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FraisInscriptionDto {
    pub nature: String,
    pub montant_centimes: i64,
    /// `true` quand toutes les pièces qui la portent sont soldées.
    pub regle: bool,
    /// Numéros des pièces émises (un brouillon n'en a pas encore).
    pub pieces: Vec<String>,
}
