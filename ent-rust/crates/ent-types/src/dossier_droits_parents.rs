//! Types JSON des droits des parents (socle 4, `04_DROITS_DES_PARENTS.md`) : rubriques ouvertes ou fermées, lien par lien.
//!
//! Aucune règle ici : le serveur décide (interdictions, autorité parentale, droit de régler).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une rubrique de l'espace famille pour un responsable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RubriqueLienDto {
    pub code: String,
    pub libelle: String,
    /// Ce que le responsable obtient aujourd'hui.
    pub ouverte: bool,
    /// Dernier réglage de cette rubrique, s'il y en a eu un.
    #[serde(default)]
    pub motif: Option<String>,
    #[serde(default)]
    pub decide_le: Option<DateTime<Utc>>,
}

/// `GET /dossier/liens/{id}/rubriques`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RubriquesLienDto {
    pub lien_id: Uuid,
    /// Une interdiction en cours vise cette personne : tout est fermé, sauf une rubrique rouverte depuis.
    pub interdit: bool,
    /// Aucune réouverture possible : interdiction de communication, ordonnance de protection ou absence d'autorité parentale.
    pub verrouille: bool,
    pub rubriques: Vec<RubriqueLienDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglageRubrique {
    pub code: String,
    pub ouverte: bool,
}

/// `PUT /dossier/liens/{id}/rubriques` : seules les rubriques citées changent. Motif obligatoire, 300 caractères au plus.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglerRubriquesBody {
    pub rubriques: Vec<ReglageRubrique>,
    pub motif: String,
}
