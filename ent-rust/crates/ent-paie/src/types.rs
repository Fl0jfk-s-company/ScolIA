//! Types d'entrée et de sortie du moteur. Aucune donnée nominative : le salarié est un identifiant opaque. Montants en
//! centimes, taux en millionièmes, heures en centièmes d'heure (151,67 h = 15 167). Aucun flottant.

use crate::referentiel::ReferenceUtilisee;
use std::collections::BTreeMap;

/// Mois civil de la paie.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Periode {
    pub annee: i32,
    pub mois: u32,
}

/// Population de cotisation (D-048 : profils limités à un établissement scolaire ; aucune case libre, le profil vient du contrat).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Population {
    NonCadre,
    Cadre,
    Apprenti,
    StagiaireGratifie,
}

impl Population {
    pub fn code(self) -> &'static str {
        match self {
            Population::NonCadre => "non_cadre",
            Population::Cadre => "cadre",
            Population::Apprenti => "apprenti",
            Population::StagiaireGratifie => "stagiaire",
        }
    }
}

/// Nature d'une absence (jamais de motif médical, R-RH6). Le maintien de salaire et les IJSS relèvent de RH13 : ici, la retenue.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum NatureAbsence {
    NonRemuneree,
    Arret,
    Conge,
}

impl NatureAbsence {
    pub fn code(self) -> &'static str {
        match self {
            NatureAbsence::NonRemuneree => "absence_non_remuneree",
            NatureAbsence::Arret => "absence_arret",
            NatureAbsence::Conge => "absence_conge",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Absence {
    pub nature: NatureAbsence,
    pub heures_centiemes: i64,
}

/// Heures payées avec majoration (supplémentaires ou complémentaires) : `majoration_pm` = 250 000 pour 25 %.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeuresMajorees {
    pub heures_centiemes: i64,
    pub majoration_pm: i64,
}

/// Prime décidée (variable du mois, RH4). `code` : 3 à 40 caractères `[a-z0-9_]`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Prime {
    pub code: String,
    pub montant_centimes: i64,
    pub soumise: bool,
}

/// Les variables arrêtées du mois, le contrat et la rémunération à date (§34.3 : entrées du calcul avec le référentiel et les cumuls).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrees {
    pub salarie: String,
    pub periode: Periode,
    pub population: Population,
    pub cdd: bool,
    /// Heures mensuelles du contrat (temps plein : 15 167 = 151,67 h).
    pub contrat_heures_centiemes: i64,
    /// Salaire mensuel de base pour l'horaire du contrat, mois entier (gratification mensuelle pour un stagiaire).
    pub salaire_base_centimes: i64,
    /// Présence dans le mois (entrée ou sortie en cours de mois) : 1 000 000 = mois entier. Méthode de calcul : RH13.
    pub prorata_presence_pm: i64,
    /// Proratisation du plafond de la sécurité sociale (entrée, sortie) : 1 000 000 = plafond entier.
    pub prorata_plafond_pm: i64,
    pub anciennete_annees: u32,
    /// Classification EPNL (clé du minimum hiérarchique) ; sert au contrôle du minimum conventionnel.
    pub classification: Option<String>,
    pub absences: Vec<Absence>,
    pub heures_supplementaires: Vec<HeuresMajorees>,
    pub heures_complementaires: Vec<HeuresMajorees>,
    pub primes: Vec<Prime>,
    /// Maintien de salaire calculé en amont (RH13) : un gain soumis.
    pub maintien_centimes: i64,
    pub avantages_nature_centimes: i64,
    /// Remboursements de frais et autres sommes non soumises.
    pub indemnites_non_soumises_centimes: i64,
    pub acomptes_centimes: i64,
    pub saisies_centimes: i64,
    pub couvert_prevoyance: bool,
    pub couvert_mutuelle: bool,
    /// Taux de prélèvement à la source reçu (CRM) en millionièmes ; `None` : grille neutre.
    pub taux_pas_pm: Option<i64>,
    /// Contrat d'apprentissage conclu avant le 1er mars 2025 (seuil et exonération de CSG de l'ancien régime).
    pub apprentissage_avant_mars_2025: bool,
}

