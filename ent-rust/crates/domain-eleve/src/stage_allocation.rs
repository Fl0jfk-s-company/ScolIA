//! Allocation de PFMP (socle 39, lot ST6, `39_STAGES.md` §15.1) : calculs purs, sans base.
//!
//! * forfait par **jour entier** effectué et attesté, plafond par année d'attribution ;
//! * une absence n'est **jamais** payée ; un rattrapage garde le tarif et le plafond de l'année d'origine (il est
//!   rattaché à la décision d'attribution de cette année) ;
//! * le barème est une référence **versionnée**, par niveau et année d'entrée dans le niveau ;
//! * le bénéficiaire est calculé ; les cas particuliers sont laissés à un humain.
//!
//! ScolIA calcule et prépare : il ne paie rien et ne transmet rien (R-SG25).

use chrono::{Datelike, Months, NaiveDate};
use uuid::Uuid;

/// Niveaux dont les montants sont connus : (code, libellé).
pub const NIVEAUX_ALLOCATION: [(&str, &str); 13] = [
    ("cap_1", "CAP, 1re année"),
    ("cap_2", "CAP, 2e année"),
    ("cap_un_an", "CAP en un an"),
    ("bac_2de", "Bac pro, seconde"),
    ("bac_1re", "Bac pro, première"),
    ("bac_tle", "Bac pro, terminale"),
    ("bac_un_an", "Bac pro en un an"),
    ("bma_1", "BMA / DTMS, 1re année"),
    ("bma_2", "BMA / DTMS, 2e année"),
    ("cs_3", "Certificat de spécialisation, niveau 3"),
    ("cs_4", "Certificat de spécialisation, niveau 4"),
    ("fcil_3", "FCIL, niveau 3"),
    ("fcil_4", "FCIL, niveau 4"),
];

pub fn libelle_niveau(code: &str) -> Option<&'static str> {
    NIVEAUX_ALLOCATION.iter().find(|n| n.0 == code).map(|n| n.1)
}

/// Une version du barème. `version` 0 : référence fournie par ScolIA ; au-delà : version saisie par l'établissement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneBareme {
    pub niveau: String,
    /// Année de la rentrée d'entrée dans le niveau à partir de laquelle la ligne s'applique.
    pub annee_entree: i32,
    pub version: u32,
    pub forfait_centimes: u32,
    /// `None` : plafond non renseigné (à vérifier dans le texte), aucun écrêtement.
    pub plafond_centimes: Option<u32>,
    pub source: String,
}

/// La ligne applicable : la plus récente année d'entrée qui ne dépasse pas celle de l'élève, puis la plus haute
/// version (celle de l'établissement prime sur la référence).
pub fn choisir_bareme<'a>(
    lignes: &'a [LigneBareme],
    niveau: &str,
    annee_entree: i32,
) -> Option<&'a LigneBareme> {
    lignes
        .iter()
        .filter(|l| l.niveau == niveau && l.annee_entree <= annee_entree)
        .max_by_key(|l| (l.annee_entree, l.version))
}

/// L'année de rentrée de l'année scolaire d'une date (septembre à août).
pub fn annee_scolaire_de(jour: NaiveDate) -> i32 {
    if jour.month() >= 9 {
        jour.year()
    } else {
        jour.year() - 1
    }
}

/// Jours prévus où l'élève a été présent : chaque jour compté une fois, une absence retirée.
pub fn jours_attestes(prevus: &[NaiveDate], absents: &[NaiveDate]) -> u32 {
    let mut vus: Vec<NaiveDate> = prevus
        .iter()
        .copied()
        .filter(|j| !absents.contains(j))
        .collect();
    vus.sort_unstable();
    vus.dedup();
    u32::try_from(vus.len()).unwrap_or(0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EntreeAllocation {
    /// Jours entiers effectués portés par l'attestation signée.
    pub jours_attestes: u32,
    /// Jours attestés qui n'ouvrent pas droit (semaine « poursuite d'études »).
    pub jours_non_ouvrant: u32,
    pub forfait_centimes: u32,
    pub plafond_centimes: Option<u32>,
    /// Ce qui est déjà retenu sur la même décision d'attribution.
    pub deja_retenu_centimes: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CalculAllocation {
    pub jours_payes: u32,
    pub brut_centimes: u32,
    pub montant_centimes: u32,
    /// Le plafond a réduit le montant.
    pub ecrete: bool,
}

pub fn calculer_allocation(e: EntreeAllocation) -> CalculAllocation {
    let jours_payes = e.jours_attestes.saturating_sub(e.jours_non_ouvrant);
    let brut = jours_payes.saturating_mul(e.forfait_centimes);
    let montant = match e.plafond_centimes {
        Some(p) => brut.min(p.saturating_sub(e.deja_retenu_centimes)),
        None => brut,
    };
    CalculAllocation {
        jours_payes,
        brut_centimes: brut,
        montant_centimes: montant,
        ecrete: montant < brut,
    }
}

/// L'état liquidatif est dû au plus tard deux mois après la fin de la période.
pub fn echeance_allocation(fin: NaiveDate) -> NaiveDate {
    fin.checked_add_months(Months::new(2)).unwrap_or(fin)
}

/// Prescription quadriennale : à partir du 1er janvier de la cinquième année suivant la fin de la période.
pub fn prescrite(fin: NaiveDate, jour: NaiveDate) -> bool {
    jour.year() > fin.year() + 4
}

/// Cas traités à la main.
pub const CAS_PARTICULIERS: [(&str, &str); 5] = [
    ("ase", "Aide sociale à l'enfance"),
    ("mna", "Mineur non accompagné"),
    ("tutelle", "Tutelle ou curatelle"),
    ("mandat", "Mandat ou tiers digne de confiance"),
    ("autre", "Autre situation"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SituationBeneficiaire {
    /// `None` : date de naissance inconnue ou incertaine.
    pub majeur: Option<bool>,
    /// Autorisation écrite annuelle des titulaires pour un versement sur le compte de l'élève mineur.
    pub autorisation: bool,
    pub titulaires: Vec<Uuid>,
    pub titulaire_choisi: Option<Uuid>,
    pub cas_particulier: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beneficiaire {
    Eleve,
    Titulaire(Uuid),
    /// Plusieurs titulaires : le gestionnaire désigne celui qui reçoit.
    TitulaireAChoisir,
    ATraiter,
}

/// Élève majeur ; élève mineur autorisé ; sinon un titulaire. Un cas particulier l'emporte sur tout.
pub fn beneficiaire(s: &SituationBeneficiaire) -> Beneficiaire {
    if s.cas_particulier {
        return Beneficiaire::ATraiter;
    }
    match s.majeur {
        None => Beneficiaire::ATraiter,
        Some(true) => Beneficiaire::Eleve,
        Some(false) if s.autorisation => Beneficiaire::Eleve,
        Some(false) => match s.titulaires.as_slice() {
            [] => Beneficiaire::ATraiter,
            [seul] => Beneficiaire::Titulaire(*seul),
            plusieurs => match s.titulaire_choisi {
                Some(c) if plusieurs.contains(&c) => Beneficiaire::Titulaire(c),
                _ => Beneficiaire::TitulaireAChoisir,
            },
        },
    }
}
