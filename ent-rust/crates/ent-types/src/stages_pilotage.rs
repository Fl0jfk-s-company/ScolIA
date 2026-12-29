//! Pilotage des stages (socle 39, lot ST11, `39_STAGES.md` §19 : STG-118, 144, 157, 300, 302) : tableau par classe
//! et période, élèves sans stage, historique et relance des organismes, journal de recherche de l'élève.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltrePilotageStages {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub periode_id: Option<Uuid>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub classe: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LignePilotageDto {
    pub periode_id: Option<Uuid>,
    pub periode: Option<String>,
    pub classe: Option<String>,
    pub attendus: u32,
    pub trouves: u32,
    pub signes: u32,
    pub visites_faites: u32,
    pub visites_en_retard: u32,
    pub evaluations: u32,
    pub attestations: u32,
    pub attestations_en_retard: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveSansStageDto {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub classe: Option<String>,
    pub periode: Option<String>,
    /// Démarches notées au journal de recherche, et la dernière.
    pub demarches: u32,
    pub derniere_demarche: Option<NaiveDate>,
    pub avec_referent: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PilotageStagesDto {
    pub lignes: Vec<LignePilotageDto>,
    pub sans_stage: Vec<EleveSansStageDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoriqueOrganismeDto {
    pub organisme_id: Uuid,
    pub organisme: String,
    pub code_postal: Option<String>,
    pub commune: Option<String>,
    pub etat: String,
    pub accueils: u32,
    pub eleves: u32,
    pub dernier_accueil: Option<NaiveDate>,
    /// Moyenne des évaluations de l'accueil par le référent, en dixièmes (de 10 à 40).
    pub accueil_dixiemes: Option<u32>,
    pub derniere_sollicitation: Option<NaiveDate>,
    pub derniere_reponse: Option<String>,
    pub places: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SollicitationDto {
    pub id: Uuid,
    pub contact: String,
    pub envoyee_le: NaiveDate,
    /// Faux : le courriel n'est pas parti (messagerie indisponible), à faire par téléphone.
    pub courriel_envoye: bool,
    /// `oui`, `non`, `peut_etre`.
    pub reponse: Option<String>,
    pub places: Option<u32>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SolliciterBody {
    pub contact_id: Uuid,
    #[serde(default)]
    pub message: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseSollicitationBody {
    pub reponse: String,
    #[serde(default)]
    pub places: Option<u32>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemarcheDto {
    pub id: Uuid,
    pub entreprise: String,
    pub contactee_le: NaiveDate,
    pub moyen: String,
    /// `en_attente`, `entretien`, `acceptee`, `refusee`, `sans_reponse`.
    pub resultat: String,
    pub note: Option<String>,
    /// `eleve`, `responsable`, `equipe`.
    pub auteur: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalRechercheDto {
    pub demarches: Vec<DemarcheDto>,
    pub peut_noter: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NoterDemarcheBody {
    pub entreprise: String,
    pub contactee_le: NaiveDate,
    pub moyen: String,
    pub resultat: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultatDemarcheBody {
    pub resultat: String,
}

/// L'élève connecté, ou les enfants du responsable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EleveRechercheDto {
    pub eleve_id: Uuid,
    pub eleve: String,
}

/// STG-126, STG-129 : cours touchés par une période ; `du` et `au` permettent de simuler d'autres dates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FiltreImpactEdtStages {
    pub periode_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub du: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneImpactEdtDto {
    pub libelle: String,
    pub seances: u32,
    pub minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactEdtStagesDto {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub classes: Vec<LigneImpactEdtDto>,
    /// Par intervenant (le remplaçant s'il y en a un).
    pub intervenants: Vec<LigneImpactEdtDto>,
    /// Séances qui libéreraient une salle.
    pub seances_avec_salle: u32,
    /// Cours maintenus avec une partie seulement des élèves (groupes mêlés).
    #[serde(default)]
    pub seances_effectif_reduit: u32,
}
