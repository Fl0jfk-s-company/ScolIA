//! Génération de la DSN (socle 49, RH17) : saisies propres à la DSN, manques, résultat d'une génération.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::paie_rh::DsnDto;

/// Code de cotisation saisi pour une rubrique du bulletin.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodeDsnDto {
    pub rubrique: String,
    pub code: String,
    /// `urssaf`, `retraite`, `prevoyance` ou `mutuelle`.
    pub famille: String,
}

/// Saisies au niveau de l'employeur ; chaîne vide : non saisi.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ParametresDsnDto {
    pub employeur_id: Uuid,
    pub emetteur_siret: String,
    pub emetteur_raison_sociale: String,
    pub voie: String,
    pub code_postal: String,
    pub localite: String,
    pub contact_civilite: String,
    pub contact_nom: String,
    pub contact_courriel: String,
    pub siege_nic: String,
    pub code_apen: String,
    pub champ_declaration: String,
    pub pas_type_taux: String,
    pub regime_maladie: String,
    pub regime_vieillesse: String,
    pub urssaf: String,
    pub retraite: String,
    pub prevoyance: String,
    pub mutuelle: String,
    pub codes: Vec<CodeDsnDto>,
}

/// Données d'un salarié propres à la DSN. `nom` est rendu par le serveur et ignoré à la saisie.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SalarieDsnDto {
    pub salarie_id: Uuid,
    pub nom: String,
    pub sexe: String,
    pub date_naissance: Option<NaiveDate>,
    pub lieu_naissance: String,
    pub voie: String,
    pub code_postal: String,
    pub localite: String,
    pub nature_contrat: String,
    pub statut_conventionnel: String,
    pub statut_retraite: String,
    pub pcs: String,
    pub libelle_emploi: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManqueDsnDto {
    pub qui: String,
    pub quoi: String,
    pub ou: String,
}

/// Ce que l'écran montre avant de produire la DSN d'un mois.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PreparationDsnDto {
    pub parametres: ParametresDsnDto,
    pub salaries: Vec<SalarieDsnDto>,
    pub manques: Vec<ManqueDsnDto>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenererDsnBody {
    pub employeur_id: Uuid,
    pub annee: i32,
    pub mois: i32,
    /// `false` : envoi de test (aucun effet auprès des organismes).
    pub reel: bool,
}

/// Signalement d'événement. Les champs absents sont repris du dossier (arrêt enregistré, fin du contrat).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SignalementDsnBody {
    pub salarie_id: Uuid,
    /// `arret`, `reprise` ou `fin_contrat`.
    pub nature: String,
    pub reel: bool,
    pub connaissance: Option<NaiveDate>,
    pub dernier_jour_travaille: Option<NaiveDate>,
    /// Fin prévisionnelle de l'arrêt, date de reprise ou fin du contrat.
    pub date_evenement: Option<NaiveDate>,
    pub motif: String,
    pub motif_reprise: String,
    pub subrogation: bool,
    pub dernier_jour_paye: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnomalieLueDsnDto {
    pub code: String,
    pub gravite: String,
    pub rubrique: String,
    pub message: String,
}

/// Soit `dsn` et ses anomalies, soit la liste de ce qui manque (rien n'est alors enregistré).
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GenerationDsnDto {
    pub dsn: Option<DsnDto>,
    pub manques: Vec<ManqueDsnDto>,
    pub anomalies: Vec<AnomalieLueDsnDto>,
}
