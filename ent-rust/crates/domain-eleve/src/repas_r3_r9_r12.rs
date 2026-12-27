//! Socle 40 (restauration), lots R2, R3, R9 et R12 : règles **pures** du self (carte verte ou orange), de la
//! prévision des effectifs, du gaspillage et de l'hygiène. Aucune lecture de base, aucune horloge.

use chrono::{Duration, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::repas_droit::StatutDroit;

// ── R2 : ce que le self voit (§10.2, S-4007) ───────────────────────────────────────────────────

/// Pourquoi la carte est orange. Jamais d'argent, de motif d'absence ni de santé (R-RS14).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaisonCarte {
    DejaPasse,
    BadgeClos,
    EleveParti,
    NonRepas,
    HorsDroit,
}

impl RaisonCarte {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::DejaPasse => "Déjà passé à ce service aujourd'hui.",
            Self::BadgeClos => {
                "Ce badge est désactivé : le choisir par son nom après vérification."
            }
            Self::EleveParti => "Élève non inscrit dans l'établissement à cette date.",
            Self::NonRepas => "Repas retiré pour aujourd'hui (sortie, stage, absence annoncée…).",
            Self::HorsDroit => "Pas de repas prévu aujourd'hui (ni inscription, ni réservation).",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaitsCarte {
    pub deja_passe: bool,
    pub badge_clos: bool,
    pub parti: bool,
    /// `None` : le calcul du droit ne rend aucune ligne (ni inscription ni réservation).
    pub droit: Option<StatutDroit>,
    /// Réglage de l'établissement (S-4007, par défaut : servir).
    pub servir_hors_droit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carte {
    pub verte: bool,
    /// Le passage est à enregistrer.
    pub enregistrer: bool,
    pub raisons: Vec<RaisonCarte>,
}

/// Un re-passage n'est pas enregistré comme passage (R-RS10) ; un badge clos ou un élève parti non plus. Hors
/// droit : on sert (et le passage est « hors droit », déduit par la fonction de droit) sauf réglage contraire.
pub fn decider_carte(f: &FaitsCarte) -> Carte {
    let mut raisons = Vec::new();
    if f.badge_clos {
        raisons.push(RaisonCarte::BadgeClos);
    }
    if f.parti {
        raisons.push(RaisonCarte::EleveParti);
    }
    if f.deja_passe {
        raisons.push(RaisonCarte::DejaPasse);
    }
    let du = matches!(f.droit, Some(StatutDroit::Du));
    if !du && !f.deja_passe && !f.parti && !f.badge_clos {
        raisons.push(if matches!(f.droit, Some(StatutDroit::NonDu)) {
            RaisonCarte::NonRepas
        } else {
            RaisonCarte::HorsDroit
        });
    }
    let enregistrer = !f.badge_clos && !f.parti && !f.deja_passe && (du || f.servir_hors_droit);
    Carte {
        verte: raisons.is_empty(),
        enregistrer,
        raisons,
    }
}

// ── R3 : prévision (§13) ───────────────────────────────────────────────────────────────────────

/// Instantanés figés (S-4009).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstantPrevision {
    JMoins7,
    JMoins1,
    J0,
    Manuel,
}

impl InstantPrevision {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::JMoins7 => "j_moins_7",
            Self::JMoins1 => "j_moins_1",
            Self::J0 => "j0",
            Self::Manuel => "manuel",
        }
    }

    /// L'instantané que porte un gel demandé `aujourdhui` pour le repas du `jour`.
    pub fn pour(jour: NaiveDate, aujourdhui: NaiveDate) -> Self {
        match (jour - aujourdhui).num_days() {
            7 => Self::JMoins7,
            1 => Self::JMoins1,
            0 => Self::J0,
            _ => Self::Manuel,
        }
    }
}

