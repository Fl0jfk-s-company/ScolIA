//! Socle 23, lot B1 : règles pures de la planification des conseils de classe (`23_BULLETINS.md` §7.1, §7.2, R-B2, R-B4).
//!
//! * machine d'états (`EtatConseil`) : la même table de transitions que le déclencheur SQL `cns_conseil_garde` ;
//! * contrôles de planification : un **refus** bloque, un **avertissement** informe (R-B03, R-B04) ;
//! * présidence effective : la délégation la plus récente qui couvre l'instant l'emporte (CB-01) ;
//! * fenêtre du conseil (21 §14.3) : du jour de l'arrêt de la classe à J+7 du conseil ;
//! * mentions : « avertissement » et « blâme » sont des sanctions, jamais des mentions (R-B4).
//!
//! Aucune lecture en base, aucune heure réelle : chaque fonction reçoit ses instants.

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use uuid::Uuid;

/// Durée supposée d'un conseil sans heure de fin, pour détecter les chevauchements.
pub const DUREE_PAR_DEFAUT_MINUTES: i64 = 90;
/// Avant cette heure locale, les parents délégués sont rarement disponibles (avertissement R-B03).
pub const HEURE_PARENTS_DELEGUES: u32 = 17;
/// Jours après le conseil pendant lesquels la fenêtre reste ouverte (21 §14.3).
pub const FENETRE_APRES_CONSEIL_JOURS: i64 = 7;
/// Durée de réouverture par défaut (S23-04) et bornes acceptées.
pub const REOUVERTURE_DEFAUT_HEURES: i64 = 48;
pub const REOUVERTURE_MAX_HEURES: i64 = 24 * 14;
/// Conseils attendus dans l'année (R-B04) : 3, ou 2 en lycée professionnel.
pub const CONSEILS_PAR_AN: usize = 3;
pub const CONSEILS_PAR_AN_LP: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatConseil {
    Planifie,
    Prepare,
    EnSeance,
    Tenu,
    Reouvert,
    Clos,
    Annule,
}

