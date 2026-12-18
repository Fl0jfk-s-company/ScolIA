//! Types JSON des lots RH5 et RH22 du socle 49 (paie) : recette parallèle (comparaison avec le résultat officiel, critères
//! K-RH1 à K-RH3) et reprise des cumuls. Montants en centimes (entiers). L'import porte les montants du bulletin officiel, jamais
//! de donnée d'identité : le rapprochement se fait par matricule.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Une ligne du bulletin officiel ; `rubrique` est le code de rubrique de ScolIA (la conversion des codes de l'éditeur est celle
/// de l'adaptateur).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OfficielLigneBody {
    pub rubrique: String,
    pub base_centimes: i64,
    pub montant_sal_centimes: i64,
    pub montant_pat_centimes: i64,
}

/// Un bulletin officiel, identifié par le matricule du salarié.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct OfficielBulletinBody {
    pub matricule: String,
    pub brut_centimes: i64,
    pub net_social_centimes: i64,
    pub net_imposable_centimes: i64,
    pub pas_centimes: i64,
    pub net_a_payer_centimes: i64,
    #[serde(default)]
    pub lignes: Vec<OfficielLigneBody>,
}

/// Corps de `POST /paie/calculs/{id}/comparaisons` (`paie.calculer`) : le résultat officiel du même mois.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ImporterOfficielBody {
    /// D'où vient le résultat (éditeur, cabinet, export) : 3 à 80 caractères.
    pub source_libelle: String,
    pub bulletins: Vec<OfficielBulletinBody>,
}

/// Une comparaison et ses compteurs (tableau K-RH1 à K-RH3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparaisonDto {
    pub id: Uuid,
    pub calcul_id: Uuid,
    pub source_libelle: String,
    /// `ouverte` ou `close`.
    pub etat: String,
    pub importe_le: DateTime<Utc>,
    /// Bulletins du calcul de ScolIA.
    pub bulletins_scolia: u32,
    /// Bulletins officiels rapprochés d'un salarié.
    pub bulletins_rapproches: u32,
    /// Bulletins officiels dont le matricule n'est pas rapproché (quarantaine).
    pub bulletins_quarantaine: u32,
    /// Bulletins de ScolIA sans bulletin officiel.
    pub bulletins_manquants: u32,
    pub ecarts_ouverts: u32,
    pub ecarts_expliques: u32,
    /// K-RH1 : bulletins rapprochés dont le net à payer est identique au centime.
    pub k1_conformes: u32,
    /// K-RH2 : lignes officielles rapprochées, et celles qui sont conformes.
    pub k2_lignes: u32,
    pub k2_conformes: u32,
    /// K-RH3 : bulletins rapprochés dont brut, net social, net imposable et PAS sont identiques.
    pub k3_conformes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcartDto {
    pub id: Uuid,
    pub matricule: String,
    /// `K-RH1`, `K-RH2`, `K-RH3`, `manquant_officiel` ou `quarantaine`.
    pub critere: String,
    pub champ: String,
    pub valeur_scolia: Option<i64>,
    pub valeur_officielle: Option<i64>,
    pub ecart_centimes: Option<i64>,
    /// `ouvert` ou `explique`.
    pub etat: String,
    pub explication: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComparaisonDetailDto {
    pub comparaison: ComparaisonDto,
    pub ecarts: Vec<EcartDto>,
}

/// Corps de `POST /paie/ecarts/{id}/explication` (`paie.valider`) : l'écart, expliqué (10 à 500 caractères). Un écart expliqué
/// reste dans le tableau : il n'est jamais effacé.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ExpliquerEcartBody {
    pub explication: String,
}

/// Un cumul de l'année repris du système précédent.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct CumulRepriseBody {
    pub matricule: String,
    /// 3 à 60 caractères `[a-z0-9_]`, un code de cumul du moteur.
    pub code: String,
    pub montant_centimes: i64,
}

/// Corps de `POST /paie/cumuls/reprise` (`paie.calculer`).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReprendreCumulsBody {
    pub annee: i32,
    pub cumuls: Vec<CumulRepriseBody>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepriseCumulsDto {
    pub annee: i32,
    pub reprises: u32,
}
