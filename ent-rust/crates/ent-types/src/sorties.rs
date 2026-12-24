//! Autorisations permanentes de sortie, côté vie scolaire.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Un accord à revoir. `raison` : `annee` (d'une année passée), `regle` (au-delà de la règle du niveau ou du
/// régime), `ecart_termine`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutorisationARevoirDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub raison: String,
    pub matin: bool,
    pub midi: bool,
    pub soir: bool,
    pub permis_matin: bool,
    pub permis_midi: bool,
    pub permis_soir: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutorisationFicheDto {
    pub eleve_id: Uuid,
    /// Un accord existe.
    pub saisie: bool,
    pub matin: bool,
    pub midi: bool,
    pub soir: bool,
    pub interdit: bool,
    pub a_reconfirmer: bool,
    /// Un bit par jour, lundi = 1.
    pub jours: i16,
    pub ecart_motif: Option<String>,
    pub ecart_jusqu_au: Option<NaiveDate>,
    pub permis_matin: bool,
    pub permis_midi: bool,
    pub permis_soir: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EnregistrerAutorisationBody {
    pub matin: bool,
    pub midi: bool,
    pub soir: bool,
    #[serde(default)]
    pub interdit: bool,
    pub jours: i16,
    #[serde(default)]
    pub ecart_motif: Option<String>,
    #[serde(default)]
    pub ecart_jusqu_au: Option<NaiveDate>,
}

/// Élève attendu en permanence à une heure. `raison` : `trou` (entre deux cours), `debut` (avant son
/// premier cours, sans autorisation d'arriver plus tard), `fin` (après son dernier cours, sans
/// autorisation de partir).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanenceAttenduDto {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub raison: String,
}

/// Réponse de `GET /vs/permanence/attendus`. `non_affiches` : élèves attendus dont la fiche est protégée et que
/// la personne n'a pas à connaître ; leur nombre est dit pour que le compte reste juste.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermanenceListeDto {
    pub eleves: Vec<PermanenceAttenduDto>,
    #[serde(default)]
    pub non_affiches: usize,
}
