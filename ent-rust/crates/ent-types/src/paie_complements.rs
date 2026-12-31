//! Socle 49 (paie), compléments RH1, RH2, RH4, RH6, RH7 et RH19 : paiement des organismes, garanties, protections, attestations.
//! Montants en centimes, parts en millionièmes.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

// ───────────────────────── Paiement des organismes (RHP-304) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganismeAPayerDto {
    pub calcul_id: Uuid,
    pub annee: i32,
    pub mois: i32,
    pub employeur: String,
    /// `urssaf`, `retraite`, `prevoyance`, `mutuelle`, `pas`.
    pub famille: String,
    /// Zéro si le lecteur ne voit pas les montants d'impôt (R-RH58).
    pub montant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglementOrganismeDto {
    pub id: Uuid,
    pub calcul_id: Uuid,
    pub annee: i32,
    pub mois: i32,
    pub famille: String,
    pub montant_centimes: i64,
    pub mode: String,
    pub echeance: NaiveDate,
    pub beneficiaire: String,
    pub reference: String,
    pub iban_masque: Option<String>,
    pub etat: String,
    pub paye_le: Option<NaiveDate>,
    pub ecriture_id: Option<Uuid>,
    pub annule_motif: Option<String>,
    pub prepare_par_moi: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrganismesDto {
    pub a_payer: Vec<OrganismeAPayerDto>,
    pub reglements: Vec<ReglementOrganismeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreparerReglementBody {
    pub calcul_id: Uuid,
    pub famille: String,
    /// `prelevement` ou `virement`.
    pub mode: String,
    pub echeance: NaiveDate,
    pub beneficiaire: String,
    pub reference: String,
    #[serde(default)]
    pub iban: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotDePasseBody {
    pub mot_de_passe: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PayerReglementBody {
    pub paye_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotifAnnulationBody {
    pub motif: String,
}

// ───────────────────────── Garanties (RH1) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReglageGarantiesDto {
    pub delegation_toujours_exigee: bool,
    pub arrete_exige_dpae: bool,
}

impl Default for ReglageGarantiesDto {
    fn default() -> Self {
        ReglageGarantiesDto {
            delegation_toujours_exigee: false,
            arrete_exige_dpae: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonneChoixDto {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DelegationPouvoirDto {
    pub id: Uuid,
    pub delegataire: String,
    pub objet: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub piece_ref: String,
    pub revoquee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnregistrerDelegationBody {
    pub delegataire_user_id: Uuid,
    /// `contrats`, `ruptures` ou `tous`.
    pub objet: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub piece_ref: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CleSecuriteDto {
    pub id: Uuid,
    pub matricule: String,
    pub numero: String,
    pub remise_le: NaiveDate,
    pub rendue_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemettreCleBody {
    pub salarie_id: Uuid,
    pub numero: String,
    pub remise_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueLigneDto {
    pub acteur: String,
    pub action: String,
    pub nombre: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevueConsultationsDto {
    pub annee: i32,
    pub trimestre: i32,
    pub lignes: Vec<RevueLigneDto>,
    pub total: i64,
    pub attestee_le: Option<DateTime<Utc>>,
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttesterRevueBody {
    pub annee: i32,
    pub trimestre: i32,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IbanPartageDto {
    pub matricule: String,
    /// `fournisseur` ou `salarie`.
    pub avec: String,
}

// ───────────────────────── Cumul et protections (RH2, RH6) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CumulDto {
    pub id: Uuid,
    pub matricule: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub piece_ref: String,
    /// Expirée ou expirant dans les 60 jours.
    pub a_renouveler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnregistrerCumulBody {
    pub salarie_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub piece_ref: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeriodeProtegeeDto {
    /// Absent : déduite d'un arrêt de travail professionnel.
    pub id: Option<Uuid>,
    pub matricule: String,
    pub motif: String,
    pub du: NaiveDate,
    pub fin_protection: NaiveDate,
    pub avis_juridique: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerPeriodeBody {
    pub salarie_id: Uuid,
    /// `maternite`, `paternite`, `at_mp`, `mandat`, `autre`.
    pub motif: String,
    pub du: NaiveDate,
    /// Fin du fait (fin du congé, de l'arrêt, du mandat).
    pub fin_fait: NaiveDate,
    /// Absente : calculée d'après le motif.
    #[serde(default)]
    pub fin_protection: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AvisJuridiqueBody {
    pub avis: String,
    pub mot_de_passe: String,
}

// ───────────────────────── Temps partiel thérapeutique (RH4) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TptDto {
    pub id: Uuid,
    pub matricule: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub quotite_pm: i32,
    pub reprise_signalee_le: Option<NaiveDate>,
    pub reprise_a_signaler: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeclarerTptBody {
    pub salarie_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub quotite_pm: i32,
}

// ───────────────────────── Échéances déléguées (RH6) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeleguerEcheanceBody {
    /// Absent : la délégation est retirée.
    #[serde(default)]
    pub user_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcheanceDelegueeDto {
    pub id: Uuid,
    pub nature: String,
    pub le: NaiveDate,
    pub matricule: Option<String>,
}

// ───────────────────────── Attestation santé et sécurité (RH7) ─────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AttestationSstDto {
    pub id: Uuid,
    pub annee: i32,
    pub trimestre: i32,
    pub duerp_date: Option<NaiveDate>,
    pub accidents: i64,
    pub accidents_non_declares: i64,
    pub visites_en_retard: i64,
    pub commentaire: Option<String>,
    pub signee_le: DateTime<Utc>,
    pub recue_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignerAttestationBody {
    pub annee: i32,
    pub trimestre: i32,
    #[serde(default)]
    pub commentaire: Option<String>,
}
