//! Types JSON de l'assistant de séparation d'un foyer (socle 4, ADM-21, D-014).
//!
//! Aucune règle ici. Aucune adresse ni e-mail existant n'est renvoyé : seulement « en a un » et « partagé ».

use crate::dossier_foyers::{AdresseSaisie, RythmeBody};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une personne du foyer à séparer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeparationMembreDto {
    pub personne_id: Uuid,
    pub nom: String,
    /// Père, mère ou titulaire de l'autorité : un e-mail à soi est exigé (D-014).
    pub parent: bool,
    /// La personne est un élève.
    pub eleve: bool,
    pub a_un_courriel: bool,
    pub courriel_partage: bool,
    /// Aucune adresse n'est écrite pour son nouveau foyer (voir la direction).
    pub adresse_protegee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeparationLienDto {
    pub lien_id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub payeur: bool,
    pub part: Option<i16>,
    pub paie_seul: bool,
    /// Rattaché à un foyer : peut être désigné payeur.
    pub peut_payer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeparationEnfantDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub liens: Vec<SeparationLienDto>,
}

/// `GET /dossier/foyers/{id}/separation`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeparationPreparationDto {
    pub foyer_id: Uuid,
    pub libelle: Option<String>,
    pub membres: Vec<SeparationMembreDto>,
    pub enfants: Vec<SeparationEnfantDto>,
    pub peut_definir_payeurs: bool,
}

/// Un foyer issu de la séparation (le foyer d'origine reste, avec son identifiant et ses factures).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NouveauFoyerSepareBody {
    #[serde(default)]
    pub libelle: Option<String>,
    #[serde(default)]
    pub personnes: Vec<Uuid>,
    /// Obligatoire, sauf si une des personnes a une adresse protégée (alors interdite).
    #[serde(default)]
    pub adresse: Option<AdresseSaisie>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CourrielParentBody {
    pub personne_id: Uuid,
    pub courriel: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResidenceSepareeBody {
    pub eleve_id: Uuid,
    /// `principale`, `alternee` ou `inchangee`.
    pub mode: String,
    /// 0 : le foyer d'origine ; n : `nouveaux[n - 1]`.
    #[serde(default)]
    pub foyer: u8,
    /// Alternance : le second foyer (mêmes numéros).
    #[serde(default)]
    pub autre_foyer: Option<u8>,
    /// Alternance : rythme du premier foyer ; le second reçoit le complément.
    #[serde(default)]
    pub rythme: Option<RythmeBody>,
    #[serde(default)]
    pub fondement: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayeurSepareBody {
    pub lien_id: Uuid,
    pub part: i16,
    #[serde(default)]
    pub seul: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayeursSeparesBody {
    pub eleve_id: Uuid,
    pub payeurs: Vec<PayeurSepareBody>,
}

/// `POST /dossier/foyers/{id}/separation`. Avec `apercu`, tout est contrôlé puis rien n'est enregistré.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SeparationBody {
    /// Aujourd'hui par défaut ; jamais à venir.
    #[serde(default)]
    pub date_effet: Option<NaiveDate>,
    /// Nouvelle adresse de ceux qui restent (facultative).
    #[serde(default)]
    pub adresse_restants: Option<AdresseSaisie>,
    #[serde(default)]
    pub nouveaux: Vec<NouveauFoyerSepareBody>,
    #[serde(default)]
    pub courriels: Vec<CourrielParentBody>,
    #[serde(default)]
    pub residences: Vec<ResidenceSepareeBody>,
    /// Payeurs revus ; un élève absent de la liste garde les siens.
    #[serde(default)]
    pub payeurs: Vec<PayeursSeparesBody>,
    #[serde(default)]
    pub apercu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoyerIssuDto {
    pub foyer_id: Uuid,
    /// Le foyer d'origine.
    pub origine: bool,
    pub libelle: Option<String>,
    pub personnes: Vec<String>,
    pub adresse_changee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PayeurResumeDto {
    pub nom: String,
    pub part: i16,
    pub paie_seul: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnfantSepareDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub mode: String,
    pub foyer: u8,
    pub autre_foyer: Option<u8>,
    pub payeurs: Vec<PayeurResumeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeparationResultatDto {
    pub apercu: bool,
    pub date_effet: NaiveDate,
    pub foyers: Vec<FoyerIssuDto>,
    pub enfants: Vec<EnfantSepareDto>,
    pub avertissements: Vec<String>,
    /// Parents sans compte : invitables par `POST` des invitations de comptes.
    pub a_inviter: Vec<Uuid>,
}