impl Entrees {
    /// Entrées minimales d'un salarié à temps plein, sans variable : point de départ des tests et des simulations.
    pub fn simple(
        salarie: &str,
        periode: Periode,
        population: Population,
        salaire_base_centimes: i64,
    ) -> Self {
        Entrees {
            salarie: salarie.to_string(),
            periode,
            population,
            cdd: false,
            contrat_heures_centiemes: 15_167,
            salaire_base_centimes,
            prorata_presence_pm: 1_000_000,
            prorata_plafond_pm: 1_000_000,
            anciennete_annees: 0,
            classification: None,
            absences: Vec::new(),
            heures_supplementaires: Vec::new(),
            heures_complementaires: Vec::new(),
            primes: Vec::new(),
            maintien_centimes: 0,
            avantages_nature_centimes: 0,
            indemnites_non_soumises_centimes: 0,
            acomptes_centimes: 0,
            saisies_centimes: 0,
            couvert_prevoyance: false,
            couvert_mutuelle: false,
            taux_pas_pm: None,
            apprentissage_avant_mars_2025: false,
        }
    }
}

/// Cumuls de l'année civile (`annee` fixe) : clés `brut`, `net_social`, `net_imposable`, `pas`, `base_plafonnee`, `heures`,
/// `exoneration_ir_hs`, `exoneration_ir_apprenti`, `cout_employeur`, et le suivi des régularisations progressives `reg_plafond`,
/// `reg_rem_sal`, `reg_rem_pat`, `reg_smic_rgdu`, `reg_rem_rgdu`, `reg_rgdu_cap`, `reg_rgdu`, `reg_rgdu_aa`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cumuls {
    pub annee: i32,
    pub valeurs: BTreeMap<String, i64>,
}

impl Cumuls {
    pub fn vides(annee: i32) -> Self {
        Cumuls {
            annee,
            valeurs: BTreeMap::new(),
        }
    }

    pub fn get(&self, code: &str) -> i64 {
        self.valeurs.get(code).copied().unwrap_or(0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nature {
    Gain,
    Cotisation,
    Reduction,
    NonSoumis,
    Retenue,
}

/// Une ligne du bulletin (modèle de `ent_paie_bulletin_ligne`). Gain : `montant_sal` = gain (négatif pour une retenue d'absence) ;
/// cotisation : `montant_sal` retenu sur le salarié, `montant_pat` à la charge de l'employeur ; réduction : montants négatifs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ligne {
    pub ordre: u32,
    pub rubrique: String,
    pub nature: Nature,
    pub base_centimes: i64,
    pub taux_sal_pm: Option<i64>,
    pub taux_pat_pm: Option<i64>,
    pub montant_sal_centimes: i64,
    pub montant_pat_centimes: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Gravite {
    Bloquante,
    Avertissement,
}

/// Résultat d'un contrôle avant validation (RHP-286).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Anomalie {
    pub code: &'static str,
    pub gravite: Gravite,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bulletin {
    pub salarie: String,
    pub periode: Periode,
    pub population: Population,
    pub lignes: Vec<Ligne>,
    pub brut_centimes: i64,
    pub non_soumis_centimes: i64,
    pub assiette_plafonnee_centimes: i64,
    pub total_cotisations_sal_centimes: i64,
    pub total_cotisations_pat_centimes: i64,
    pub csg_crds_assiette_centimes: i64,
    pub net_social_centimes: i64,
    pub net_imposable_centimes: i64,
    pub pas_base_centimes: i64,
    pub pas_taux_pm: i64,
    pub pas_centimes: i64,
    pub net_avant_pas_centimes: i64,
    pub net_a_payer_centimes: i64,
    pub cout_employeur_centimes: i64,
    pub heures_remunerees_centiemes: i64,
    /// Chaque valeur du référentiel lue, avec sa version : de quoi rejouer le calcul (R-RH51).
    pub references: Vec<ReferenceUtilisee>,
    pub cumuls: Cumuls,
    /// Empreinte SHA-256 (hexadécimal) du contenu : preuve de rejeu à l'identique.
    pub empreinte: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ErreurCalcul {
    /// Une entrée est hors bornes ou incohérente.
    EntreeInvalide(String),
    /// Valeurs du référentiel absentes à la date du calcul : `(code, clé)`, toutes recensées.
    ParametresAbsents(Vec<(String, String)>),
    /// Les cumuls fournis sont d'une autre année.
    CumulsAutreAnnee { attendu: i32, recu: i32 },
}

impl std::fmt::Display for ErreurCalcul {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErreurCalcul::EntreeInvalide(m) => write!(f, "entrée invalide : {m}"),
            ErreurCalcul::ParametresAbsents(v) => {
                write!(f, "{} paramètre(s) absent(s) du référentiel : ", v.len())?;
                for (i, (c, k)) in v.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    if k.is_empty() {
                        write!(f, "{c}")?;
                    } else {
                        write!(f, "{c}[{k}]")?;
                    }
                }
                Ok(())
            }
            ErreurCalcul::CumulsAutreAnnee { attendu, recu } => {
                write!(f, "cumuls de l'année {recu}, paie de l'année {attendu}")
            }
        }
    }
}

impl std::error::Error for ErreurCalcul {}
