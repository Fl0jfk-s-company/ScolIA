//! Prévisions d'effectifs de la rentrée (socle 3, I12).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Une ligne par niveau de la rentrée visée.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneEffectifs {
    pub niveau_code: String,
    pub libelle: String,
    /// Élèves aujourd'hui dans ce niveau.
    pub actuels: i64,
    /// Élèves présents attendus dans ce niveau (montée, ou niveau demandé à la réinscription).
    pub attendus: i64,
    pub dont_confirmes: i64,
    /// Départs annoncés parmi ceux qui seraient allés dans ce niveau.
    pub departs: i64,
    pub admis_a_confirmer: i64,
    pub admis_confirmes: i64,
    pub attente: i64,
    pub capacite: Option<i64>,
    pub prevision: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EffectifsDto {
    pub annee_cible: String,
    pub taux_reinscription: i16,
    pub taux_desistement: i16,
    pub lignes: Vec<LigneEffectifs>,
    /// Instantané de l'année précédente à la même date (au plus proche, avant aujourd'hui).
    pub annee_precedente: Option<InstantaneDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InstantaneDto {
    pub pris_le: DateTime<Utc>,
    pub lignes: Vec<LigneEffectifs>,
}

/// Paramètres de `GET /inscriptions/effectifs` et corps de la prise d'instantané.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectifsDemande {
    pub annee_cible: String,
    #[serde(default)]
    pub taux_reinscription: Option<i16>,
    #[serde(default)]
    pub taux_desistement: Option<i16>,
}
