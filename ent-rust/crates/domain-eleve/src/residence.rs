//! Socle 4, lot A3a (`04_ADMINISTRATIF.md` §8.7, R-A2, R-A4) : le **foyer du jour** d'un élève.
//!
//! Calcul **pur**, sans base : à partir des résidences de l'élève (principale, alternée avec son rythme, temporaire…) et de ses
//! exceptions de résidence (échange ponctuel de garde), il dit chez qui l'enfant est un jour donné. Le résultat n'est jamais
//! « deviné » : quand le logiciel ne sait pas (rythme libre, exception contestée, données incomplètes), il répond **plusieurs foyers**
//! (« appeler les deux ») plutôt que d'en choisir un. Jours fériés et vacances sont ignorés en v1 : le rythme décrit l'année scolaire.
//!
//! Ordre de lecture à une date : exception **active** > exception **contestée** (les deux foyers) > résidence temporaire > principale,
//! accueil ou internat chez un tiers > alternance > rien. La résidence « secondaire » n'entre pas dans le calcul du jour.

use chrono::{Datelike, Duration, NaiveDate};
use uuid::Uuid;

/// Cycle maximal d'une alternance par semaines.
pub const CYCLE_SEMAINES_MAX: u8 = 8;
/// Cycle maximal d'une alternance par jours.
pub const CYCLE_JOURS_MAX: u16 = 56;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeResidence {
    Principale,
    Alternee,
    Secondaire,
    Temporaire,
    InternatTiers,
    Accueil,
}

impl ModeResidence {
    pub fn code(self) -> &'static str {
        match self {
            Self::Principale => "principale",
            Self::Alternee => "alternee",
            Self::Secondaire => "secondaire",
            Self::Temporaire => "temporaire",
            Self::InternatTiers => "internat_tiers",
            Self::Accueil => "accueil",
        }
    }

    pub fn depuis_code(s: &str) -> Option<Self> {
        Some(match s {
            "principale" => Self::Principale,
            "alternee" => Self::Alternee,
            "secondaire" => Self::Secondaire,
            "temporaire" => Self::Temporaire,
            "internat_tiers" => Self::InternatTiers,
            "accueil" => Self::Accueil,
            _ => return None,
        })
    }
}

/// Jour où l'alternance par semaines bascule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bascule {
    /// La semaine de garde commence le lundi.
    Lundi,
    /// L'enfant change de foyer le vendredi soir : le vendredi (journée) appartient encore à la semaine précédente.
    VendrediSoir,
}

impl Bascule {
    pub fn code(self) -> &'static str {
        match self {
            Self::Lundi => "lundi",
            Self::VendrediSoir => "vendredi_soir",
        }
    }

    pub fn depuis_code(s: &str) -> Option<Self> {
        match s {
            "lundi" => Some(Self::Lundi),
            "vendredi_soir" => Some(Self::VendrediSoir),
            _ => None,
        }
    }
}

/// Rythme d'une résidence alternée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rythme {
    /// Cycle de `cycle` semaines ; ce foyer garde l'enfant la semaine de rang `rang` (0 à cycle − 1) ; `ref_date` ancre le cycle
    /// (la semaine qui contient cette date a le rang 0).
    Semaines {
        cycle: u8,
        rang: u8,
        ref_date: NaiveDate,
        bascule: Bascule,
    },
    /// Cycle de `cycle_jours` jours ; ce foyer garde l'enfant les jours dont la position (0 = `ref_date`) est dans `jours`.
    /// Exemple 2-2-5-5 : cycle 14, un foyer [0, 1, 4, 5, 6, 7, 8], l'autre [2, 3, 9, 10, 11, 12, 13].
    Jours {
        cycle_jours: u16,
        jours: Vec<u16>,
        ref_date: NaiveDate,
    },
    /// Pas de calcul : « appeler les deux ».
    Libre,
}

impl Rythme {
    /// Ce foyer a-t-il l'enfant ce jour-là ? `None` : le rythme ne permet pas de le dire (libre).
    fn tient(&self, date: NaiveDate) -> Option<bool> {
        match self {
            Self::Libre => None,
            Self::Semaines {
                cycle,
                rang,
                ref_date,
                bascule,
            } => {
                let debut = debut_de_semaine(*ref_date, *bascule);
                let semaine = (date - debut).num_days().div_euclid(7);
                Some(semaine.rem_euclid(i64::from((*cycle).max(1))) == i64::from(*rang))
            }
            Self::Jours {
                cycle_jours,
                jours,
                ref_date,
            } => {
                let c = i64::from((*cycle_jours).max(1));
                let pos = (date - *ref_date).num_days().rem_euclid(c);
                Some(jours.iter().any(|j| i64::from(*j) == pos))
            }
        }
    }
}

