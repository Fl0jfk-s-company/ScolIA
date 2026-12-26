//! Simulateur d'effectifs et de moyens (I-024) : calcul pur, sans base ni horloge. Les effectifs sont tenus en
//! millièmes d'élève (on n'arrondit qu'à l'affichage), les heures en centièmes, les taux en points de base.
//! Aucune notion d'élève ni de professeur ici : des comptes par niveau.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

pub const MILLE: i64 = 1000;
pub const POINTS_DE_BASE: i64 = 10_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Niveau {
    pub id: Uuid,
    pub suivant: Option<Uuid>,
    pub effectif_base: i64,
    pub divisions_base: i64,
    /// Centièmes d'heure hebdomadaire.
    pub heures_base: i64,
    pub montee_bp: i64,
    pub redoublement_bp: i64,
    pub entrants: i64,
    pub eleves_par_division: i64,
    /// Centièmes d'heure hebdomadaire par division.
    pub heures_par_division: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    Eleves,
    Divisions,
    Heures,
}

/// « Et si » : `eleves` agit l'année dite puis par la montée ; `divisions` et `heures` (heures entières) à partir d'elle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ajustement {
    pub rang: u32,
    pub niveau: Uuid,
    pub genre: Genre,
    pub valeur: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub recette_par_eleve: i64,
    pub cout_par_division: i64,
    /// Coût annuel d'une heure hebdomadaire.
    pub cout_heure_annuelle: i64,
    pub evolution_pct: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cellule {
    pub effectif_milli: i64,
    pub divisions: i64,
    /// Centièmes d'heure.
    pub heures: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resultat {
    /// Indice 0 = année de base, puis 1 à `horizon` ; chaque entrée suit l'ordre des niveaux donnés.
    pub annees: Vec<Vec<Cellule>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Erreur {
    CycleDansLesFlux,
    NiveauInconnu,
}

/// Refuse une boucle dans les flux ou un niveau suivant absent de la liste.
pub fn verifier_flux(niveaux: &[Niveau]) -> Result<(), Erreur> {
    let suivants: HashMap<Uuid, Option<Uuid>> = niveaux.iter().map(|n| (n.id, n.suivant)).collect();
    for n in niveaux {
        let mut vus = HashSet::from([n.id]);
        let mut s = n.suivant;
        while let Some(id) = s {
            if !vus.insert(id) {
                return Err(Erreur::CycleDansLesFlux);
            }
            s = *suivants.get(&id).ok_or(Erreur::NiveauInconnu)?;
        }
    }
    Ok(())
}

fn plafond(a: i64, b: i64) -> i64 {
    (a + b - 1) / b
}

fn ajuste(a: &[Ajustement], niveau: Uuid, genre: Genre, garde: impl Fn(u32) -> bool) -> i64 {
    a.iter()
        .filter(|x| x.niveau == niveau && x.genre == genre && garde(x.rang))
        .map(|x| x.valeur)
        .sum()
}

pub fn simuler(
    niveaux: &[Niveau],
    ajustements: &[Ajustement],
    horizon: u32,
    marge_heures_pct: i64,
) -> Result<Resultat, Erreur> {
    verifier_flux(niveaux)?;
    let mut annees = vec![niveaux
        .iter()
        .map(|n| Cellule {
            effectif_milli: n.effectif_base * MILLE,
            divisions: n.divisions_base,
            heures: n.heures_base,
        })
        .collect::<Vec<_>>()];
    for a in 1..=horizon {
        let avant = &annees[a as usize - 1];
        let ligne = niveaux
            .iter()
            .enumerate()
            .map(|(i, n)| {
                let montes: i64 = niveaux
                    .iter()
                    .zip(avant)
                    .filter(|(p, _)| p.suivant == Some(n.id))
                    .map(|(p, c)| c.effectif_milli * p.montee_bp / POINTS_DE_BASE)
                    .sum();
                let effectif = (montes
                    + avant[i].effectif_milli * n.redoublement_bp / POINTS_DE_BASE
                    + (n.entrants + ajuste(ajustements, n.id, Genre::Eleves, |r| r == a)) * MILLE)
                    .max(0);
                let calculees = if effectif == 0 {
                    0
                } else {
                    plafond(effectif, n.eleves_par_division.max(1) * MILLE)
                };
                let divisions =
                    (calculees + ajuste(ajustements, n.id, Genre::Divisions, |r| r <= a)).max(0);
                let heures = (divisions * n.heures_par_division * (100 + marge_heures_pct) / 100
                    + ajuste(ajustements, n.id, Genre::Heures, |r| r <= a) * 100)
                    .max(0);
                Cellule {
                    effectif_milli: effectif,
                    divisions,
                    heures,
                }
            })
            .collect();
        annees.push(ligne);
    }
    Ok(Resultat { annees })
}

impl Resultat {
    pub fn total(&self, annee: usize) -> Cellule {
        self.annees[annee].iter().fold(
            Cellule {
                effectif_milli: 0,
                divisions: 0,
                heures: 0,
            },
            |t, c| Cellule {
                effectif_milli: t.effectif_milli + c.effectif_milli,
                divisions: t.divisions + c.divisions,
                heures: t.heures + c.heures,
            },
        )
    }
}

/// Élèves arrondis à l'unité la plus proche.
pub fn arrondi(milli: i64) -> i64 {
    (milli + MILLE / 2) / MILLE
}

/// Estimation de l'année de rang `rang` en centimes : recettes moins coûts, avec l'évolution composée.
pub fn estimation(total: Cellule, b: Budget, rang: u32) -> i64 {
    let brut = arrondi(total.effectif_milli) as f64 * b.recette_par_eleve as f64
        - total.divisions as f64 * b.cout_par_division as f64
        - total.heures as f64 / 100.0 * b.cout_heure_annuelle as f64;
    (brut * (1.0 + b.evolution_pct as f64 / 100.0).powi(rang as i32)).round() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn niveau(i: u128, suivant: Option<u128>, effectif: i64, entrants: i64) -> Niveau {
        Niveau {
            id: u(i),
            suivant: suivant.map(u),
            effectif_base: effectif,
            divisions_base: plafond(effectif, 30),
            heures_base: plafond(effectif, 30) * 2600,
            montee_bp: 10_000,
            redoublement_bp: 0,
            entrants,
            eleves_par_division: 30,
            heures_par_division: 2600,
        }
    }

    fn college() -> Vec<Niveau> {
        vec![
            niveau(6, Some(5), 120, 110),
            niveau(5, Some(4), 100, 0),
            niveau(4, Some(3), 90, 0),
            niveau(3, None, 80, 0),
        ]
    }

    #[test]
    fn quatre_niveaux_sur_cinq_ans_comme_a_la_main() {
        let r = simuler(&college(), &[], 5, 0).unwrap();
        let effectifs: Vec<Vec<i64>> = r
            .annees
            .iter()
            .map(|a| a.iter().map(|c| arrondi(c.effectif_milli)).collect())
            .collect();
        assert_eq!(
            effectifs,
            [
                [120, 100, 90, 80],
                [110, 120, 100, 90],
                [110, 110, 120, 100],
                [110, 110, 110, 120],
                [110, 110, 110, 110],
                [110, 110, 110, 110],
            ]
        );
        // Année 1 : 4 + 4 + 4 + 3 divisions, 26 h chacune.
        assert_eq!((r.total(1).divisions, r.total(1).heures), (15, 15 * 2600));
    }

    #[test]
    fn les_taux_gardent_les_millièmes_et_conservent_les_effectifs() {
        let mut n = vec![niveau(6, Some(5), 100, 0), niveau(5, None, 0, 0)];
        n[0].montee_bp = 9000;
        n[0].redoublement_bp = 333;
        let r = simuler(&n, &[], 1, 0).unwrap();
        let (six, cinq) = (r.annees[1][0].effectif_milli, r.annees[1][1].effectif_milli);
        assert_eq!((six, cinq), (3330, 90_000));
        // Montés + redoublants + partis = effectif.
        assert_eq!(cinq + six + (100_000 - 90_000 - 3330), 100_000);
        assert_eq!(r.annees[1][0].divisions, 1);
    }

    #[test]
    fn un_ajustement_se_propage_par_la_montee() {
        let aj = [
            Ajustement {
                rang: 1,
                niveau: u(6),
                genre: Genre::Eleves,
                valeur: -30,
            },
            Ajustement {
                rang: 2,
                niveau: u(6),
                genre: Genre::Divisions,
                valeur: -1,
            },
            Ajustement {
                rang: 2,
                niveau: u(3),
                genre: Genre::Heures,
                valeur: 3,
            },
        ];
        let base = simuler(&college(), &[], 4, 0).unwrap();
        let r = simuler(&college(), &aj, 4, 0).unwrap();
        assert_eq!(arrondi(r.annees[1][0].effectif_milli), 80);
        assert_eq!(arrondi(r.annees[2][1].effectif_milli), 80);
        assert_eq!(arrondi(r.annees[3][2].effectif_milli), 80);
        assert_eq!(
            arrondi(r.annees[2][0].effectif_milli),
            110,
            "l'ajustement d'élèves ne vaut que son année"
        );
        assert_eq!(r.annees[3][0].divisions, base.annees[3][0].divisions - 1);
        // Les 30 élèves en moins arrivent aussi en 3e l'année 4.
        assert_eq!(r.annees[4][3].heures, r.annees[4][3].divisions * 2600 + 300);
    }

    #[test]
    fn marge_effectif_nul_et_jamais_negatif() {
        let mut n = vec![niveau(1, None, 0, 0)];
        assert_eq!(
            simuler(&n, &[], 3, 10).unwrap().total(3),
            Cellule {
                effectif_milli: 0,
                divisions: 0,
                heures: 0
            }
        );
        n[0].entrants = 10;
        assert_eq!(simuler(&n, &[], 1, 10).unwrap().annees[1][0].heures, 2860);
        let aj = [Ajustement {
            rang: 1,
            niveau: u(1),
            genre: Genre::Eleves,
            valeur: -500,
        }];
        assert_eq!(
            simuler(&n, &aj, 1, 0).unwrap().annees[1][0].effectif_milli,
            0
        );
    }

    #[test]
    fn un_cycle_ou_un_niveau_inconnu_est_refuse() {
        let boucle = vec![niveau(1, Some(2), 1, 0), niveau(2, Some(1), 1, 0)];
        assert_eq!(simuler(&boucle, &[], 3, 0), Err(Erreur::CycleDansLesFlux));
        assert_eq!(
            simuler(&[niveau(1, Some(9), 1, 0)], &[], 3, 0),
            Err(Erreur::NiveauInconnu)
        );
    }

    #[test]
    fn estimation_avec_evolution() {
        let c = Cellule {
            effectif_milli: 100_000,
            divisions: 4,
            heures: 10_400,
        };
        let b = Budget {
            recette_par_eleve: 100_000,
            cout_par_division: 50_000,
            cout_heure_annuelle: 40_000,
            evolution_pct: 10,
        };
        assert_eq!(estimation(c, b, 0), 10_000_000 - 200_000 - 4_160_000);
        assert_eq!(estimation(c, b, 1), (5_640_000_f64 * 1.1).round() as i64);
    }
}