/// Taux de présence observé en pour cent (passages des repas dus / repas dus). `None` sans repas dû.
pub fn taux_presence(passes: u32, dus: u32) -> Option<u32> {
    (dus > 0).then(|| (u64::from(passes.min(dus)) * 100 / u64::from(dus)) as u32)
}

/// Effectif corrigé par le coefficient, **affiché** seulement (R-RS22). Arrondi au supérieur : mieux vaut un repas
/// de trop qu'un élève sans repas.
pub fn effectif_corrige(prevus: u32, taux_pct: u32) -> u32 {
    (u64::from(prevus) * u64::from(taux_pct.min(100))).div_ceil(100) as u32
}

/// Répartit un effectif entre le plat principal et l'option (part de l'option en pour cent).
pub fn repartir_options(total: u32, part_alternative_pct: u32) -> (u32, u32) {
    let alternative =
        (u64::from(total) * u64::from(part_alternative_pct.min(100))).div_ceil(100) as u32;
    (total - alternative.min(total), alternative.min(total))
}

/// Codes de consigne qui demandent une assiette adaptée ou un panier (§12.1).
pub fn consigne_alimentaire(code: &str) -> bool {
    code.starts_with("repas_") || code == "pai_alimentaire"
}

// ── R9 : gaspillage (§17) ──────────────────────────────────────────────────────────────────────

pub const NATURES_PESEE: [&str; 4] = ["assiettes", "prepare_non_servi", "pain", "autre"];
pub const GRAMMES_MAX: i32 = 1_000_000;

pub fn pesee_valide(nature: &str, grammes: i32) -> bool {
    NATURES_PESEE.contains(&nature) && (1..=GRAMMES_MAX).contains(&grammes)
}

/// Grammes par repas servi. `None` sans repas servi : on n'invente pas de ratio.
pub fn grammes_par_convive(grammes: i64, servis: i64) -> Option<i64> {
    (servis > 0 && grammes >= 0).then(|| grammes / servis)
}

/// Parts EGalim en dixièmes de pour cent : la part bio est comprise dans la part durable et de qualité.
pub fn egalim_valide(durable_dixiemes: i32, bio_dixiemes: i32) -> bool {
    (0..=1000).contains(&durable_dixiemes) && (0..=durable_dixiemes).contains(&bio_dixiemes)
}

fn pct(dixiemes: i32) -> String {
    format!("{},{}", dixiemes / 10, dixiemes % 10)
}

/// Texte d'information annuelle des usagers (C. rural L. 230-5-3).
pub fn information_egalim(annee: i32, durable_dixiemes: i32, bio_dixiemes: i32) -> String {
    format!(
        "Information des convives, année {annee} : les produits durables et de qualité ont représenté {} % des achats de \
         la restauration, dont {} % de produits issus de l'agriculture biologique.",
        pct(durable_dixiemes),
        pct(bio_dixiemes)
    )
}

// ── R12 : hygiène (§5.7) ───────────────────────────────────────────────────────────────────────

pub const POINTS_TEMPERATURE: [&str; 4] = ["reception", "froid", "congelation", "chaud"];

/// Température de conservation d'un surgelé (dixièmes de degré).
pub const CONGELATION_MAX_DIXIEMES: i32 = -180;

/// Seuils réglables par établissement, en dixièmes de degré. À la réception, on contrôle le froid positif.
pub fn temperature_conforme(
    point: &str,
    dixiemes: i32,
    froid_max: i32,
    chaud_min: i32,
) -> Option<bool> {
    match point {
        "reception" | "froid" => Some(dixiemes <= froid_max),
        "congelation" => Some(dixiemes <= CONGELATION_MAX_DIXIEMES),
        "chaud" => Some(dixiemes >= chaud_min),
        _ => None,
    }
}