impl EtatConseil {
    pub fn code(self) -> &'static str {
        match self {
            EtatConseil::Planifie => "planifie",
            EtatConseil::Prepare => "prepare",
            EtatConseil::EnSeance => "en_seance",
            EtatConseil::Tenu => "tenu",
            EtatConseil::Reouvert => "reouvert",
            EtatConseil::Clos => "clos",
            EtatConseil::Annule => "annule",
        }
    }

    pub fn depuis_code(c: &str) -> Option<EtatConseil> {
        Some(match c {
            "planifie" => EtatConseil::Planifie,
            "prepare" => EtatConseil::Prepare,
            "en_seance" => EtatConseil::EnSeance,
            "tenu" => EtatConseil::Tenu,
            "reouvert" => EtatConseil::Reouvert,
            "clos" => EtatConseil::Clos,
            "annule" => EtatConseil::Annule,
            _ => return None,
        })
    }

    pub const TOUS: [EtatConseil; 7] = [
        EtatConseil::Planifie,
        EtatConseil::Prepare,
        EtatConseil::EnSeance,
        EtatConseil::Tenu,
        EtatConseil::Reouvert,
        EtatConseil::Clos,
        EtatConseil::Annule,
    ];

    /// Même table que le déclencheur SQL (une divergence est un bogue : test de cohérence côté base).
    pub fn peut_passer_a(self, vers: EtatConseil) -> bool {
        use EtatConseil::*;
        matches!(
            (self, vers),
            (Planifie, Prepare)
                | (Planifie, Annule)
                | (Prepare, EnSeance)
                | (Prepare, Planifie)
                | (Prepare, Annule)
                | (EnSeance, Tenu)
                | (Tenu, Reouvert)
                | (Tenu, Clos)
                | (Reouvert, Tenu)
        )
    }

    /// Date, présidence, salle et secrétaire ne se changent plus (R-B2).
    pub fn est_verrouille(self) -> bool {
        matches!(
            self,
            EtatConseil::Tenu | EtatConseil::Clos | EtatConseil::Annule
        )
    }

    /// On peut encore déplacer ou reprogrammer le conseil.
    pub fn est_modifiable(self) -> bool {
        matches!(self, EtatConseil::Planifie | EtatConseil::Prepare)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusPlanification {
    /// Le conseil précède l'arrêt de la classe : il n'aurait rien à examiner.
    AvantArretDeLaClasse,
    FinAvantDebut,
}

impl std::fmt::Display for RefusPlanification {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RefusPlanification::AvantArretDeLaClasse => {
                write!(
                    f,
                    "le conseil ne peut pas avoir lieu avant la date d'arrêt de la classe"
                )
            }
            RefusPlanification::FinAvantDebut => write!(f, "la fin du conseil précède son début"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Avertissement {
    /// Horaire sans doute incompatible avec les parents délégués (R-B03).
    HoraireParentsDelegues,
    /// Moins de conseils que prévu dans l'année (R-B04).
    PeuDeConseils,
    /// Un participant est convoqué à un autre conseil au même moment.
    ParticipantEnConflit,
}

/// Début, fin et date d'arrêt : refuse un conseil avant l'arrêt de sa classe. Sans date d'arrêt connue, aucun refus
/// (la planification précède souvent l'arrêt, J-7) : le rapport de préparation (B2) la réclamera.
pub fn controler_dates(
    debut_local: NaiveDateTime,
    fin_locale: Option<NaiveDateTime>,
    date_arret: Option<NaiveDate>,
) -> Result<(), RefusPlanification> {
    if fin_locale.is_some_and(|f| f <= debut_local) {
        return Err(RefusPlanification::FinAvantDebut);
    }
    if date_arret.is_some_and(|a| debut_local.date() < a) {
        return Err(RefusPlanification::AvantArretDeLaClasse);
    }
    Ok(())
}

/// Avertissement « parents délégués » : un conseil qui commence avant 17 h (R-B03). Désactivable par l'établissement.
pub fn avertissement_horaire(debut_local: NaiveTime, actif: bool) -> Option<Avertissement> {
    (actif && debut_local < NaiveTime::from_hms_opt(HEURE_PARENTS_DELEGUES, 0, 0).unwrap())
        .then_some(Avertissement::HoraireParentsDelegues)
}

/// Avertissement R-B04 : moins de 3 conseils dans l'année (2 en lycée professionnel).
pub fn avertissement_nombre_de_conseils(
    planifies: usize,
    lycee_pro: bool,
) -> Option<Avertissement> {
    let attendu = if lycee_pro {
        CONSEILS_PAR_AN_LP
    } else {
        CONSEILS_PAR_AN
    };
    (planifies < attendu).then_some(Avertissement::PeuDeConseils)
}

fn fin_effective(debut: DateTime<Utc>, fin: Option<DateTime<Utc>>) -> DateTime<Utc> {
    fin.unwrap_or(debut + Duration::minutes(DUREE_PAR_DEFAUT_MINUTES))
}

/// Deux créneaux se chevauchent (bornes ouvertes : l'un finit quand l'autre commence = pas de conflit).
pub fn se_chevauchent(
    a: (DateTime<Utc>, Option<DateTime<Utc>>),
    b: (DateTime<Utc>, Option<DateTime<Utc>>),
) -> bool {
    a.0 < fin_effective(b.0, b.1) && b.0 < fin_effective(a.0, a.1)
}

/// Créneau d'un conseil : identifiant, début, fin éventuelle.
pub type CreneauConseil = (Uuid, DateTime<Utc>, Option<DateTime<Utc>>);

/// Identifiants des conseils (autres que `ignore`) qui chevauchent le créneau donné.
pub fn conflits(
    creneau: (DateTime<Utc>, Option<DateTime<Utc>>),
    autres: &[CreneauConseil],
    ignore: Option<Uuid>,
) -> Vec<Uuid> {
    autres
        .iter()
        .filter(|(id, d, f)| Some(*id) != ignore && se_chevauchent(creneau, (*d, *f)))
        .map(|(id, _, _)| *id)
        .collect()
}

/// Délégation de présidence : (délégué, du, au, instant de création pour départager).
#[derive(Debug, Clone, Copy)]
pub struct DelegationPresidence {
    pub delegue: Uuid,
    pub du: DateTime<Utc>,
    pub au: DateTime<Utc>,
    pub creee_le: DateTime<Utc>,
}

/// Président effectif à l'instant `a` : la délégation couvrant `a` créée en dernier l'emporte (CB-01, changeable le jour
/// même) ; sans délégation, le président désigné.
pub fn president_effectif(
    designe: Uuid,
    delegations: &[DelegationPresidence],
    a: DateTime<Utc>,
) -> Uuid {
    delegations
        .iter()
        .filter(|d| d.du <= a && a < d.au)
        .max_by_key(|d| d.creee_le)
        .map(|d| d.delegue)
        .unwrap_or(designe)
}

/// Fenêtre du conseil (21 §14.3) : du jour de l'arrêt de la classe à J+7 du conseil, bornes comprises.
pub fn fenetre(
    date_arret: NaiveDate,
    jour_du_conseil: NaiveDate,
) -> Option<(NaiveDate, NaiveDate)> {
    let fin = jour_du_conseil + Duration::days(FENETRE_APRES_CONSEIL_JOURS);
    (date_arret <= fin).then_some((date_arret, fin))
}

pub fn dans_la_fenetre(fenetre: (NaiveDate, NaiveDate), jour: NaiveDate) -> bool {
    fenetre.0 <= jour && jour <= fenetre.1
}

/// Libellé de mention interdit (R-B4) : « avertissement » ou « blâme » (avec ou sans accent), quelle que soit la casse.
pub fn libelle_mention_interdit(libelle: &str) -> bool {
    let l = libelle.to_lowercase();
    l.contains("avertissement") || l.contains("blâme") || l.contains("blame")
}

/// Durée de réouverture : défaut 48 h, au plus 14 jours, jamais nulle (R-B2).
pub fn duree_reouverture(heures: Option<i64>) -> Result<Duration, &'static str> {
    let h = heures.unwrap_or(REOUVERTURE_DEFAUT_HEURES);
    if !(1..=REOUVERTURE_MAX_HEURES).contains(&h) {
        return Err("durée de réouverture invalide (1 heure à 14 jours)");
    }
    Ok(Duration::hours(h))
}

/// Une réouverture est échue : le conseil doit être de nouveau tenu avant d'autres gestes.
pub fn reouverture_echue(rouvert_jusqu_au: DateTime<Utc>, maintenant: DateTime<Utc>) -> bool {
    maintenant >= rouvert_jusqu_au
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn t(j: u32, h: u32, m: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, j, h, m, 0).unwrap()
    }
    fn d(j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, j).unwrap()
    }

    #[test]
    fn machine_d_etats_complete() {
        use EtatConseil::*;
        let permis = [
            (Planifie, Prepare),
            (Planifie, Annule),
            (Prepare, EnSeance),
            (Prepare, Planifie),
            (Prepare, Annule),
            (EnSeance, Tenu),
            (Tenu, Reouvert),
            (Tenu, Clos),
            (Reouvert, Tenu),
        ];
        for a in EtatConseil::TOUS {
            for b in EtatConseil::TOUS {
                assert_eq!(
                    a.peut_passer_a(b),
                    permis.contains(&(a, b)),
                    "{a:?} → {b:?}"
                );
            }
        }
        for e in EtatConseil::TOUS {
            assert_eq!(EtatConseil::depuis_code(e.code()), Some(e));
        }
        assert!(Tenu.est_verrouille() && Clos.est_verrouille() && Annule.est_verrouille());
        assert!(!Reouvert.est_verrouille() && !EnSeance.est_verrouille());
    }

    #[test]
    fn conseil_avant_l_arret_refuse_et_fin_avant_debut_refusee() {
        let debut = d(10).and_hms_opt(18, 0, 0).unwrap();
        assert_eq!(
            controler_dates(debut, None, Some(d(11))),
            Err(RefusPlanification::AvantArretDeLaClasse)
        );
        assert_eq!(controler_dates(debut, None, Some(d(10))), Ok(()));
        assert_eq!(controler_dates(debut, None, None), Ok(()));
        assert_eq!(
            controler_dates(debut, Some(debut), None),
            Err(RefusPlanification::FinAvantDebut)
        );
    }

    #[test]
    fn avertissements_horaire_et_nombre() {
        let h = |h| NaiveTime::from_hms_opt(h, 0, 0).unwrap();
        assert_eq!(
            avertissement_horaire(h(16), true),
            Some(Avertissement::HoraireParentsDelegues)
        );
        assert_eq!(avertissement_horaire(h(17), true), None);
        assert_eq!(avertissement_horaire(h(10), false), None);
        assert_eq!(
            avertissement_nombre_de_conseils(2, false),
            Some(Avertissement::PeuDeConseils)
        );
        assert_eq!(avertissement_nombre_de_conseils(3, false), None);
        assert_eq!(avertissement_nombre_de_conseils(2, true), None);
        assert_eq!(
            avertissement_nombre_de_conseils(1, true),
            Some(Avertissement::PeuDeConseils)
        );
    }

    #[test]
    fn chevauchement_bornes_ouvertes_et_duree_par_defaut() {
        let a = (t(10, 17, 0), Some(t(10, 18, 0)));
        assert!(se_chevauchent(a, (t(10, 17, 30), None)));
        assert!(
            !se_chevauchent(a, (t(10, 18, 0), None)),
            "l'un finit quand l'autre commence"
        );
        assert!(
            se_chevauchent((t(10, 17, 0), None), (t(10, 18, 29), None)),
            "90 minutes par défaut"
        );
        assert!(!se_chevauchent((t(10, 17, 0), None), (t(10, 18, 30), None)));
        let (x, y) = (Uuid::new_v4(), Uuid::new_v4());
        let autres = [(x, t(10, 17, 30), None), (y, t(11, 9, 0), None)];
        assert_eq!(conflits(a, &autres, None), vec![x]);
        assert!(conflits(a, &autres, Some(x)).is_empty());
    }

    #[test]
    fn presidence_effective_la_delegation_la_plus_recente_l_emporte() {
        let (pres, d1, d2) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
        let dels = [
            DelegationPresidence {
                delegue: d1,
                du: t(10, 0, 0),
                au: t(11, 0, 0),
                creee_le: t(9, 8, 0),
            },
            DelegationPresidence {
                delegue: d2,
                du: t(10, 12, 0),
                au: t(10, 20, 0),
                creee_le: t(10, 8, 0),
            },
        ];
        assert_eq!(
            president_effectif(pres, &dels, t(9, 12, 0)),
            pres,
            "avant toute délégation"
        );
        assert_eq!(president_effectif(pres, &dels, t(10, 9, 0)), d1);
        assert_eq!(
            president_effectif(pres, &dels, t(10, 13, 0)),
            d2,
            "la plus récente"
        );
        assert_eq!(
            president_effectif(pres, &dels, t(10, 20, 0)),
            d1,
            "borne haute exclue"
        );
        assert_eq!(president_effectif(pres, &dels, t(11, 0, 0)), pres);
    }

    #[test]
    fn fenetre_du_conseil() {
        assert_eq!(fenetre(d(1), d(10)), Some((d(1), d(17))));
        assert_eq!(
            fenetre(d(20), d(10)),
            None,
            "arrêt après J+7 : pas de fenêtre"
        );
        let f = (d(1), d(17));
        assert!(dans_la_fenetre(f, d(1)) && dans_la_fenetre(f, d(17)));
        assert!(!dans_la_fenetre(f, d(18)));
    }

    #[test]
    fn mentions_sanctions_interdites() {
        for m in [
            "Avertissement travail",
            "BLÂME",
            "blame de conduite",
            "Mise en garde, avertissement",
        ] {
            assert!(libelle_mention_interdit(m), "{m}");
        }
        for m in ["Félicitations", "Mise en garde (travail)", "Encouragements"] {
            assert!(!libelle_mention_interdit(m), "{m}");
        }
    }

    #[test]
    fn duree_de_reouverture() {
        assert_eq!(duree_reouverture(None), Ok(Duration::hours(48)));
        assert!(duree_reouverture(Some(0)).is_err());
        assert!(duree_reouverture(Some(24 * 14 + 1)).is_err());
        assert_eq!(duree_reouverture(Some(24 * 14)), Ok(Duration::hours(336)));
        assert!(reouverture_echue(t(10, 0, 0), t(10, 0, 0)));
        assert!(!reouverture_echue(t(10, 0, 1), t(10, 0, 0)));
    }
}
