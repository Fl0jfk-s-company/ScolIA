//! Socle 40 (restauration), lot R1 — le **droit au repas** : une seule fonction (R-RS5) pour la prévision, le
//! passage, la famille et la facture (corrige DC-07 : la prévision excluait les élèves en voyage, la facture au
//! forfait les comptait).
//!
//! Pour un élève, un jour et un service :
//! 1. **ouvert ?** le service est-il ouvert ce jour (jours d'ouverture, fermetures) ? sinon : rien ;
//! 2. **dû ?** forfait : le jour est un jour de l'inscription ; réservation : une réservation confirmée existe ;
//!    ticket : jamais dû, payé au passage ;
//! 3. **non-repas ?** si dû, une **cause** codée (R-RS7) retire le repas ; la cause la plus forte l'emporte, toutes
//!    sont gardées pour l'explication ;
//! 4. résultat : `du`, `non_du` (+ cause), `hors_droit` (servi sans droit), ou `rien`.
//!
//! Fonctions pures : aucune lecture de base, aucun texte libre (phrases fixes, D-023).

use chrono::{Duration, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};

use crate::repas::JoursMasque;

/// Formule d'un service : ce qui rend un repas dû.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormuleCode {
    Forfait,
    Reservation,
    Ticket,
}

impl FormuleCode {
    pub const TOUTES: [FormuleCode; 3] = [Self::Forfait, Self::Reservation, Self::Ticket];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Forfait => "forfait",
            Self::Reservation => "reservation",
            Self::Ticket => "ticket",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.as_str() == s.trim())
    }
}

/// Cause (codée) d'un non-repas. Jamais de texte libre (R-RS7). L'ordre de [`CauseNonRepas::force`] décide de la
/// cause principale quand plusieurs s'appliquent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CauseNonRepas {
    Fermeture,
    Exclusion,
    SortieScolaire,
    Voyage,
    Stage,
    InternatAbsent,
    AbsenceJustifiee,
    AbsenceAnnoncee,
    PanierFamille,
    AnnulationFamille,
    DecisionEtablissement,
    RendezVous,
    Autre,
}

impl CauseNonRepas {
    pub const TOUTES: [CauseNonRepas; 13] = [
        Self::Fermeture,
        Self::Exclusion,
        Self::SortieScolaire,
        Self::Voyage,
        Self::Stage,
        Self::InternatAbsent,
        Self::AbsenceJustifiee,
        Self::AbsenceAnnoncee,
        Self::PanierFamille,
        Self::AnnulationFamille,
        Self::DecisionEtablissement,
        Self::RendezVous,
        Self::Autre,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fermeture => "fermeture",
            Self::Exclusion => "exclusion",
            Self::SortieScolaire => "sortie_scolaire",
            Self::Voyage => "voyage",
            Self::Stage => "stage",
            Self::InternatAbsent => "internat_absent",
            Self::AbsenceJustifiee => "absence_justifiee",
            Self::AbsenceAnnoncee => "absence_annoncee",
            Self::PanierFamille => "panier_famille",
            Self::AnnulationFamille => "annulation_famille",
            Self::DecisionEtablissement => "decision_etablissement",
            Self::RendezVous => "rendez_vous",
            Self::Autre => "autre",
        }
    }

    /// Accepte aussi `panier_fourni`, ancien code des dispenses (R0), traité comme `panier_famille`.
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.trim();
        if s == "panier_fourni" {
            return Some(Self::PanierFamille);
        }
        Self::TOUTES.into_iter().find(|c| c.as_str() == s)
    }

    /// Phrase fixe affichée à la famille (jamais un motif saisi).
    pub fn libelle(self) -> &'static str {
        match self {
            Self::Fermeture => "service fermé",
            Self::Exclusion => "exclusion",
            Self::SortieScolaire => "sortie scolaire",
            Self::Voyage => "voyage",
            Self::Stage => "stage",
            Self::InternatAbsent => "absence à l'internat",
            Self::AbsenceJustifiee => "absence justifiée",
            Self::AbsenceAnnoncee => "absence annoncée",
            Self::PanierFamille => "repas fourni par la famille",
            Self::AnnulationFamille => "annulé par la famille",
            Self::DecisionEtablissement => "décision de l'établissement",
            Self::RendezVous => "rendez-vous",
            Self::Autre => "autre cause",
        }
    }

    /// Plus la force est grande, plus la cause l'emporte. Les causes d'établissement (fermeture, exclusion, sortie)
    /// priment sur celles de la famille.
    pub fn force(self) -> u8 {
        match self {
            Self::Fermeture => 13,
            Self::Exclusion => 12,
            Self::SortieScolaire => 11,
            Self::Voyage => 10,
            Self::Stage => 9,
            Self::InternatAbsent => 8,
            Self::AbsenceJustifiee => 7,
            Self::DecisionEtablissement => 6,
            Self::AbsenceAnnoncee => 5,
            Self::PanierFamille => 4,
            Self::AnnulationFamille => 3,
            Self::RendezVous => 2,
            Self::Autre => 1,
        }
    }
}