/// Date jusqu'à laquelle un plat témoin se conserve.
pub fn temoin_conserve_jusqu_au(jour: NaiveDate, jours: u32) -> NaiveDate {
    jour + Duration::days(i64::from(jours))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn faits() -> FaitsCarte {
        FaitsCarte {
            deja_passe: false,
            badge_clos: false,
            parti: false,
            droit: Some(StatutDroit::Du),
            servir_hors_droit: true,
        }
    }

    fn j(d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 3, d).unwrap()
    }

    #[test]
    fn carte_verte_quand_le_repas_est_du() {
        let c = decider_carte(&faits());
        assert!(c.verte && c.enregistrer && c.raisons.is_empty());
    }

    #[test]
    fn hors_droit_est_servi_sauf_reglage_contraire() {
        let c = decider_carte(&FaitsCarte {
            droit: None,
            ..faits()
        });
        assert!(!c.verte && c.enregistrer);
        assert_eq!(c.raisons, vec![RaisonCarte::HorsDroit]);
        let c = decider_carte(&FaitsCarte {
            droit: None,
            servir_hors_droit: false,
            ..faits()
        });
        assert!(!c.enregistrer);
        let c = decider_carte(&FaitsCarte {
            droit: Some(StatutDroit::NonDu),
            ..faits()
        });
        assert_eq!(c.raisons, vec![RaisonCarte::NonRepas]);
    }

    #[test]
    fn repassage_badge_clos_et_parti_ne_sont_pas_enregistres() {
        for f in [
            FaitsCarte {
                deja_passe: true,
                ..faits()
            },
            FaitsCarte {
                badge_clos: true,
                ..faits()
            },
            FaitsCarte {
                parti: true,
                ..faits()
            },
        ] {
            let c = decider_carte(&f);
            assert!(!c.verte && !c.enregistrer);
            assert_eq!(c.raisons.len(), 1);
        }
    }

    #[test]
    fn instantanes_selon_la_distance() {
        assert_eq!(
            InstantPrevision::pour(j(12), j(5)),
            InstantPrevision::JMoins7
        );
        assert_eq!(
            InstantPrevision::pour(j(12), j(11)),
            InstantPrevision::JMoins1
        );
        assert_eq!(InstantPrevision::pour(j(12), j(12)), InstantPrevision::J0);
        assert_eq!(
            InstantPrevision::pour(j(12), j(9)),
            InstantPrevision::Manuel
        );
    }

    #[test]
    fn coefficient_et_options() {
        assert_eq!(taux_presence(92, 100), Some(92));
        assert_eq!(taux_presence(0, 0), None);
        assert_eq!(effectif_corrige(101, 92), 93);
        assert_eq!(repartir_options(101, 20), (80, 21));
        assert_eq!(repartir_options(0, 20), (0, 0));
        assert!(
            consigne_alimentaire("repas_sans_arachide") && consigne_alimentaire("pai_alimentaire")
        );
        assert!(!consigne_alimentaire("trousse_urgence"));
    }

    #[test]
    fn gaspillage_et_egalim() {
        assert!(pesee_valide("pain", 250) && !pesee_valide("pain", 0) && !pesee_valide("os", 10));
        assert_eq!(grammes_par_convive(12_000, 100), Some(120));
        assert_eq!(grammes_par_convive(12_000, 0), None);
        assert!(egalim_valide(500, 200) && !egalim_valide(200, 300) && !egalim_valide(1001, 0));
        assert!(information_egalim(2026, 523, 201).contains("52,3 %"));
    }

    #[test]
    fn temperatures_et_temoin() {
        assert_eq!(temperature_conforme("froid", 30, 30, 630), Some(true));
        assert_eq!(temperature_conforme("froid", 31, 30, 630), Some(false));
        assert_eq!(
            temperature_conforme("congelation", -175, 30, 630),
            Some(false)
        );
        assert_eq!(temperature_conforme("chaud", 630, 30, 630), Some(true));
        assert_eq!(temperature_conforme("four", 0, 30, 630), None);
        assert_eq!(temoin_conserve_jusqu_au(j(1), 5), j(6));
    }
}
