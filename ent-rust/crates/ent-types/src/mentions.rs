//! Mentions légales et informations de confidentialité (pages publiques et réglage par la direction).

use serde::{Deserialize, Serialize};

/// Ce que la direction saisit. Un champ vide reste absent de la page : rien n'est inventé.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsSaisieDto {
    #[serde(default)]
    pub editeur_nom: Option<String>,
    #[serde(default)]
    pub forme_juridique: Option<String>,
    #[serde(default)]
    pub siret: Option<String>,
    #[serde(default)]
    pub directeur_publication: Option<String>,
    #[serde(default)]
    pub hebergeur_nom: Option<String>,
    #[serde(default)]
    pub hebergeur_adresse: Option<String>,
    #[serde(default)]
    pub hebergeur_telephone: Option<String>,
    #[serde(default)]
    pub complement_mentions: Option<String>,
    #[serde(default)]
    pub complement_confidentialite: Option<String>,
    /// Version lue ; un écart signifie que quelqu'un d'autre a enregistré entre-temps.
    #[serde(default)]
    pub version_attendue: Option<i32>,
}

/// Réglage courant, avec ce qui manque pour que la page soit complète.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsReglageDto {
    pub saisie: MentionsSaisieDto,
    pub version: i32,
    /// Libellés des informations obligatoires encore absentes.
    pub manquants: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RubriqueConfidentialiteDto {
    pub titre: String,
    pub lignes: Vec<String>,
}

/// Ce que voit n'importe qui, sans compte.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsPubliquesDto {
    /// Nom officiel de l'établissement ; absent tant que son profil n'est pas renseigné.
    pub etablissement: Option<String>,
    pub adresse: Option<String>,
    pub telephone: Option<String>,
    pub courriel: Option<String>,
    pub uai: Option<String>,
    pub editeur_nom: Option<String>,
    pub forme_juridique: Option<String>,
    pub siret: Option<String>,
    pub directeur_publication: Option<String>,
    pub hebergeur_nom: Option<String>,
    pub hebergeur_adresse: Option<String>,
    pub hebergeur_telephone: Option<String>,
    pub complement_mentions: Option<String>,
    pub complement_confidentialite: Option<String>,
    pub dpo_contact: Option<String>,
    /// Rubriques de la mention d'information des familles, seulement si elle est publiée et à jour.
    pub rubriques: Vec<RubriqueConfidentialiteDto>,
}
