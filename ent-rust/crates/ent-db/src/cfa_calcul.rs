//! Socle 51, lot PBA11 : calculs purs du financement d'un contrat d'apprentissage (modèle M2), sans base ni flottant.
//!
//! Le montant annuel vient du barème saisi (R-PBA30 : aucun montant codé). Chaque **année d'exécution** du contrat est financée au
//! prorata des jours (R-PBA31), puis découpée en quatre échéances (pourcentages et mois réglables, 40/30/20/10 par défaut). Après
//! une rupture, « tout mois entamé est dû » et la différence avec le déjà facturé devient un solde ou un avoir.

use chrono::{Days, Months, NaiveDate};

/// Rang d'un avoir (montant négatif).
pub const RANG_AVOIR: i16 = 0;
/// Rang du solde (dernière échéance d'une année d'exécution).
pub const RANG_SOLDE: i16 = 4;
/// Rang de la participation de l'employeur (montant saisi, jamais recalculé).
pub const RANG_PARTICIPATION: i16 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reglage {
    pub minutes_par_jour: i32,
    pub pct: [i16; 4],
    /// Mois (depuis le début de l'année d'exécution) des 2e et 3e échéances.
    pub mois: [i16; 2],
    /// Délai pendant lequel l'apprenti voit le récapitulatif avant qu'il puisse être validé.
    pub delai_recap_heures: i32,
}

