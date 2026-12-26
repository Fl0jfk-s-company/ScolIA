//! Discipline (socle 13, lot D4) : exécution des sanctions, mesures de responsabilisation et alternatives, sursis,
//! suspension conservatoire de l'accès, accueil des exclus de la classe, liste du jour et remise contrôlée d'un élève.
//! JSON des structures d'`ent-db::discipline_d4` et des entrées d'`ent-api::discipline_d4` (champs inconnus ignorés,
//! codes en chaînes). Aucune logique métier : les droits, les délais, les états attendus et les refus sont décidés par
//! le serveur. **Aucun motif** dans les états attendus ni dans la liste du jour (R-DS41).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureDto {
    pub id: Uuid,
    pub nom: String,
    pub nature: String,
    pub contact_professionnel: Option<String>,
    pub actif: bool,
}

/// `POST /discipline/structures`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StructureBody {
    pub nom: String,
    pub nature: String,
    pub contact_professionnel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatAttenduDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub source_type: String,
    pub source_id: Uuid,
    pub etat: String,
    pub service: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub situation_id: Option<Uuid>,
    pub continuite_id: Option<Uuid>,
}

/// Ce que lisent les autres socles : jamais un motif ni la source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtatDuJourDto {
    pub eleve_id: Uuid,
    pub etat: String,
    pub service: Option<String>,
    pub acces_interdit: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JourExecutionDto {
    pub jour: NaiveDate,
    pub origine: String,
    pub executee: bool,
    pub annule: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlternativeDto {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub issue: String,
    pub engagement_signe_le: Option<NaiveDate>,
    pub engagement_signe_par: Option<String>,
    pub issue_le: Option<DateTime<Utc>>,
    pub efface_prevu_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResponsabilisationDto {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub origine: String,
    pub structure_id: Option<Uuid>,
    pub structure_nom: Option<String>,
    pub activite: String,
    pub lieu: Option<String>,
    pub referent_user_id: Option<Uuid>,
    pub hors_temps_scolaire: bool,
    pub accord_requis: bool,
    pub accord_recueilli_le: Option<NaiveDate>,
    pub accord_par: Option<String>,
    pub convention_signee_le: Option<NaiveDate>,
    pub heures_prevues: i16,
    pub heures_realisees: i16,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub attestation_recue_le: Option<NaiveDate>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationDto {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub procedure_id: Uuid,
    pub nouvelle_sanction_id: Option<Uuid>,
    pub niveau_nouveaux_faits: String,
    pub faits_le: NaiveDate,
    pub jours_revoques: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub decidee_le: DateTime<Utc>,
}

/// `GET /discipline/sanctions/{id}/execution`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionDto {
    pub sanction_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub categorie: String,
    pub etat: String,
    pub sursis: String,
    pub revocable_jusqu_au: Option<NaiveDate>,
    pub sursis_echu: bool,
    pub jours_fermes: i16,
    pub jours_avec_sursis: i16,
    #[serde(default)]
    pub jours: Vec<JourExecutionDto>,
    pub alternative: Option<AlternativeDto>,
    #[serde(default)]
    pub responsabilisations: Vec<ResponsabilisationDto>,
    pub revocation: Option<RevocationDto>,
    #[serde(default)]
    pub etats_attendus: Vec<EtatAttenduDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SursisEnCoursDto {
    pub sanction_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub categorie: String,
    pub revocable_jusqu_au: NaiveDate,
}

/// `GET /discipline/execution` : la file « à suivre ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionASuivreDto {
    #[serde(default)]
    pub responsabilisations: Vec<ResponsabilisationDto>,
    #[serde(default)]
    pub alternatives: Vec<AlternativeDto>,
    /// Sanctions notifiées à responsabilisation (ou à sursis révoqué) sans mesure planifiée.
    #[serde(default)]
    pub responsabilisations_a_prevoir: Vec<Uuid>,
    #[serde(default)]
    pub sursis_en_cours: Vec<SursisEnCoursDto>,
}

/// `POST /discipline/sanctions/{id}/responsabilisations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrevoirResponsabilisationBody {
    pub structure_id: Option<Uuid>,
    pub activite: String,
    pub lieu: Option<String>,
    pub referent_user_id: Option<Uuid>,
    #[serde(default)]
    pub hors_temps_scolaire: bool,
    pub heures_prevues: Option<i16>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
}

/// `POST /discipline/responsabilisations/{id}/gestes` : `accord`, `convention`, `commencer`, `heures`, `attestation`,
/// `realisee` ou `non_realisee`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GesteResponsabilisationBody {
    pub geste: String,
    pub le: Option<NaiveDate>,
    pub jour: Option<NaiveDate>,
    pub heures: Option<i16>,
    pub motif: Option<String>,
}

