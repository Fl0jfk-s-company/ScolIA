//! Types JSON du socle 49 (paie), lot RH7 : santé et sécurité au travail, **sans donnée médicale** (R-RH6).
//!
//! Aucune règle ici : le serveur décide (droits, validité, jamais sur son propre dossier). Un avis d'aptitude est un code
//! (`apte`, `apte_amenagements`, `inapte`) ; un aménagement est décrit de façon fonctionnelle ; un accident n'a ni description
//! ni diagnostic.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Corps de `POST /rh/sst/visites` (`rh.sst.gerer`) : une visite à demander au service de santé au travail.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DemanderVisiteBody {
    pub salarie_id: Uuid,
    /// `embauche`, `periodique`, `reprise`, `pre_reprise` ou `suivi_renforce`.
    pub motif: String,
    #[serde(default)]
    pub prevue_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct VisiteDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub matricule: String,
    pub motif: String,
    /// `a_demander`, `demandee`, `realisee` ou `annulee`.
    pub etat: String,
    pub demandee_le: Option<NaiveDate>,
    pub prevue_le: Option<NaiveDate>,
    pub realisee_le: Option<NaiveDate>,
    /// `apte`, `apte_amenagements`, `inapte` ou `sans_avis`.
    pub avis: String,
}

/// Corps de `POST /rh/sst/visites/{id}/demandee` : la demande est partie au service de santé au travail.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VisiteDemandeeBody {
    pub demandee_le: NaiveDate,
    #[serde(default)]
    pub prevue_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/sst/visites/{id}/avis` : la visite a eu lieu ; l'avis est un code, sans motif.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnregistrerAvisBody {
    pub realisee_le: NaiveDate,
    /// `apte`, `apte_amenagements` ou `inapte`.
    pub avis: String,
}

/// Corps de `POST /rh/sst/amenagements` (`rh.sst.gerer`) : description FONCTIONNELLE, jamais une cause médicale.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DecrireAmenagementBody {
    pub salarie_id: Uuid,
    #[serde(default)]
    pub visite_id: Option<Uuid>,
    pub description_fonctionnelle: String,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
}

/// Ce que voit un responsable ou le salarié lui-même : la description et les dates, jamais l'avis ni la visite.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AmenagementDto {
    pub id: Uuid,
    pub description_fonctionnelle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Corps de `POST /rh/sst/accidents` (`rh.sst.gerer`). Aucune description de la blessure.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerAccidentBody {
    pub salarie_id: Uuid,
    pub survenu_le: NaiveDate,
    /// `etablissement`, `trajet`, `mission` ou `autre`.
    pub lieu: String,
    /// Accident bénin : inscrit au registre, sans arrêt ni signalement.
    #[serde(default)]
    pub benin: bool,
    #[serde(default)]
    pub arret_travail: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AccidentDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub matricule: String,
    pub survenu_le: NaiveDate,
    pub lieu: String,
    pub benin: bool,
    pub arret_travail: bool,
    pub declaration_due_le: NaiveDate,
    pub declaree_le: Option<NaiveDate>,
    pub signalement_dsn_du_le: Option<NaiveDate>,
    pub signalement_dsn_fait_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/sst/accidents/{id}/declaree` et de `…/signalement-dsn` : la date de l'acte.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateActeBody {
    pub le: NaiveDate,
}

/// Corps de `POST /rh/sst/duerp` (`rh.sst.gerer`) : nouvelle version du document unique ; le fichier vit au socle 7.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NouvelleVersionDuerpBody {
    pub date_effet: NaiveDate,
    pub document_id: Uuid,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct DuerpVersionDto {
    pub id: Uuid,
    pub numero: i32,
    pub date_effet: NaiveDate,
    pub document_id: Uuid,
    pub cse_consulte_le: Option<NaiveDate>,
    /// Quarante ans après la date d'effet (RR-13).
    pub conserve_jusqu_au: NaiveDate,
}

/// Corps de `POST /rh/sst/duerp/{id}/actions` : une action du plan de prévention.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AjouterActionBody {
    pub libelle: String,
    #[serde(default)]
    pub echeance_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/sst/actions/{id}/etat`.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EtatActionBody {
    /// `a_faire`, `en_cours`, `faite` ou `abandonnee`.
    pub etat: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct ActionPreventionDto {
    pub id: Uuid,
    pub duerp_version_id: Uuid,
    pub libelle: String,
    pub echeance_le: Option<NaiveDate>,
    pub etat: String,
    pub faite_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/sst/epi` (RHP-209) : remise d'un équipement de protection individuelle.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemettreEpiBody {
    pub salarie_id: Uuid,
    pub designation: String,
    pub remis_le: NaiveDate,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct EpiDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub designation: String,
    pub remis_le: NaiveDate,
    pub restitue_le: Option<NaiveDate>,
}

/// Corps de `POST /rh/sst/affichages` (RHP-210) : un contrôle d'affichage ou de document obligatoire.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlerAffichageBody {
    /// `horaires`, `inspection_travail`, `sante_travail`, `harcelement`, `egalite`, `danger_consignes_incendie`,
    /// `convention_collective`, `reglement_interieur` ou `secours_urgence`.
    pub code: String,
    pub verifie_le: NaiveDate,
    pub conforme: bool,
    /// Obligatoire quand le contrôle n'est pas conforme.
    #[serde(default)]
    pub note: Option<String>,
}

/// Dernier état connu d'un affichage obligatoire ; `verifie_le` est absent s'il n'a jamais été contrôlé.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AffichageEtatDto {
    pub code: String,
    pub verifie_le: Option<NaiveDate>,
    pub conforme: Option<bool>,
    pub note: Option<String>,
}

/// Un salarié à choisir dans un formulaire de santé et sécurité ou de suivi : identité minimale, rien d'autre.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct SalarieChoixDto {
    pub id: Uuid,
    pub matricule: String,
    #[serde(default)]
    pub nom: Option<String>,
}

/// Corps de `POST /rh/sst/duerp/fichier` (`rh.sst.gerer`) : nouvelle version du DUERP avec son fichier (base64).
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TeleverserDuerpBody {
    pub date_effet: NaiveDate,
    pub fichier: crate::cahier::FichierDepotBody,
}
