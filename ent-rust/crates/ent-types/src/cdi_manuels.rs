//! Manuels scolaires (socle 45, lot BIB8) : titres par niveau, distribution et retour par classe.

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