/// Premier jour (pour le calcul d'un jour entier) de la semaine qui contient `d`.
fn debut_de_semaine(d: NaiveDate, b: Bascule) -> NaiveDate {
    let depuis_lundi = i64::from(d.weekday().num_days_from_monday());
    match b {
        Bascule::Lundi => d - Duration::days(depuis_lundi),
        // La semaine « vendredi soir » commence le samedi (le vendredi, journée, est encore à l'ancien foyer).
        Bascule::VendrediSoir => d - Duration::days((depuis_lundi + 2).rem_euclid(7)),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Residence {
    pub foyer_id: Uuid,
    pub mode: ModeResidence,
    pub rythme: Option<Rythme>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

impl Residence {
    pub fn couvre(&self, date: NaiveDate) -> bool {
        self.du <= date && self.au.is_none_or(|a| date <= a)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatutException {
    Active,
    Contestee,
    Annulee,
}

impl StatutException {
    pub fn code(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Contestee => "contestee",
            Self::Annulee => "annulee",
        }
    }

    pub fn depuis_code(s: &str) -> Option<Self> {
        match s {
            "active" => Some(Self::Active),
            "contestee" => Some(Self::Contestee),
            "annulee" => Some(Self::Annulee),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExceptionResidence {
    pub foyer_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub statut: StatutException,
}

/// Chez qui est l'enfant un jour donné.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FoyerDuJour {
    /// Un seul foyer.
    Un(Uuid),
    /// On ne sait pas lequel (rythme libre, exception contestée, données incohérentes) : joindre **tous** ces foyers.
    Plusieurs(Vec<Uuid>),
    /// Aucune résidence connue (signalé en qualité, jamais bloquant).
    Aucun,
}

fn sans_doublon(mut v: Vec<Uuid>) -> Vec<Uuid> {
    let mut vus = Vec::with_capacity(v.len());
    v.retain(|f| {
        if vus.contains(f) {
            false
        } else {
            vus.push(*f);
            true
        }
    });
    v
}

fn un_ou_plusieurs(v: Vec<Uuid>) -> FoyerDuJour {
    let v = sans_doublon(v);
    match v.len() {
        0 => FoyerDuJour::Aucun,
        1 => FoyerDuJour::Un(v[0]),
        _ => FoyerDuJour::Plusieurs(v),
    }
}

/// Foyer de l'élève à `date` d'après ses résidences seules (sans les exceptions).
fn foyer_habituel(residences: &[Residence], date: NaiveDate) -> FoyerDuJour {
    let actives: Vec<&Residence> = residences.iter().filter(|r| r.couvre(date)).collect();
    // Temporaire (R-A4) : elle remplace le reste pendant sa durée.
    let temporaires: Vec<Uuid> = actives
        .iter()
        .filter(|r| r.mode == ModeResidence::Temporaire)
        .map(|r| r.foyer_id)
        .collect();
    if !temporaires.is_empty() {
        return un_ou_plusieurs(temporaires);
    }
    let fixes: Vec<Uuid> = actives
        .iter()
        .filter(|r| {
            matches!(
                r.mode,
                ModeResidence::Principale | ModeResidence::Accueil | ModeResidence::InternatTiers
            )
        })
        .map(|r| r.foyer_id)
        .collect();
    if !fixes.is_empty() {
        return un_ou_plusieurs(fixes);
    }
    let alternees: Vec<&&Residence> = actives
        .iter()
        .filter(|r| r.mode == ModeResidence::Alternee)
        .collect();
    if alternees.is_empty() {
        return FoyerDuJour::Aucun;
    }
    let mut tenants = Vec::new();
    let mut incertain = false;
    for r in &alternees {
        match r.rythme.as_ref().and_then(|x| x.tient(date)) {
            Some(true) => tenants.push(r.foyer_id),
            Some(false) => {}
            None => incertain = true,
        }
    }
    let tous: Vec<Uuid> = alternees.iter().map(|r| r.foyer_id).collect();
    // Rythme libre ou inconnu, personne ne tient le jour (alternance incomplète) : on ne devine pas.
    if incertain || tenants.is_empty() {
        return un_ou_plusieurs(tous);
    }
    un_ou_plusieurs(tenants)
}

/// Foyer du jour (R-A2) : les exceptions actives passent avant tout ; une exception contestée ajoute son foyer à celui du rythme.
pub fn foyer_du_jour(
    residences: &[Residence],
    exceptions: &[ExceptionResidence],
    date: NaiveDate,
) -> FoyerDuJour {
    let du_jour: Vec<&ExceptionResidence> = exceptions
        .iter()
        .filter(|e| e.statut != StatutException::Annulee && e.du <= date && date <= e.au)
        .collect();
    let actives: Vec<Uuid> = du_jour
        .iter()
        .filter(|e| e.statut == StatutException::Active)
        .map(|e| e.foyer_id)
        .collect();
    if !actives.is_empty() {
        return un_ou_plusieurs(actives);
    }
    let contestees: Vec<Uuid> = du_jour
        .iter()
        .filter(|e| e.statut == StatutException::Contestee)
        .map(|e| e.foyer_id)
        .collect();
    if contestees.is_empty() {
        return foyer_habituel(residences, date);
    }
    let mut tous = contestees;
    match foyer_habituel(residences, date) {
        FoyerDuJour::Un(f) => tous.push(f),
        FoyerDuJour::Plusieurs(v) => tous.extend(v),
        FoyerDuJour::Aucun => {}
    }
    un_ou_plusieurs(tous)
}

/// Aperçu calendrier : le foyer de chacun des `jours` jours à partir de `depuis` (quatre semaines à la saisie, ADM-26).
pub fn apercu(
    residences: &[Residence],
    exceptions: &[ExceptionResidence],
    depuis: NaiveDate,
    jours: u16,
) -> Vec<(NaiveDate, FoyerDuJour)> {
    (0..i64::from(jours))
        .map(|i| depuis + Duration::days(i))
        .map(|d| (d, foyer_du_jour(residences, exceptions, d)))
        .collect()
}

/// Cohérence d'une résidence avant écriture. Renvoie le motif du refus.
pub fn verifier_residence(r: &Residence) -> Result<(), &'static str> {
    if r.au.is_some_and(|a| a < r.du) {
        return Err("la fin précède le début");
    }
    match (&r.mode, &r.rythme) {
        (ModeResidence::Alternee, None) => return Err("une résidence alternée exige un rythme"),
        (m, Some(_)) if *m != ModeResidence::Alternee => {
            return Err("seule la résidence alternée a un rythme")
        }
        (ModeResidence::Temporaire, _) if r.au.is_none() => {
            return Err("une résidence temporaire a une date de fin")
        }
        _ => {}
    }
    match &r.rythme {
        Some(Rythme::Semaines { cycle, rang, .. }) => {
            if !(2..=CYCLE_SEMAINES_MAX).contains(cycle) {
                return Err("cycle de 2 à 8 semaines");
            }
            if rang >= cycle {
                return Err("le rang doit être inférieur au cycle");
            }
        }
        Some(Rythme::Jours {
            cycle_jours, jours, ..
        }) => {
            if !(2..=CYCLE_JOURS_MAX).contains(cycle_jours) {
                return Err("cycle de 2 à 56 jours");
            }
            if jours.is_empty() || jours.iter().any(|j| j >= cycle_jours) {
                return Err("jours de garde : au moins un, dans le cycle");
            }
            let mut v = jours.clone();
            v.sort_unstable();
            v.dedup();
            if v.len() != jours.len() {
                return Err("jour de garde en double");
            }
        }
        _ => {}
    }
    Ok(())
}

/// Les deux périodes `[du1, au1]` et `[du2, au2]` (fin ouverte = sans fin) se chevauchent-elles ?
pub fn periodes_se_chevauchent(
    du1: NaiveDate,
    au1: Option<NaiveDate>,
    du2: NaiveDate,
    au2: Option<NaiveDate>,
) -> bool {
    au1.is_none_or(|a| du2 <= a) && au2.is_none_or(|a| du1 <= a)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }
    fn f(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }
    fn principale(foyer: u128) -> Residence {
        Residence {
            foyer_id: f(foyer),
            mode: ModeResidence::Principale,
            rythme: None,
            du: d("2026-09-01"),
            au: None,
        }
    }
    fn semaines(foyer: u128, rang: u8, bascule: Bascule) -> Residence {
        Residence {
            foyer_id: f(foyer),
            mode: ModeResidence::Alternee,
            rythme: Some(Rythme::Semaines {
                cycle: 2,
                rang,
                ref_date: d("2026-09-07"),
                bascule,
            }),
            du: d("2026-09-01"),
            au: None,
        }
    }
    fn jours(foyer: u128, js: &[u16]) -> Residence {
        Residence {
            foyer_id: f(foyer),
            mode: ModeResidence::Alternee,
            rythme: Some(Rythme::Jours {
                cycle_jours: 14,
                jours: js.to_vec(),
                ref_date: d("2026-09-07"),
            }),
            du: d("2026-09-01"),
            au: None,
        }
    }

    #[test]
    fn residence_principale_seule() {
        assert_eq!(
            foyer_du_jour(&[principale(1)], &[], d("2026-10-14")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&[principale(1)], &[], d("2026-08-31")),
            FoyerDuJour::Aucun
        );
        assert_eq!(foyer_du_jour(&[], &[], d("2026-10-14")), FoyerDuJour::Aucun);
    }

    #[test]
    fn une_semaine_sur_deux_bascule_le_lundi() {
        let r = [
            semaines(1, 0, Bascule::Lundi),
            semaines(2, 1, Bascule::Lundi),
        ];
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-07")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-13")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-14")),
            FoyerDuJour::Un(f(2))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-21")),
            FoyerDuJour::Un(f(1))
        );
        // Avant la référence : le cycle se prolonge vers le passé.
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-02")),
            FoyerDuJour::Un(f(2))
        );
    }

    #[test]
    fn bascule_du_vendredi_soir_le_vendredi_journee_reste_a_l_ancien_foyer() {
        let r = [
            semaines(1, 0, Bascule::VendrediSoir),
            semaines(2, 1, Bascule::VendrediSoir),
        ];
        // Semaine du foyer 1 : du samedi 5 au vendredi 11 septembre (journée) ; la référence tombe le lundi 7.
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-05")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-11")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-12")),
            FoyerDuJour::Un(f(2))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-18")),
            FoyerDuJour::Un(f(2))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-19")),
            FoyerDuJour::Un(f(1))
        );
    }

    #[test]
    fn alternance_deux_deux_cinq_cinq_sur_une_annee() {
        let a = [0u16, 1, 4, 5, 6, 7, 8];
        let b = [2u16, 3, 9, 10, 11, 12, 13];
        let r = [jours(1, &a), jours(2, &b)];
        let mut chez_a = 0_i32;
        let mut chez_b = 0_i32;
        let mut jour = d("2026-09-01");
        while jour <= d("2027-06-30") {
            match foyer_du_jour(&r, &[], jour) {
                FoyerDuJour::Un(x) if x == f(1) => chez_a += 1,
                FoyerDuJour::Un(x) if x == f(2) => chez_b += 1,
                autre => panic!("{jour} : {autre:?}"),
            }
            jour += Duration::days(1);
        }
        // Parité : sur une année, moitié-moitié à un cycle près.
        assert!((chez_a - chez_b).abs() <= 7, "{chez_a} / {chez_b}");
        // Pas de la 2-2-5-5 : lundi 7 sept. = position 0 (A), mercredi 9 = position 2 (B), lundi 14 = position 7 (A).
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-07")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-09")),
            FoyerDuJour::Un(f(2))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-14")),
            FoyerDuJour::Un(f(1))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-09-16")),
            FoyerDuJour::Un(f(2))
        );
    }

    #[test]
    fn rythme_libre_ou_incomplet_appelle_les_deux() {
        let libre = |foyer| Residence {
            foyer_id: f(foyer),
            mode: ModeResidence::Alternee,
            rythme: Some(Rythme::Libre),
            du: d("2026-09-01"),
            au: None,
        };
        assert_eq!(
            foyer_du_jour(&[libre(1), libre(2)], &[], d("2026-10-01")),
            FoyerDuJour::Plusieurs(vec![f(1), f(2)])
        );
        // Un seul foyer renseigné, et le jour n'est pas le sien : on ne devine pas, on rend ce foyer connu seul.
        let seul = [semaines(1, 0, Bascule::Lundi)];
        assert_eq!(
            foyer_du_jour(&seul, &[], d("2026-09-14")),
            FoyerDuJour::Un(f(1))
        );
    }

    #[test]
    fn exception_active_prime_puis_retour_au_rythme() {
        let r = [
            semaines(1, 0, Bascule::Lundi),
            semaines(2, 1, Bascule::Lundi),
        ];
        let e = [ExceptionResidence {
            foyer_id: f(2),
            du: d("2026-09-08"),
            au: d("2026-09-10"),
            statut: StatutException::Active,
        }];
        assert_eq!(
            foyer_du_jour(&r, &e, d("2026-09-09")),
            FoyerDuJour::Un(f(2))
        );
        assert_eq!(
            foyer_du_jour(&r, &e, d("2026-09-11")),
            FoyerDuJour::Un(f(1))
        );
    }

    #[test]
    fn exception_contestee_appelle_les_deux_annulee_est_ignoree() {
        let r = [principale(1)];
        let mut e = [ExceptionResidence {
            foyer_id: f(2),
            du: d("2026-10-01"),
            au: d("2026-10-05"),
            statut: StatutException::Contestee,
        }];
        assert_eq!(
            foyer_du_jour(&r, &e, d("2026-10-02")),
            FoyerDuJour::Plusieurs(vec![f(2), f(1)])
        );
        e[0].statut = StatutException::Annulee;
        assert_eq!(
            foyer_du_jour(&r, &e, d("2026-10-02")),
            FoyerDuJour::Un(f(1))
        );
    }

    #[test]
    fn residence_temporaire_remplace_la_principale_pendant_sa_duree() {
        let mut r = vec![principale(1)];
        r.push(Residence {
            foyer_id: f(3),
            mode: ModeResidence::Temporaire,
            rythme: None,
            du: d("2026-11-02"),
            au: Some(d("2026-11-20")),
        });
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-11-10")),
            FoyerDuJour::Un(f(3))
        );
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-11-21")),
            FoyerDuJour::Un(f(1))
        );
    }

    #[test]
    fn secondaire_n_entre_pas_dans_le_calcul() {
        let mut r = vec![principale(1)];
        r.push(Residence {
            foyer_id: f(4),
            mode: ModeResidence::Secondaire,
            rythme: None,
            du: d("2026-09-01"),
            au: None,
        });
        assert_eq!(
            foyer_du_jour(&r, &[], d("2026-10-10")),
            FoyerDuJour::Un(f(1))
        );
    }

    #[test]
    fn apercu_de_quatre_semaines() {
        let r = [
            semaines(1, 0, Bascule::Lundi),
            semaines(2, 1, Bascule::Lundi),
        ];
        let a = apercu(&r, &[], d("2026-09-07"), 28);
        assert_eq!(a.len(), 28);
        assert_eq!(a[0], (d("2026-09-07"), FoyerDuJour::Un(f(1))));
        assert_eq!(a[7].1, FoyerDuJour::Un(f(2)));
        assert_eq!(a[27].1, FoyerDuJour::Un(f(2)));
    }

    #[test]
    fn verification_des_residences() {
        assert!(verifier_residence(&principale(1)).is_ok());
        assert!(verifier_residence(&semaines(1, 0, Bascule::Lundi)).is_ok());
        let mut sans_rythme = principale(1);
        sans_rythme.mode = ModeResidence::Alternee;
        assert!(verifier_residence(&sans_rythme).is_err());
        let mut rythme_sur_principale = semaines(1, 0, Bascule::Lundi);
        rythme_sur_principale.mode = ModeResidence::Principale;
        assert!(verifier_residence(&rythme_sur_principale).is_err());
        assert!(verifier_residence(&semaines(1, 2, Bascule::Lundi)).is_err());
        assert!(verifier_residence(&jours(1, &[0, 14])).is_err());
        assert!(verifier_residence(&jours(1, &[3, 3])).is_err());
        let mut temporaire = principale(1);
        temporaire.mode = ModeResidence::Temporaire;
        assert!(verifier_residence(&temporaire).is_err());
        temporaire.au = Some(d("2026-10-01"));
        assert!(verifier_residence(&temporaire).is_ok());
    }

    #[test]
    fn chevauchement_de_periodes() {
        assert!(periodes_se_chevauchent(
            d("2026-01-01"),
            None,
            d("2026-06-01"),
            Some(d("2026-06-30"))
        ));
        assert!(!periodes_se_chevauchent(
            d("2026-01-01"),
            Some(d("2026-05-31")),
            d("2026-06-01"),
            None
        ));
        assert!(periodes_se_chevauchent(
            d("2026-01-01"),
            Some(d("2026-06-01")),
            d("2026-06-01"),
            None
        ));
    }
}
