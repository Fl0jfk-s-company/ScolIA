//! Socle 44, lot RM5 : formes des échanges `/materiel/cles*` et `/materiel/casiers*`. Aucun code de casier, aucun montant.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageClesDto {
    /// Le passe général ne se remet que sur décision de la direction.
    pub passe_general_direction: bool,
    pub casiers_un_par_personne: bool,
    /// La vie scolaire (CPE) gère aussi les casiers.
    pub casiers_vie_scolaire: bool,
    /// Mois (fin de mois) proposé comme date de retour d'une clé.
    pub retour_mois: i16,
}

impl Default for ReglageClesDto {
    fn default() -> Self {
        Self {
            passe_general_direction: true,
            casiers_un_par_personne: true,
            casiers_vie_scolaire: true,
            retour_mois: 8,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleDto {
    pub id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    /// `passe_general`, `passe_partiel`, `salle` ou `autre`.
    pub type_cle: String,
    /// État du bien : `en_service`, `en_reparation`, `perdu`, `reforme`.
    pub etat: String,
    pub serrures: Vec<String>,
    pub trousseau: Option<String>,
    /// Remise en cours, sinon la clé est au tableau.
    pub pret_id: Option<Uuid>,
    pub detenteur: Option<String>,
    pub detenteur_externe: Option<String>,
    pub retour_prevu: Option<NaiveDate>,
    pub recue: bool,
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerrureDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub salle_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrousseauDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub cles: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerteCleDto {
    pub id: Uuid,
    pub etiquette: String,
    pub declaree_le: NaiveDate,
    pub circonstances: Option<String>,
    /// `a_decider`, `changer_serrures` ou `sans_suite`.
    pub decision: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauClesDto {
    pub cles: Vec<CleDto>,
    pub serrures: Vec<SerrureDto>,
    pub trousseaux: Vec<TrousseauDto>,
    pub pertes: Vec<PerteCleDto>,
    pub reglage: ReglageClesDto,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleSaisieDto {
    pub etiquette: String,
    pub libelle: String,
    pub type_cle: String,
    #[serde(default)]
    pub serrure_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SerrureSaisieDto {
    pub code: String,
    pub libelle: String,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrousseauSaisieDto {
    pub code: String,
    pub libelle: String,
    pub cle_ids: Vec<Uuid>,
}

/// Remise de clés (`cle_ids`) ou d'un trousseau entier (`trousseau_id`) à un agent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseSaisieDto {
    #[serde(default)]
    pub cle_ids: Vec<Uuid>,
    #[serde(default)]
    pub trousseau_id: Option<Uuid>,
    pub user_id: Uuid,
    #[serde(default)]
    pub retour_prevu: Option<NaiveDate>,
    #[serde(default)]
    pub detenteur_externe: Option<String>,
    #[serde(default)]
    pub signee_papier: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PerteSaisieDto {
    pub cle_id: Uuid,
    #[serde(default)]
    pub circonstances: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasierDto {
    pub id: Uuid,
    pub numero: String,
    pub lieu_libelle: Option<String>,
    /// `eleve` ou `personnel`.
    pub public: String,
    /// `cle`, `code` ou `cadenas`.
    pub fermeture: String,
    /// `actif` ou `hors_service`.
    pub etat: String,
    pub code_a_changer: bool,
    pub version: i32,
    pub attribution_id: Option<Uuid>,
    pub occupant: Option<String>,
    /// L'élève occupant n'est plus scolarisé : casier à libérer.
    pub occupant_parti: bool,
    pub du: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClasseCasierDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableauCasiersDto {
    pub casiers: Vec<CasierDto>,
    pub classes: Vec<ClasseCasierDto>,
}

/// Création d'une série `prefixe` + `de`..=`a` (500 au plus).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasiersSaisieDto {
    #[serde(default)]
    pub prefixe: String,
    pub de: u32,
    pub a: u32,
    #[serde(default)]
    pub lieu_libelle: Option<String>,
    pub public: String,
    pub fermeture: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CasierEtatDto {
    pub etat: String,
    /// Confirme que le code a été changé (le code lui-même n'est jamais saisi).
    #[serde(default)]
    pub code_change: bool,
    pub version: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttributionSaisieDto {
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub user_id: Option<Uuid>,
    #[serde(default)]
    pub constat: Option<String>,
    #[serde(default)]
    pub observation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiberationSaisieDto {
    /// `bon`, `abime` ou `degrade`.
    pub constat: String,
    #[serde(default)]
    pub observation: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LotCasiersDto {
    pub faits: i64,
    /// Élèves restés sans casier faute de casier libre (attribution), 0 sinon.
    pub restants: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaCleDto {
    pub pret_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    /// Libellés des serrures ouvertes.
    pub ouvre: Vec<String>,
    pub detenteur_externe: Option<String>,
    pub debut: NaiveDate,
    pub retour_prevu: NaiveDate,
    pub recue: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonCasierDto {
    pub numero: String,
    pub lieu_libelle: Option<String>,
    pub fermeture: String,
    pub du: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesClesDto {
    pub cles: Vec<MaCleDto>,
    pub casiers: Vec<MonCasierDto>,
}
