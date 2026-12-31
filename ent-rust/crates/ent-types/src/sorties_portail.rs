//! Sorties des élèves au portail (socle 14) : demandes exceptionnelles et contrôle, routes `/vs/sorties/*`.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeSortiePortailDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_label: Option<String>,
    pub jour: NaiveDate,
    /// `matin`, `midi` ou `soir`.
    pub creneau: String,
    pub motif: String,
    pub statut: String,
    #[serde(default)]
    pub decision_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlePortailDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_label: Option<String>,
    pub jour: NaiveDate,
    pub creneau: String,
    pub verdict: String,
    pub source: String,
    pub motif: String,
}

/// Contrôle de sortie saisi après coup : jour et heure réels du passage, motif de la saisie différée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControleApresCoupDto {
    pub eleve_id: Uuid,
    pub creneau: String,
    pub jour: NaiveDate,
    /// `HH:MM`.
    pub heure: String,
    pub motif: String,
}

/// Choix de sortie d'un élève, tel que la famille le voit : ce qui est coché et ce que les règles permettent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixSortieDto {
    pub saisi: bool,
    pub matin: bool,
    pub midi: bool,
    pub soir: bool,
    pub permis_matin: bool,
    pub permis_midi: bool,
    pub permis_soir: bool,
    pub interdit: bool,
    pub modifiable: bool,
}

/// Journée écourtée d'un élève : `peut_sortir_a` n'est rempli que si la sortie anticipée est permise.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortieAnticipeeDto {
    pub eleve_id: Uuid,
    pub eleve_label: String,
    pub fin_prevue: chrono::NaiveTime,
    pub fin_maintenue: chrono::NaiveTime,
    pub peut_sortir_a: Option<chrono::NaiveTime>,
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestrictionSaisieDto {
    pub eleve_id: Uuid,
    pub motif: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestrictionDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_label: String,
    pub motif: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub temporaire: bool,
}

/// Sortie exceptionnelle acceptée du jour, avec son suivi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortieDuJourDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_label: String,
    pub creneau: String,
    pub sortie: bool,
    pub revenu: bool,
    pub imperieuse: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortieImperieuseSaisieDto {
    pub eleve_id: Uuid,
    pub creneau: String,
    pub motif: String,
    /// Qui a été appelé, ou pourquoi personne n'a pu l'être.
    pub appel_note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DepartSaisieDto {
    pub eleve_id: Uuid,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CarteSaisieDto {
    pub numero: String,
    pub creneau: String,
}

/// Élève d'une classe et son accord de sortie (liste, relance, export, saisie des coupons).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccordClasseDto {
    pub eleve_id: Uuid,
    pub eleve_label: String,
    pub saisi: bool,
    pub matin: bool,
    pub midi: bool,
    pub soir: bool,
    pub interdit: bool,
}
