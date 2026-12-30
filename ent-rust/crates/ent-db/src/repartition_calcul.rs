//! Calcul d'une répartition : classes équilibrées (effectif, filles et garçons, niveau, classes d'origine), élèves à
//! séparer séparés, souhaits des familles suivis autant que possible. Fonction pure et reproductible.

use std::collections::HashMap;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub(crate) struct AElever {
    pub id: Uuid,
    pub fille: Option<bool>,
    pub niveau: Option<i16>,
    pub origine: Uuid,
    /// Classe imposée à la main.
    pub impose: Option<usize>,
}

/// Poids d'une paire : (élève, autre, coût si ensemble). Négatif : on veut les réunir.
pub(crate) type Paire = (usize, usize, f64);

pub(crate) const COUT_SEPARER: f64 = 1000.0;
pub(crate) const COUT_EVITER: f64 = 12.0;
pub(crate) const COUT_AVEC: f64 = -6.0;
const COUT_PLACE: f64 = 5000.0;

struct Etat<'a> {
    eleves: &'a [AElever],
    capacites: &'a [i16],
    liens: Vec<Vec<(usize, f64)>>,
    classe: Vec<usize>,
}

impl Etat<'_> {
    /// Coût total : écarts à la part idéale de chaque classe, plus les paires et les places manquantes.
    fn cout(&self) -> f64 {
        let k = self.capacites.len();
        let n = self.eleves.len() as f64;
        let mut effectif = vec![0f64; k];
        let mut filles = vec![0f64; k];
        let mut niveaux = vec![0f64; k];
        let mut origines: HashMap<(Uuid, usize), f64> = HashMap::new();
        for (i, e) in self.eleves.iter().enumerate() {
            let c = self.classe[i];
            effectif[c] += 1.0;
            if e.fille == Some(true) {
                filles[c] += 1.0;
            }
            // Sans avis : niveau moyen.
            niveaux[c] += f64::from(e.niveau.unwrap_or(3));
            *origines.entry((e.origine, c)).or_default() += 1.0;
        }
        let part_filles =
            self.eleves.iter().filter(|e| e.fille == Some(true)).count() as f64 / n.max(1.0);
        let moyen = self
            .eleves
            .iter()
            .map(|e| f64::from(e.niveau.unwrap_or(3)))
            .sum::<f64>()
            / n.max(1.0);
        let mut cout = 0.0;
        for c in 0..k {
            cout += 4.0 * (effectif[c] - n / k as f64).powi(2);
            cout += 2.0 * (filles[c] - part_filles * effectif[c]).powi(2);
            cout += (niveaux[c] - moyen * effectif[c]).powi(2);
            cout += COUT_PLACE * (effectif[c] - f64::from(self.capacites[c])).max(0.0);
        }
        cout += origines.values().map(|v| 0.2 * v * v).sum::<f64>();
        for (i, l) in self.liens.iter().enumerate() {
            cout += l
                .iter()
                .filter(|(j, _)| *j > i && self.classe[*j] == self.classe[i])
                .map(|x| x.1)
                .sum::<f64>();
        }
        cout
    }
}

/// Rend l'indice de la classe d'arrivée de chaque élève. `capacites` ne doit pas être vide.
pub(crate) fn repartir(eleves: &[AElever], capacites: &[i16], paires: &[Paire]) -> Vec<usize> {
    let k = capacites.len();
    let mut liens = vec![Vec::new(); eleves.len()];
    for (a, b, p) in paires {
        liens[*a].push((*b, *p));
        liens[*b].push((*a, *p));
    }
    // Départ : élèves triés par sexe et niveau, distribués à tour de rôle.
    let mut ordre: Vec<usize> = (0..eleves.len()).collect();
    ordre.sort_by_key(|i| {
        (
            eleves[*i].fille,
            eleves[*i].niveau.unwrap_or(3),
            eleves[*i].origine,
            eleves[*i].id,
        )
    });
    let mut classe = vec![0; eleves.len()];
    for (rang, i) in ordre.iter().enumerate() {
        classe[*i] = eleves[*i].impose.unwrap_or(rang % k);
    }
    let mut etat = Etat {
        eleves,
        capacites,
        liens,
        classe,
    };
    let mut actuel = etat.cout();
    // Descente : déplacements puis échanges, tant que ça s'améliore (nombre de passes borné).
    for _ in 0..30 {
        let avant = actuel;
        for (i, e) in eleves.iter().enumerate() {
            if e.impose.is_some() {
                continue;
            }
            for c in 0..k {
                let ancienne = etat.classe[i];
                if c == ancienne {
                    continue;
                }
                etat.classe[i] = c;
                let essai = etat.cout();
                if essai + 1e-9 < actuel {
                    actuel = essai;
                } else {
                    etat.classe[i] = ancienne;
                }
            }
        }
        for (i, e) in eleves.iter().enumerate() {
            for (j, autre) in eleves.iter().enumerate().skip(i + 1) {
                if e.impose.is_some() || autre.impose.is_some() || etat.classe[i] == etat.classe[j]
                {
                    continue;
                }
                etat.classe.swap(i, j);
                let essai = etat.cout();
                if essai + 1e-9 < actuel {
                    actuel = essai;
                } else {
                    etat.classe.swap(i, j);
                }
            }
        }
        if avant - actuel < 1e-9 {
            break;
        }
    }
    etat.classe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classes_equilibrees_separations_et_souhaits_suivis() {
        let origine = Uuid::from_u128(1);
        let eleves: Vec<AElever> = (0..24u128)
            .map(|i| AElever {
                id: Uuid::from_u128(100 + i),
                fille: Some(i % 2 == 0),
                niveau: Some((i % 5) as i16 + 1),
                origine,
                impose: (i == 23).then_some(2),
            })
            .collect();
        let paires = [(0, 1, COUT_SEPARER), (2, 3, COUT_EVITER), (4, 5, COUT_AVEC)];
        let r = repartir(&eleves, &[10, 10, 10], &paires);
        assert_ne!(r[0], r[1]);
        assert_ne!(r[2], r[3]);
        assert_eq!(r[4], r[5]);
        assert_eq!(r[23], 2);
        for c in 0..3 {
            let n = r.iter().filter(|x| **x == c).count();
            assert_eq!(n, 8, "effectifs égaux");
            let f = (0..24).filter(|i| r[*i] == c && i % 2 == 0).count();
            assert!((3..=5).contains(&f), "filles et garçons mêlés : {f}");
        }
        assert_eq!(
            r,
            repartir(&eleves, &[10, 10, 10], &paires),
            "reproductible"
        );
    }
}
