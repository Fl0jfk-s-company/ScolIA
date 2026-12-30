//! Répartition par vœux des séances à places (socle 19, lot AG6). Logique pure.
//!
//! L'ordre de passage est un **tirage reproductible** (empreinte de la séance et de l'élève) : ni l'heure de
//! dépôt ni le nom ne donnent d'avantage, et l'aperçu donne le même résultat que la confirmation. On sert
//! d'abord tous les premiers choix, puis les deuxièmes choix des élèves restés sans place, et ainsi de suite.

use std::collections::{BTreeMap, BTreeSet};

use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Vœux classés d'un élève ; `places` = l'élève et ses accompagnants.
#[derive(Debug, Clone, PartialEq)]
pub struct Demande {
    pub eleve: Uuid,
    pub places: i64,
    pub choix: Vec<Uuid>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Affectation {
    pub eleve: Uuid,
    pub creneau: Uuid,
    /// 1 = premier choix.
    pub rang: usize,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Repartition {
    pub affectations: Vec<Affectation>,
    pub sans_place: Vec<Uuid>,
}

impl Repartition {
    /// Empreinte du résultat : la confirmation refuse un résultat différent de l'aperçu lu.
    pub fn empreinte(&self) -> String {
        let mut lignes: Vec<String> = self
            .affectations
            .iter()
            .map(|a| format!("{}:{}", a.eleve, a.creneau))
            .chain(self.sans_place.iter().map(|e| format!("{e}:-")))
            .collect();
        lignes.sort();
        let mut h = Sha256::new();
        for l in lignes {
            h.update(l.as_bytes());
            h.update(b"\n");
        }
        h.finalize().iter().map(|o| format!("{o:02x}")).collect()
    }
}

fn tirage(graine: Uuid, eleve: Uuid) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(graine.as_bytes());
    h.update(eleve.as_bytes());
    h.finalize().into()
}

/// `libres` : places encore disponibles par créneau ouvert au choix (un créneau absent est ignoré).
/// Un élève présent deux fois n'est servi qu'une fois (première demande).
pub fn repartir(graine: Uuid, libres: &BTreeMap<Uuid, i64>, demandes: &[Demande]) -> Repartition {
    let mut libres = libres.clone();
    let mut vus = BTreeSet::new();
    let mut ordre: Vec<&Demande> = demandes.iter().filter(|d| vus.insert(d.eleve)).collect();
    ordre.sort_by_key(|d| tirage(graine, d.eleve));
    let rangs = ordre.iter().map(|d| d.choix.len()).max().unwrap_or(0);
    let mut servis = BTreeSet::new();
    let mut r = Repartition::default();
    for i in 0..rangs {
        for d in &ordre {
            if servis.contains(&d.eleve) {
                continue;
            }
            let Some(c) = d.choix.get(i) else { continue };
            let Some(reste) = libres.get_mut(c) else {
                continue;
            };
            if d.places >= 1 && d.places <= *reste {
                *reste -= d.places;
                servis.insert(d.eleve);
                r.affectations.push(Affectation {
                    eleve: d.eleve,
                    creneau: *c,
                    rang: i + 1,
                });
            }
        }
    }
    r.sans_place = ordre
        .iter()
        .map(|d| d.eleve)
        .filter(|e| !servis.contains(e))
        .collect();
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn demande(e: u128, choix: &[u128]) -> Demande {
        Demande {
            eleve: u(e),
            places: 1,
            choix: choix.iter().map(|c| u(*c)).collect(),
        }
    }

    #[test]
    fn capacite_tenue_et_second_choix() {
        let libres = BTreeMap::from([(u(100), 1), (u(200), 1)]);
        let d = [
            demande(1, &[100, 200]),
            demande(2, &[100, 200]),
            demande(3, &[100]),
        ];
        let r = repartir(u(9), &libres, &d);
        assert_eq!(r.affectations.len(), 2);
        assert_eq!(r.sans_place.len(), 1);
        assert_eq!(
            r.affectations
                .iter()
                .filter(|a| a.creneau == u(100))
                .count(),
            1
        );
    }

    #[test]
    fn les_premiers_choix_passent_avant_les_seconds() {
        // Le seul premier choix sur 200 n'est jamais pris par le second choix d'un autre.
        let libres = BTreeMap::from([(u(100), 1), (u(200), 1)]);
        for graine in 0..20 {
            let d = [
                demande(1, &[100, 200]),
                demande(2, &[100, 200]),
                demande(3, &[200]),
            ];
            let r = repartir(u(graine), &libres, &d);
            assert!(r
                .affectations
                .iter()
                .any(|a| a.eleve == u(3) && a.rang == 1));
        }
    }

    #[test]
    fn reproductible_sans_double_service_ni_accompagnants_en_trop() {
        let libres = BTreeMap::from([(u(100), 2)]);
        let mut famille = demande(1, &[100, 300]);
        famille.places = 3;
        let d = [
            famille,
            demande(2, &[100]),
            demande(2, &[100]),
            demande(3, &[]),
        ];
        let a = repartir(u(5), &libres, &d);
        let mut inverse = d.to_vec();
        inverse.reverse();
        assert_eq!(a.empreinte(), repartir(u(5), &libres, &inverse).empreinte());
        assert_eq!(a.affectations.len(), 1);
        assert_eq!(a.affectations[0].eleve, u(2));
        assert_eq!(a.sans_place.len(), 2);
    }
}
