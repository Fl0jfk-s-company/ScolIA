//! Accès de l'élève et de sa famille après la sortie (socle 27, palier G12).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Réglage de l'établissement : mois d'accès après la sortie (0 : fermé le jour même).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageSortieDto {
    pub compte_eleve_mois: i16,
    pub acces_famille_mois: i16,
    pub prevenir_famille: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortieAccesDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub sortie_le: NaiveDate,
    pub compte_ferme_le: NaiveDate,
    pub compte_ferme: bool,
    /// `None` : l'accès de la famille ne se ferme pas automatiquement.
    pub famille_ferme_le: Option<NaiveDate>,
    pub famille_fermee: bool,
    pub famille_prevenue: bool,
    /// Dates choisies à la main pour cet élève.
    pub dates_manuelles: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SortiesAccesDto {
    pub reglage: Option<ReglageSortieDto>,
    pub peut_regler: bool,
    pub peut_modifier: bool,
    pub sorties: Vec<SortieAccesDto>,
}

/// Dates choisies pour un élève : fermer aujourd'hui, prolonger ou rouvrir.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoisirDatesSortieReq {
    pub compte_ferme_le: NaiveDate,
    pub famille_ferme_le: Option<NaiveDate>,
    pub motif: String,
}