impl Default for Reglage {
    fn default() -> Self {
        Reglage {
            minutes_par_jour: 420,
            pct: [40, 30, 20, 10],
            mois: [4, 8],
            delai_recap_heures: 24,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ligne {
    pub annee: i16,
    pub rang: i16,
    pub montant: i64,
    pub exigible_le: NaiveDate,
}

fn plus_mois(d: NaiveDate, m: u32) -> NaiveDate {
    d.checked_add_months(Months::new(m))
        .unwrap_or(NaiveDate::MAX)
}

/// Années d'exécution : (rang à partir de 1, début, fin incluse, montant au prorata des jours).
pub fn tranches(
    annuel: i64,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Vec<(i16, NaiveDate, NaiveDate, i64)> {
    let mut v = Vec::new();
    for i in 0..6u32 {
        let du = plus_mois(debut, 12 * i);
        if du > fin {
            break;
        }
        let suivant = plus_mois(debut, 12 * (i + 1));
        let au = suivant
            .checked_sub_days(Days::new(1))
            .unwrap_or(suivant)
            .min(fin);
        let jours = i128::from((au - du).num_days() + 1);
        let annee = i128::from((suivant - du).num_days()).max(1);
        let montant = ((i128::from(annuel) * jours * 2 + annee) / (annee * 2)) as i64;
        v.push((i as i16 + 1, du, au, montant));
    }
    v
}

pub fn montant_du(annuel: i64, debut: NaiveDate, fin: NaiveDate) -> i64 {
    tranches(annuel, debut, fin).iter().map(|t| t.3).sum()
}

/// Échéancier théorique d'un contrat ; les lignes nulles sont omises et le reste d'arrondi va au solde.
pub fn echeancier(annuel: i64, debut: NaiveDate, fin: NaiveDate, r: &Reglage) -> Vec<Ligne> {
    let mut v = Vec::new();
    for (annee, du, au, montant) in tranches(annuel, debut, fin) {
        let parts: Vec<i64> = r.pct[..3]
            .iter()
            .map(|p| (montant * i64::from(*p) + 50) / 100)
            .collect();
        let solde = montant - parts.iter().sum::<i64>();
        let dates = [
            du,
            plus_mois(du, r.mois[0] as u32).min(au),
            plus_mois(du, r.mois[1] as u32).min(au),
            au,
        ];
        for (i, m) in parts.into_iter().chain([solde]).enumerate() {
            if m > 0 {
                v.push(Ligne {
                    annee,
                    rang: i as i16 + 1,
                    montant: m,
                    exigible_le: dates[i],
                });
            }
        }
    }
    v
}

/// Dernier jour financé après une rupture : la fin du mois de contrat entamé (R6332-25), sans dépasser la fin prévue.
pub fn fin_due_apres_rupture(
    debut: NaiveDate,
    fin_prevue: NaiveDate,
    rupture: NaiveDate,
) -> NaiveDate {
    let mut k = 1u32;
    while plus_mois(debut, k) <= rupture && k < 72 {
        k += 1;
    }
    let fin_mois = plus_mois(debut, k)
        .checked_sub_days(Days::new(1))
        .unwrap_or(fin_prevue);
    fin_mois.min(fin_prevue)
}

/// Lignes à créer après (re)calcul, compte tenu des échéances déjà facturées (`factures` : année, rang, montant ; hors participation).
pub fn lignes_restantes(
    annuel: i64,
    debut: NaiveDate,
    fin: NaiveDate,
    rompu: bool,
    factures: &[(i16, i16, i64)],
    r: &Reglage,
) -> Vec<Ligne> {
    let total = montant_du(annuel, debut, fin);
    let deja: i64 = factures.iter().map(|f| f.2).sum();
    let derniere_annee = tranches(annuel, debut, fin).last().map_or(1, |t| t.0);
    let mut v: Vec<Ligne> = if rompu {
        Vec::new()
    } else {
        echeancier(annuel, debut, fin, r)
            .into_iter()
            .filter(|l| !factures.iter().any(|f| f.0 == l.annee && f.1 == l.rang))
            .collect()
    };
    let ecart = total - deja - v.iter().map(|l| l.montant).sum::<i64>();
    if ecart != 0 {
        match v.last_mut() {
            Some(l) if l.montant + ecart > 0 => l.montant += ecart,
            _ => {
                // Un avoir ne s'ajoute pas à des échéances : elles sont abandonnées et l'avoir porte toute la différence.
                let reste = total - deja;
                v.clear();
                if reste != 0 {
                    let rang = if reste > 0 { RANG_SOLDE } else { RANG_AVOIR };
                    v.push(Ligne {
                        annee: derniere_annee,
                        rang,
                        montant: reste,
                        exigible_le: fin,
                    });
                }
            }
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn annee_pleine_puis_prorata() {
        // Une année pleine vaut exactement le montant annuel, même bissextile.
        assert_eq!(montant_du(800_000, d(2027, 9, 1), d(2028, 8, 31)), 800_000);
        let deux = montant_du(800_000, d(2026, 9, 1), d(2028, 8, 31));
        assert_eq!(deux, 1_600_000);
        // Six mois : 181 jours sur 365.
        assert_eq!(montant_du(365_000, d(2026, 9, 1), d(2027, 2, 28)), 181_000);
    }

    #[test]
    fn echeancier_somme_exacte_et_dates() {
        let v = echeancier(
            1_000_001,
            d(2026, 9, 1),
            d(2027, 8, 31),
            &Reglage::default(),
        );
        assert_eq!(v.iter().map(|l| l.montant).sum::<i64>(), 1_000_001);
        assert_eq!(
            v.iter().map(|l| l.exigible_le).collect::<Vec<_>>(),
            vec![d(2026, 9, 1), d(2027, 1, 1), d(2027, 5, 1), d(2027, 8, 31)]
        );
        assert_eq!(v[0].montant, 400_000);
    }

    #[test]
    fn mois_entame_du() {
        assert_eq!(
            fin_due_apres_rupture(d(2026, 9, 1), d(2027, 8, 31), d(2026, 11, 3)),
            d(2026, 11, 30)
        );
        assert_eq!(
            fin_due_apres_rupture(d(2026, 9, 1), d(2027, 8, 31), d(2026, 12, 1)),
            d(2026, 12, 31)
        );
        assert_eq!(
            fin_due_apres_rupture(d(2026, 9, 15), d(2027, 9, 14), d(2027, 9, 1)),
            d(2027, 9, 14)
        );
    }

    #[test]
    fn rupture_solde_ou_avoir() {
        let r = Reglage::default();
        let debut = d(2026, 9, 1);
        let fin = fin_due_apres_rupture(debut, d(2027, 8, 31), d(2026, 9, 10));
        // 40 % déjà facturés, un mois dû : avoir de la différence.
        let v = lignes_restantes(365_000, debut, fin, true, &[(1, 1, 146_000)], &r);
        assert_eq!(
            v,
            vec![Ligne {
                annee: 1,
                rang: RANG_AVOIR,
                montant: 30_000 - 146_000,
                exigible_le: fin
            }]
        );
        // Rien de facturé : un solde du dû.
        let v = lignes_restantes(365_000, debut, fin, true, &[], &r);
        assert_eq!((v.len(), v[0].rang, v[0].montant), (1, RANG_SOLDE, 30_000));
        // Sans rupture, les rangs facturés ne reviennent pas et le total reste exact.
        let v = lignes_restantes(
            365_000,
            debut,
            d(2027, 8, 31),
            false,
            &[(1, 1, 100_000)],
            &r,
        );
        assert_eq!(v.iter().map(|l| l.montant).sum::<i64>(), 265_000);
        assert!(v.iter().all(|l| l.rang > 1));
    }
}