/// Origine d'un non-repas automatique : le socle qui en est la source (R-RS6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceNonRepas {
    Calendrier,
    Absence,
    Discipline,
    Sante,
    Stage,
    Internat,
    Sortie,
    Famille,
    Etablissement,
}

impl SourceNonRepas {
    pub const TOUTES: [SourceNonRepas; 9] = [
        Self::Calendrier,
        Self::Absence,
        Self::Discipline,
        Self::Sante,
        Self::Stage,
        Self::Internat,
        Self::Sortie,
        Self::Famille,
        Self::Etablissement,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Calendrier => "calendrier",
            Self::Absence => "absence",
            Self::Discipline => "discipline",
            Self::Sante => "sante",
            Self::Stage => "stage",
            Self::Internat => "internat",
            Self::Sortie => "sortie",
            Self::Famille => "famille",
            Self::Etablissement => "etablissement",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::TOUTES.into_iter().find(|c| c.as_str() == s.trim())
    }

    /// Une source « automatique » est un fait d'un autre socle ; `famille` et `etablissement` sont des saisies.
    pub fn automatique(self) -> bool {
        !matches!(self, Self::Famille | Self::Etablissement)
    }
}

/// Ce que la fonction de droit lit pour un élève, un jour et un service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntreeDroit {
    /// Formule de l'élève à ce service ; `None` : aucune inscription ni réservation possible.
    pub formule: Option<FormuleCode>,
    /// Le service est ouvert ce jour (voir [`service_ouvert_le`]).
    pub service_ouvert: bool,
    /// Forfait : le jour est un jour de l'inscription (grille datée).
    pub jour_inscrit: bool,
    /// Réservation : une réservation confirmée existe pour ce jour.
    pub reservation_confirmee: bool,
    /// Causes de non-repas actives (non annulées) ce jour, dans n'importe quel ordre.
    pub causes: Vec<CauseNonRepas>,
    /// L'élève a effectivement passé au self (passage non annulé).
    pub a_passe: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatutDroit {
    /// Repas dû : à servir et à compter.
    Du,
    /// Repas dû mais retiré par une cause : ni servi ni compté.
    NonDu,
    /// Servi sans droit (ticket, imprévu) : compté au passage.
    HorsDroit,
    /// Rien : service fermé ou aucun droit.
    Rien,
}

impl StatutDroit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Du => "du",
            Self::NonDu => "non_du",
            Self::HorsDroit => "hors_droit",
            Self::Rien => "rien",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Droit {
    pub statut: StatutDroit,
    /// Cause qui l'emporte (statut `non_du`), ou `fermeture` quand le service est fermé.
    pub cause_principale: Option<CauseNonRepas>,
    /// Toutes les causes actives, de la plus forte à la plus faible, sans doublon (pour l'explication).
    pub causes: Vec<CauseNonRepas>,
}

/// Les causes, dédoublonnées et classées de la plus forte à la plus faible.
pub fn causes_classees(causes: &[CauseNonRepas]) -> Vec<CauseNonRepas> {
    let mut v: Vec<CauseNonRepas> = Vec::new();
    for c in causes {
        if !v.contains(c) {
            v.push(*c);
        }
    }
    v.sort_by_key(|c| std::cmp::Reverse(c.force()));
    v
}

