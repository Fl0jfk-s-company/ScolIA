//! Types JSON des routes `/agenda/programmes*` (socle 19, lot AG6b : programmes d'interventions par classe).
//! Personnel seulement. Aucune règle ici.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::agenda_sessions::OptionLibelle;

/// Contraintes d'intervenant : (code, libellé).
pub const CONTRAINTES_SEANCE: &[(&str, &str)] = &[
    ("libre", "Personnel de l'établissement"),
    ("sante_social", "PsyEN ou infirmier(ère)"),
    ("exterieur", "Intervenant extérieur"),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgrammeResume {
    pub id: Uuid,
    pub intitule: String,
    pub je_gere: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MonPositionnement {
    pub programme_id: Uuid,
    pub programme: String,
    pub theme: String,
    pub classe: String,
    pub statut: String,
    pub jour: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ListeProgrammes {
    pub programmes: Vec<ProgrammeResume>,
    pub peut_parametrer: bool,
    pub mes_positionnements: Vec<MonPositionnement>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouveauProgramme {
    pub intitule: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NouvelleSeanceType {
    pub niveau_id: Uuid,
    pub rang: i16,
    pub theme: String,
    pub contrainte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ResponsablesProgramme {
    pub user_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeanceType {
    pub id: Uuid,
    pub niveau_id: Uuid,
    pub niveau: String,
    pub rang: i16,
    pub theme: String,
    pub contrainte: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClasseProgramme {
    pub id: Uuid,
    pub libelle: String,
    pub niveau_id: Uuid,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SaisiePositionnement {
    /// Absent : la classe d'un positionnement existant (révision).
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    /// Absent : moi-même (sauf intervenant extérieur).
    #[serde(default)]
    pub intervenant_user_id: Option<Uuid>,
    #[serde(default)]
    pub intervenant_externe: Option<String>,
    #[serde(default)]
    pub idee: Option<String>,
    #[serde(default)]
    pub jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub lieu: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionPositionnement {
    /// `valide`, `modifications_demandees` ou `refuse`.
    pub decision: String,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RetraitPositionnement {
    pub motif: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PositionnementVue {
    pub id: Uuid,
    pub seance_id: Uuid,
    pub classe_id: Uuid,
    pub intervenant_nom: String,
    pub idee: Option<String>,
    pub jour: Option<NaiveDate>,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
    pub commentaire: Option<String>,
    pub je_peux_modifier: bool,
    pub je_peux_retirer: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CouvertureClasse {
    pub classe_id: Uuid,
    pub classe: String,
    pub validees: usize,
    pub en_cours: usize,
    pub attendues: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProgrammeDetail {
    pub id: Uuid,
    pub intitule: String,
    pub je_parametre: bool,
    pub je_gere: bool,
    pub responsables: Vec<OptionLibelle>,
    pub niveaux: Vec<OptionLibelle>,
    pub seances: Vec<SeanceType>,
    pub classes: Vec<ClasseProgramme>,
    pub positionnements: Vec<PositionnementVue>,
    pub couverture: Vec<CouvertureClasse>,
}
