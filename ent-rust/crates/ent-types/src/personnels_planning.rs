//! Personnels (socle 6, lot P15a) : postes de service, planning, échanges (`docs/socles/06_PERSONNELS.md` §8.14,
//! PRS-133 à 135, R-P10). Routes `ent-api/src/personnels_planning.rs`. Aucune logique métier.

use chrono::{NaiveDate, NaiveTime};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// `POST /planning/postes` (PRS-133).
#[derive(Clone, Debug, Deserialize)]
pub struct CreerPosteBody {
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// Jours ISO, 1 = lundi … 7 = dimanche.
    pub jours: Vec<i16>,
    /// `a` ou `b` ; absent = toutes les semaines (le calendrier A/B de l'établissement doit exister).
    #[serde(default)]
    pub semaine: Option<String>,
    #[serde(default = "un")]
    pub effectif_min: i16,
}

fn un() -> i16 {
    1
}

/// `POST /planning/postes/{id}/fermeture` : premier jour où le poste n'existe plus.
#[derive(Clone, Debug, Deserialize)]
pub struct FermerPosteBody {
    pub ferme_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PosteDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub jours: Vec<i16>,
    pub semaine: Option<String>,
    pub effectif_min: i16,
    pub ferme_le: Option<NaiveDate>,
}

/// `POST /planning/regles` : un agent tient un poste, selon le cycle du poste, entre deux dates.
#[derive(Clone, Debug, Deserialize)]
pub struct PoserRegleBody {
    pub agent_id: Uuid,
    pub poste_id: Uuid,
    /// Sous-ensemble des jours du poste ; absent = tous.
    #[serde(default)]
    pub jours: Option<Vec<i16>>,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegleDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub poste_id: Uuid,
    pub jours: Option<Vec<i16>>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// `GET /planning/regles` : une affectation en cours ou à venir, avec les noms en clair.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegleSuivieDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub poste_id: Uuid,
    pub poste_libelle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// `POST /planning/exceptions` : ajout ou retrait d'un service un jour donné (motif codé).
#[derive(Clone, Debug, Deserialize)]
pub struct PoserExceptionBody {
    pub agent_id: Uuid,
    pub poste_id: Uuid,
    pub jour: NaiveDate,
    /// `ajout` ou `retrait`.
    pub nature: String,
    pub motif_code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExceptionDto {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub poste_id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub motif_code: String,
    pub echange_id: Option<Uuid>,
}

/// Un service tenu par un agent un jour donné. `origine` : `regle` ou `ajout`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ServiceJourDto {
    pub poste_id: Uuid,
    pub poste_code: String,
    pub poste_libelle: String,
    pub nature: String,
    pub agent_id: Uuid,
    /// Nom d'usage affiché aux collègues (jamais de coordonnée).
    pub agent_nom: String,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub origine: String,
    /// Absence déclarée au socle 15 qui recouvre le service.
    pub absent: bool,
}

/// Couverture d'un poste un jour donné.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CouvertureDto {
    pub poste_id: Uuid,
    pub poste_code: String,
    pub poste_libelle: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub effectif_min: i16,
    /// Agents présents (hors absents).
    pub presents: i64,
    /// `presents < effectif_min` : un trou à combler.
    pub manque: bool,
    pub services: Vec<ServiceJourDto>,
}

/// `GET /planning/jour` et `GET /planning/maintenant` (PRS-135).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanningJourDto {
    pub jour: NaiveDate,
    /// Établissement fermé ce jour (vacances, férié, fermeture) : seuls les ajouts exceptionnels subsistent.
    pub jour_ferme: bool,
    /// Heure locale de l'établissement quand la lecture est « maintenant ».
    pub heure: Option<NaiveTime>,
    pub postes: Vec<CouvertureDto>,
}

/// Heures planifiées et dues d'un agent (R-P10 : aucune donnée de paie).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompteurDto {
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub heures_planifiees: f64,
    /// `None` si aucun engagement ne porte d'heures dues.
    pub heures_dues: Option<f64>,
    pub ecart: Option<f64>,
}

/// `POST /planning/echanges` (PRS-134) : le demandeur cède un service, et reçoit éventuellement un autre en retour.
#[derive(Clone, Debug, Deserialize)]
pub struct DemanderEchangeBody {
    /// Absent : l'agent du compte qui demande (cède son propre service). Obligatoire pour la direction.
    #[serde(default)]
    pub demandeur_agent_id: Option<Uuid>,
    pub receveur_agent_id: Uuid,
    pub poste_cede_id: Uuid,
    pub jour_cede: NaiveDate,
    #[serde(default)]
    pub poste_rendu_id: Option<Uuid>,
    #[serde(default)]
    pub jour_rendu: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EchangeDto {
    pub id: Uuid,
    pub demandeur_agent_id: Uuid,
    pub receveur_agent_id: Uuid,
    pub poste_cede_id: Uuid,
    pub jour_cede: NaiveDate,
    pub poste_rendu_id: Option<Uuid>,
    pub jour_rendu: Option<NaiveDate>,
    /// `demande`, `accepte`, `valide`, `refuse` ou `annule`.
    pub etat: String,
    /// Noms et postes en clair, renseignés par la liste (`GET /planning/echanges`).
    #[serde(default)]
    pub demandeur_nom: String,
    #[serde(default)]
    pub receveur_nom: String,
    #[serde(default)]
    pub poste_cede: String,
    #[serde(default)]
    pub poste_rendu: Option<String>,
    /// Ma place dans l'échange : `demandeur`, `receveur`, ou absent (vu en gestion).
    #[serde(default)]
    pub ma_place: Option<String>,
}

/// Personne extérieure ou temporaire attendue un jour (PRS-136). Nom et nature d'engagement seulement.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttenduDto {
    pub agent_id: Uuid,
    pub agent_nom: String,
    /// Nature de l'engagement : `intervenant`, `vacataire`, `benevole`, `stagiaire_ecole`, `service_civique`.
    pub nature: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    /// Référent interne (obligatoire pour ces natures d'engagement).
    pub referent_nom: Option<String>,
    /// Services de planning du jour, en clair (« Étude 08:00-12:00 »).
    pub services: Vec<String>,
}