/// `POST /discipline/sanctions/{id}/alternative`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssueAlternativeBody {
    pub issue: String,
    pub engagement_signe_le: Option<NaiveDate>,
    pub motif: Option<String>,
    pub debut: Option<NaiveDate>,
}

/// `POST /discipline/sanctions/{id}/revocation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationBody {
    pub procedure_id: Uuid,
    pub nouvelle_sanction_id: Option<Uuid>,
    pub niveau_nouveaux_faits: String,
    pub motivation: String,
    pub debut: Option<NaiveDate>,
}

/// `POST /discipline/suspensions`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspensionBody {
    pub qualite: String,
    pub eleve_id: Uuid,
    pub personne_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub motif: String,
    pub saisine_dasen_le: Option<NaiveDate>,
}

/// `POST /discipline/suspensions/{id}` : saisine du DASEN et/ou levée.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GesteSuspensionBody {
    pub saisine_dasen_le: Option<NaiveDate>,
    #[serde(default)]
    pub lever: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SuspensionDto {
    pub id: Uuid,
    pub qualite: String,
    pub eleve_id: Uuid,
    pub personne_id: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub motif_code: String,
    pub saisine_dasen_le: Option<NaiveDate>,
    pub levee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceAccueilDto {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub lieu: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
    pub accueillis: i64,
    pub etat: String,
}

/// `POST /discipline/accueil/seances`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeanceAccueilBody {
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub salle_id: Option<Uuid>,
    pub lieu_texte: Option<String>,
    pub surveillant_user_id: Option<Uuid>,
    pub capacite: i16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAccueilDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub classe: Option<String>,
    pub travail_prevu: bool,
    pub presence: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeAccueilDto {
    pub seance: SeanceAccueilDto,
    #[serde(default)]
    pub eleves: Vec<LigneAccueilDto>,
}

/// `POST /discipline/accueil/seances/{id}/eleves`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AffectationAccueilBody {
    pub sanction_id: Uuid,
    #[serde(default)]
    pub travail_prevu: bool,
}

/// `POST /discipline/accueil/{id}/pointer` : `present` ou `absent`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointageAccueilBody {
    pub presence: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneInterditeDto {
    pub id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
    pub classe: Option<String>,
}

/// Liste du jour de l'accueil : qui n'entre pas aujourd'hui, **sans motif ni date de fin**.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListeDuJourDto {
    pub jour: NaiveDate,
    #[serde(default)]
    pub eleves: Vec<PersonneInterditeDto>,
    #[serde(default)]
    pub parents: Vec<PersonneInterditeDto>,
}

/// `POST /discipline/remises` (remise contrôlée d'un élève à une personne).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseEleveBody {
    pub eleve_id: Uuid,
    pub motif: String,
    pub personne_id: Option<Uuid>,
    pub sortie_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseEleveDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub motif: String,
    pub source_type: Option<String>,
    pub source_id: Option<Uuid>,
    pub sortie_id: Option<Uuid>,
    pub remis_a_personne_id: Option<Uuid>,
    pub seul_majeur: bool,
    pub remis_le: DateTime<Utc>,
}
