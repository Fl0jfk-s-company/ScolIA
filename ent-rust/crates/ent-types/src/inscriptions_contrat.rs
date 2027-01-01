//! I7 : contrat de scolarisation d'un dossier d'admission, proposé par l'établissement et signé en ligne par la famille.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Ce que l'établissement précise avant de proposer le contrat (tout est facultatif).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PropositionContratBody {
    #[serde(default)]
    pub contribution: Option<String>,
    #[serde(default)]
    pub modalites: Option<String>,
    #[serde(default)]
    pub acompte: Option<String>,
    #[serde(default)]
    pub preavis: Option<String>,
    #[serde(default)]
    pub options: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContratDto {
    pub id: Uuid,
    pub texte: String,
    /// Empreinte du texte : la signature porte sur ce texte-là, pas sur un autre.
    pub empreinte: String,
    pub propose_le: DateTime<Utc>,
    pub signe_le: Option<DateTime<Utc>>,
    pub signataire_nom: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignatureContratBody {
    /// Nom et prénom saisis par la personne qui signe.
    pub nom: String,
    pub empreinte: String,
    /// Case « J'ai lu le contrat et je l'accepte ».
    pub accepte: bool,
}
