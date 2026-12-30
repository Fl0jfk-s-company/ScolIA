//! Socle 8, lot N5 (première partie, règles pures) — garde-fous de l'expéditeur SMS (`08_NOTIFICATIONS.md`
//! CN-23, CN-40, CN-63, CN-64, CN-76, R-N54, R-N55, R-N69).
//!
//! Aucune base, aucun appel fournisseur : ces fonctions décident, l'expéditeur (suite du lot N5, après l'essai sur
//! le compte OVH de recette fourni par Florian) les applique. Les seuils sont des **paramètres** ([H] à ajuster à
//! l'essai), pas des constantes cachées.

use super::contrat::Urgence;
use chrono::NaiveTime;

/// Sens d'une réponse entrante (SMS reçu sur le numéro d'envoi), CN-23.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReponseEntrante {
    /// Opposition : « STOP » ou « ARRÊT » seul, quelle que soit la casse, les accents ou la ponctuation finale.
    Stop,
    /// Reprise : « START » ou « REPRENDRE » seul.
    Reprise,
    /// Tout le reste : jamais une opposition par déduction (« je ne veux plus de retard » n'est pas un STOP).
    Autre,
}

pub fn classer_reponse(texte: &str) -> ReponseEntrante {
    let t: String = texte
        .trim()
        .trim_matches(|c: char| c.is_ascii_punctuation() || c.is_whitespace())
        .chars()
        .map(|c| match c {
            'Ê' | 'ê' | 'É' | 'é' | 'È' | 'è' => 'e',
            c => c.to_ascii_lowercase(),
        })
        .collect();
    match t.as_str() {
        "stop" | "arret" | "stop sms" | "stoptout" => ReponseEntrante::Stop,
        "start" | "reprendre" => ReponseEntrante::Reprise,
        _ => ReponseEntrante::Autre,
    }
}

/// Une opposition arrête les natures désactivables ; les urgences U3 et la sécurité du compte restent (Q-N6).
pub fn opposition_arrete(urgence: Urgence, securite_compte: bool) -> bool {
    urgence < Urgence::U3 && !securite_compte
}

/// Garde-fou nocturne **de l'expéditeur**, indépendant du planificateur (R-N54, CN-64) : aucune remise externe
/// non U3 entre `debut` et `fin` (21 h 00 – 6 h 00 par défaut) à l'heure de l'établissement.
pub fn nuit_interdite(heure_locale: NaiveTime, urgence: Urgence, securite_compte: bool) -> bool {
    if urgence == Urgence::U3 || securite_compte {
        return false;
    }
    let (debut, fin) = (
        NaiveTime::from_hms_opt(21, 0, 0).unwrap(),
        NaiveTime::from_hms_opt(6, 0, 0).unwrap(),
    );
    heure_locale >= debut || heure_locale < fin
}

/// État d'un SMS transmis au regard de son accusé (CN-40, CN-56) : seul « remis » prouve la remise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatTransmis {
    /// Transmis, accusé attendu dans la validité du SMS.
    EnAttente,
    /// Validité dépassée sans accusé : « non remis (inconnu) », jamais « reçu ».
    NonRemisInconnu,
    Remis,
}

pub fn etat_transmis(
    minutes_depuis_transmission: i64,
    validite_min: i64,
    accuse_recu: bool,
) -> EtatTransmis {
    if accuse_recu {
        EtatTransmis::Remis
    } else if minutes_depuis_transmission > validite_min {
        EtatTransmis::NonRemisInconnu
    } else {
        EtatTransmis::EnAttente
    }
}

/// Fenêtre glissante des envois de la dernière période : le disjoncteur d'accusés (CN-63) s'ouvre quand le
/// fournisseur accepte les envois mais n'en confirme presque aucun.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FenetreAccuses {
    /// SMS transmis assez anciens pour qu'un accusé soit attendu (au-delà de `delai_attendu_min`).
    pub attendus: u32,
    pub accuses: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeuilsDisjoncteur {
    /// En dessous de cet effectif, aucune décision (un numéro faux n'ouvre pas le disjoncteur).
    pub effectif_min: u32,
    /// Taux d'accusés minimal, en pourcentage.
    pub taux_min_pct: u32,
}

impl Default for SeuilsDisjoncteur {
    fn default() -> Self {
        SeuilsDisjoncteur {
            effectif_min: 20,
            taux_min_pct: 30,
        }
    }
}

/// `true` : disjoncteur ouvert, les avis U2 basculent vers un autre canal (R-N69) et un bandeau « SMS non
/// confirmés » s'affiche ; l'ENT et les U3 ne sont jamais retenus par lui.
pub fn disjoncteur_ouvert(f: FenetreAccuses, s: SeuilsDisjoncteur) -> bool {
    f.attendus >= s.effectif_min
        && u64::from(f.accuses) * 100 < u64::from(f.attendus) * u64::from(s.taux_min_pct)
}

/// Budget mensuel de SMS (en segments) avec réserve réservée aux urgences (U3, sécurité du compte).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub mensuel: u32,
    pub reserve: u32,
    pub consomme: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionBudget {
    Autorise,
    /// Budget courant épuisé : seules les urgences passent, sur la réserve.
    RefuseHorsReserve,
    Epuise,
}

pub fn decider_budget(
    b: Budget,
    segments: u32,
    urgence: Urgence,
    securite_compte: bool,
) -> DecisionBudget {
    let courant = b.mensuel.saturating_sub(b.reserve);
    let apres = b.consomme.saturating_add(segments);
    if apres <= courant {
        DecisionBudget::Autorise
    } else if urgence == Urgence::U3 || securite_compte {
        if apres <= b.mensuel {
            DecisionBudget::Autorise
        } else {
            DecisionBudget::Epuise
        }
    } else {
        DecisionBudget::RefuseHorsReserve
    }
}