/// Le service est ouvert un jour si ce jour figure dans ses jours d'ouverture et n'est pas une fermeture
/// (calendrier du socle 5 : vacances, jour férié, fermeture exceptionnelle).
pub fn service_ouvert_le(
    jours_ouverture: JoursMasque,
    jour: NaiveDate,
    fermetures: &[NaiveDate],
) -> bool {
    jours_ouverture.actif_le(jour) && !fermetures.contains(&jour)
}

/// **La** fonction de droit (R-RS5).
pub fn calculer_droit(e: &EntreeDroit) -> Droit {
    let causes = causes_classees(&e.causes);
    if !e.service_ouvert {
        return Droit {
            statut: StatutDroit::Rien,
            cause_principale: Some(CauseNonRepas::Fermeture),
            causes,
        };
    }
    let du = match e.formule {
        Some(FormuleCode::Forfait) => e.jour_inscrit,
        Some(FormuleCode::Reservation) => e.reservation_confirmee,
        Some(FormuleCode::Ticket) | None => false,
    };
    if du {
        return match causes.first().copied() {
            Some(c) => Droit {
                statut: StatutDroit::NonDu,
                cause_principale: Some(c),
                causes,
            },
            None => Droit {
                statut: StatutDroit::Du,
                cause_principale: None,
                causes,
            },
        };
    }
    let statut = if e.a_passe {
        StatutDroit::HorsDroit
    } else {
        StatutDroit::Rien
    };
    Droit {
        statut,
        cause_principale: None,
        causes,
    }
}

/// Phrase fixe de la famille (§8.3) : « pourquoi ce repas est-il compté ou non ? ». Aucun motif saisi.
pub fn expliquer_droit(d: &Droit) -> String {
    match d.statut {
        StatutDroit::Du => {
            "Repas compté : il est prévu à votre inscription et rien ne l'annule.".into()
        }
        StatutDroit::NonDu => {
            let c = d
                .cause_principale
                .map(CauseNonRepas::libelle)
                .unwrap_or("autre cause");
            let autres = d.causes.len().saturating_sub(1);
            if autres == 0 {
                format!("Repas non compté : {c}.")
            } else {
                format!("Repas non compté : {c} (et {autres} autre(s) cause(s)).")
            }
        }
        StatutDroit::HorsDroit => {
            "Repas pris sans réservation ni inscription : compté au passage.".into()
        }
        StatutDroit::Rien => match d.cause_principale {
            Some(CauseNonRepas::Fermeture) => "Pas de service ce jour-là.".into(),
            _ => "Aucun repas prévu ce jour-là.".into(),
        },
    }
}

/// Heure limite d'une réservation (ou de son annulation) : la veille ou le jour même, à l'heure du service
/// (par défaut le jour même à 9 h 30), heure de Paris.
pub fn limite_reservation(
    jour: NaiveDate,
    heure: Option<NaiveTime>,
    veille: bool,
) -> NaiveDateTime {
    let j = if veille {
        jour - Duration::days(1)
    } else {
        jour
    };
    // Sans heure réglée : la veille à 18 h, ou le jour même à l'heure par défaut.
    let defaut = if veille {
        NaiveTime::from_hms_opt(18, 0, 0).unwrap_or_else(crate::repas_r0::heure_limite_defaut)
    } else {
        crate::repas_r0::heure_limite_defaut()
    };
    j.and_time(heure.unwrap_or(defaut))
}

#[cfg(test)]
mod tests {
    use super::*;
    use CauseNonRepas as C;

    fn forfait() -> EntreeDroit {
        EntreeDroit {
            formule: Some(FormuleCode::Forfait),
            service_ouvert: true,
            jour_inscrit: true,
            reservation_confirmee: false,
            causes: vec![],
            a_passe: false,
        }
    }

    #[test]
    fn forfait_inscrit_sans_cause_est_du() {
        let d = calculer_droit(&forfait());
        assert_eq!(d.statut, StatutDroit::Du);
        assert_eq!(d.cause_principale, None);
    }

