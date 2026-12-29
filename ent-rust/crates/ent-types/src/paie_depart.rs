//! Socle 49 (paie) : solde de tout compte d'un contrat qui finit. Montants en centimes, jours en millièmes.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Corps de `POST /paie/contrats/{id}/solde` (`paie.calculer`). Les jours de congés restants sont saisis : aucune devinette.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EtablirSoldeBody {
    /// Licenciement pour faute grave ou lourde : ni indemnité de licenciement ni indemnité de fin de contrat.
    #[serde(default)]
    pub faute_grave: bool,
    /// Départ à la retraite décidé par l'employeur (et non par le salarié).
    #[serde(default)]
    pub mise_a_la_retraite: bool,
    /// Pourquoi l'indemnité de fin de CDD n'est pas due : `cdi_propose`, `saisonnier`, `usage`, `etudiant`, `contrat_aide`,
    /// `faute_grave`, `rupture_salarie`, `force_majeure`.
    #[serde(default)]
    pub precarite_exclusion: Option<String>,
    /// Jours ouvrables de congés acquis et non pris de la période de référence précédente (juin à mai).
    pub cp_jours_precedents_milli: i64,
    /// Jours restant à prendre et jours acquis de la période de référence en cours.
    pub cp_jours_en_cours_milli: i64,
    pub cp_jours_acquis_en_cours_milli: i64,
    /// Indemnité de rupture légale ou conventionnelle ; absente : le minimum légal.
    #[serde(default)]
    pub indemnite_rupture_centimes: Option<i64>,
    /// Montant dû par la convention collective ou l'accord ; sert à séparer la part supra-légale. Absent : le légal.
    #[serde(default)]
    pub indemnite_conventionnelle_centimes: Option<i64>,
    /// Le salarié a droit à une pension de retraite : l'indemnité de rupture conventionnelle est alors entièrement soumise.
    #[serde(default)]
    pub droit_pension_retraite: bool,
    /// Rémunération brute de l'année civile précédente (plafond d'exonération d'impôt) ; absente : lue aux bulletins.
    #[serde(default)]
    pub remuneration_annuelle_precedente_centimes: Option<i64>,
    /// Salaire de référence plus favorable que celui des bulletins (arrêt maladie, primes annuelles) ; jamais abaissé.
    #[serde(default)]
    pub salaire_reference_centimes: Option<i64>,
    /// Préavis non effectué à la demande de l'employeur : indemnité soumise.
    #[serde(default)]
    pub preavis_centimes: i64,
    /// Brut du contrat payé hors de ScolIA (reprise) : total, part de la période de congés en cours, part de la précédente.
    #[serde(default)]
    pub brut_hors_scolia_centimes: i64,
    #[serde(default)]
    pub brut_hors_scolia_en_cours_centimes: i64,
    #[serde(default)]
    pub brut_hors_scolia_precedent_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoldeSortieDto {
    pub id: Uuid,
    pub salarie_id: Uuid,
    pub contrat_id: Uuid,
    pub fin_le: NaiveDate,
    pub motif: String,
    pub precarite_due: bool,
    pub anciennete_mois: i32,
    pub salaire_reference_centimes: i64,
    pub minimum_legal_centimes: i64,
    pub indemnite_rupture_centimes: i64,
    pub indemnite_rupture_soumise: bool,
    pub preavis_centimes: i64,
    pub cp_jours_precedents_milli: i64,
    pub cp_jours_en_cours_milli: i64,
    /// Part de l'indemnité exonérée de cotisations mais soumise à la CSG et à la CRDS (supra-légale).
    pub part_csg_seule_centimes: i64,
    /// Part de l'indemnité soumise à cotisations (au-delà de l'exonération).
    pub part_soumise_centimes: i64,
    /// Assiette de la contribution patronale sur la rupture (rupture conventionnelle, mise à la retraite).
    pub contribution_assiette_centimes: i64,
    /// Ce que ScolIA ne calcule pas et qui reste à faire.
    pub avertissements: Vec<String>,
}
