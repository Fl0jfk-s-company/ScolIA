//! Manuels scolaires (socle 45, lot BIB8) : titres par niveau, distribution et retour par classe.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoixCdi {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseManuelsDto {
    pub id: Uuid,
    pub libelle: String,
    pub niveau: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TitreManuelDto {
    pub id: Uuid,
    pub titre: String,
    pub niveau: String,
    /// Absent : tous les élèves du niveau.
    pub enseignement: Option<String>,
    pub exemplaires: i64,
    pub disponibles: i64,
}

/// Ce qu'il faut pour l'écran : les titres déclarés et les listes de choix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceManuelsDto {
    pub titres: Vec<TitreManuelDto>,
    pub classes: Vec<ClasseManuelsDto>,
    /// Notices de nature « manuel » du catalogue.
    pub notices: Vec<ChoixCdi>,
    pub enseignements: Vec<ChoixCdi>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauTitreManuel {
    pub notice_id: Uuid,
    pub niveau: String,
    pub offre_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BesoinManuelDto {
    pub titre: String,
    /// Élèves de la classe concernés.
    pub attendus: i64,
    pub remis: i64,
    pub disponibles: i64,
    /// Exemplaires qui manquent pour servir tous les élèves concernés.
    pub manque: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseManuelDto {
    pub id: Uuid,
    pub titre: String,
    pub code_barres: String,
    pub etat_remise: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveManuelsDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub a_remettre: Vec<String>,
    /// Exemplaires préparés pour lui, pas encore remis.
    pub kit: Vec<ManuelCodeDto>,
    pub remises: Vec<RemiseManuelDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseDistributionDto {
    pub besoins: Vec<BesoinManuelDto>,
    pub eleves: Vec<EleveManuelsDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RemettreManuel {
    pub eleve_id: Uuid,
    pub code_barres: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RendreManuel {
    pub code_barres: String,
    /// `neuf`, `bon`, `use`, `abime` ou `hors_service`.
    pub etat: String,
}

/// Dégradation, non-rendu, ou manuel encore dehors qu'aucune page de classe ne montre.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuiteManuelDto {
    pub id: Uuid,
    pub eleve: String,
    pub titre: String,
    pub code_barres: String,
    /// `degrade`, `non_rendu` ou `a_rendre`.
    pub suite: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManuelCodeDto {
    pub titre: String,
    pub code_barres: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KitsPreparesDto {
    pub prepares: i64,
    /// Lignes sans exemplaire disponible.
    pub manquants: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageManuels {
    /// S-4511 : demander aux familles et aux élèves d'accuser réception.
    pub accuse_actif: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouveauPassageManuels {
    pub classe_id: Uuid,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NouvelleCampagneManuels {
    /// `distribution` ou `retour`.
    pub sorte: String,
    pub libelle: String,
    pub passages: Vec<NouveauPassageManuels>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PassageManuelsDto {
    pub classe: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: String,
    /// Manuels encore à remettre (distribution) ou à rendre (retour).
    pub restants: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampagneManuelsDto {
    pub id: Uuid,
    pub sorte: String,
    pub libelle: String,
    pub close: bool,
    pub passages: Vec<PassageManuelsDto>,
}

/// Changement de classe, de groupe ou d'option : ce que l'élève rend et ce qu'il reçoit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EchangeManuelDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub a_rendre: Vec<ManuelCodeDto>,
    pub a_remettre: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccuseManuelsDto {
    pub id: Uuid,
    pub eleve: String,
    pub liste: Vec<String>,
    pub demande_le: NaiveDate,
    pub accuse_le: Option<NaiveDate>,
}

/// Vue de l'élève ou de sa famille.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManuelsEleveDto {
    pub manuels: Vec<ManuelCodeDto>,
    pub accuse: Option<AccuseManuelsDto>,
}