    #[test]
    fn dc07_le_voyage_retire_le_repas_pour_tous_les_usages() {
        // Une seule fonction : prévision et facture lisent le même résultat (corrige DC-07).
        let mut e = forfait();
        e.causes = vec![C::Voyage];
        let d = calculer_droit(&e);
        assert_eq!(d.statut, StatutDroit::NonDu);
        assert_eq!(d.cause_principale, Some(C::Voyage));
    }

    #[test]
    fn la_cause_la_plus_forte_l_emporte_et_toutes_sont_gardees() {
        let mut e = forfait();
        e.causes = vec![
            C::AbsenceAnnoncee,
            C::Exclusion,
            C::AbsenceAnnoncee,
            C::Stage,
        ];
        let d = calculer_droit(&e);
        assert_eq!(d.cause_principale, Some(C::Exclusion));
        assert_eq!(d.causes, vec![C::Exclusion, C::Stage, C::AbsenceAnnoncee]);
        assert!(expliquer_droit(&d).contains("exclusion"));
        assert!(expliquer_droit(&d).contains("2 autre"));
    }

    #[test]
    fn service_ferme_ne_doit_rien() {
        let mut e = forfait();
        e.service_ouvert = false;
        let d = calculer_droit(&e);
        assert_eq!(d.statut, StatutDroit::Rien);
        assert_eq!(expliquer_droit(&d), "Pas de service ce jour-là.");
    }

    #[test]
    fn reservation_exige_une_reservation_confirmee() {
        let mut e = forfait();
        e.formule = Some(FormuleCode::Reservation);
        e.jour_inscrit = true; // sans effet pour une réservation
        assert_eq!(calculer_droit(&e).statut, StatutDroit::Rien);
        e.reservation_confirmee = true;
        assert_eq!(calculer_droit(&e).statut, StatutDroit::Du);
    }

    #[test]
    fn ticket_jamais_du_mais_hors_droit_au_passage() {
        let mut e = forfait();
        e.formule = Some(FormuleCode::Ticket);
        assert_eq!(calculer_droit(&e).statut, StatutDroit::Rien);
        e.a_passe = true;
        assert_eq!(calculer_droit(&e).statut, StatutDroit::HorsDroit);
    }

    #[test]
    fn sans_formule_un_passage_est_hors_droit() {
        let mut e = forfait();
        e.formule = None;
        e.a_passe = true;
        assert_eq!(calculer_droit(&e).statut, StatutDroit::HorsDroit);
    }

    #[test]
    fn une_cause_sans_repas_du_ne_change_pas_le_statut() {
        let mut e = forfait();
        e.jour_inscrit = false;
        e.causes = vec![C::Voyage];
        assert_eq!(calculer_droit(&e).statut, StatutDroit::Rien);
    }

    #[test]
    fn jours_d_ouverture_et_fermetures() {
        let lun = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let sam = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        assert!(service_ouvert_le(JoursMasque::lun_ven(), lun, &[]));
        assert!(!service_ouvert_le(JoursMasque::lun_ven(), sam, &[]));
        assert!(!service_ouvert_le(JoursMasque::lun_ven(), lun, &[lun]));
    }

    #[test]
    fn codes_stables_et_ancien_code_panier() {
        for c in C::TOUTES {
            assert_eq!(C::parse(c.as_str()), Some(c));
        }
        assert_eq!(C::parse("panier_fourni"), Some(C::PanierFamille));
        assert_eq!(C::parse("texte libre"), None);
        let forces: std::collections::HashSet<u8> = C::TOUTES.iter().map(|c| c.force()).collect();
        assert_eq!(
            forces.len(),
            C::TOUTES.len(),
            "forces distinctes : l'ordre ne dépend pas de l'ordre d'arrivée"
        );
        for s in SourceNonRepas::TOUTES {
            assert_eq!(SourceNonRepas::parse(s.as_str()), Some(s));
        }
        for f in FormuleCode::TOUTES {
            assert_eq!(FormuleCode::parse(f.as_str()), Some(f));
        }
    }
}