/// SMS vers l'étranger (CN-76) : réservé aux U2 et U3, l'e-mail et le push d'abord.
pub fn etranger_autorise(urgence: Urgence) -> bool {
    urgence >= Urgence::U2
}

/// Un numéro n'est joignable par SMS que s'il est un mobile (CN-53) : en France, 06 / 07 (+336 / +337).
pub fn est_mobile_fr(numero_e164: &str) -> bool {
    numero_e164
        .strip_prefix("+33")
        .is_some_and(|r| r.len() == 9 && (r.starts_with('6') || r.starts_with('7')))
        && numero_e164[1..].chars().all(|c| c.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(a: u32, b: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(a, b, 0).unwrap()
    }

    #[test]
    fn stop_seul_est_une_opposition() {
        for t in ["STOP", " stop ", "Stop.", "ARRÊT", "arret !", "STOP SMS"] {
            assert_eq!(classer_reponse(t), ReponseEntrante::Stop, "{t}");
        }
        for t in ["START", "reprendre"] {
            assert_eq!(classer_reponse(t), ReponseEntrante::Reprise, "{t}");
        }
        for t in [
            "oui",
            "Merci",
            "stop les retards svp",
            "",
            "je veux arrêter de recevoir",
        ] {
            assert_eq!(classer_reponse(t), ReponseEntrante::Autre, "{t}");
        }
    }

    #[test]
    fn l_opposition_ne_coupe_ni_la_surete_ni_la_securite_du_compte() {
        assert!(opposition_arrete(Urgence::U2, false));
        assert!(!opposition_arrete(Urgence::U3, false));
        assert!(!opposition_arrete(Urgence::U1, true));
    }

    #[test]
    fn garde_nocturne_independant_du_planificateur() {
        assert!(nuit_interdite(h(2, 0), Urgence::U1, false));
        assert!(nuit_interdite(h(21, 0), Urgence::U2, false));
        assert!(nuit_interdite(h(5, 59), Urgence::U0, false));
        assert!(!nuit_interdite(h(6, 0), Urgence::U2, false));
        assert!(!nuit_interdite(h(20, 59), Urgence::U2, false));
        assert!(!nuit_interdite(h(2, 0), Urgence::U3, false));
        assert!(!nuit_interdite(h(2, 0), Urgence::U1, true));
    }

    #[test]
    fn transmis_n_est_jamais_recu_sans_accuse() {
        assert_eq!(etat_transmis(5, 60, false), EtatTransmis::EnAttente);
        assert_eq!(etat_transmis(61, 60, false), EtatTransmis::NonRemisInconnu);
        assert_eq!(etat_transmis(61, 60, true), EtatTransmis::Remis);
    }

    #[test]
    fn disjoncteur_sur_le_taux_d_accuses() {
        let s = SeuilsDisjoncteur::default();
        // Trop peu d'envois : un numéro faux ne coupe rien.
        assert!(!disjoncteur_ouvert(
            FenetreAccuses {
                attendus: 5,
                accuses: 0
            },
            s
        ));
        // Fournisseur silencieux (CN-63).
        assert!(disjoncteur_ouvert(
            FenetreAccuses {
                attendus: 40,
                accuses: 2
            },
            s
        ));
        // Taux sain, et pile au seuil : fermé.
        assert!(!disjoncteur_ouvert(
            FenetreAccuses {
                attendus: 40,
                accuses: 30
            },
            s
        ));
        assert!(!disjoncteur_ouvert(
            FenetreAccuses {
                attendus: 100,
                accuses: 30
            },
            s
        ));
        assert!(disjoncteur_ouvert(
            FenetreAccuses {
                attendus: 100,
                accuses: 29
            },
            s
        ));
    }

    #[test]
    fn budget_et_reserve_pour_les_urgences() {
        let b = Budget {
            mensuel: 1000,
            reserve: 100,
            consomme: 890,
        };
        assert_eq!(
            decider_budget(b, 10, Urgence::U1, false),
            DecisionBudget::Autorise
        );
        assert_eq!(
            decider_budget(b, 11, Urgence::U1, false),
            DecisionBudget::RefuseHorsReserve
        );
        assert_eq!(
            decider_budget(b, 11, Urgence::U3, false),
            DecisionBudget::Autorise
        );
        assert_eq!(
            decider_budget(b, 11, Urgence::U2, true),
            DecisionBudget::Autorise
        );
        let vide = Budget { consomme: 995, ..b };
        assert_eq!(
            decider_budget(vide, 6, Urgence::U3, false),
            DecisionBudget::Epuise
        );
        assert_eq!(
            decider_budget(
                Budget {
                    consomme: u32::MAX,
                    ..b
                },
                5,
                Urgence::U3,
                false
            ),
            DecisionBudget::Epuise
        );
    }

    #[test]
    fn etranger_et_fixes() {
        assert!(!etranger_autorise(Urgence::U1));
        assert!(etranger_autorise(Urgence::U2));
        assert!(est_mobile_fr("+33612345678") && est_mobile_fr("+33712345678"));
        assert!(!est_mobile_fr("+33112345678"), "fixe");
        assert!(!est_mobile_fr("+212612345678"));
        assert!(!est_mobile_fr("+3361234567"));
        assert!(!est_mobile_fr("+33612a45678"));
    }
}
