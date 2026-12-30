//! Socle 38 examens, lot EX3 : moteur de placement **déterministe** (`38_EXAMENS.md` §8.2 ; Q-EX5, R-EX8).
//!
//! Entrées : les candidats à placer (classe, nom, prénom), les salles utilisables (capacité utile), les paires de voisins
//! à séparer et les places verrouillées. Sortie : un plan (candidat → salle, table), les candidats sans place faute de
//! capacité, et les paires de voisins qu'on n'a pas pu séparer. Aucune donnée aléatoire : mêmes entrées, même plan.
//!
//! Règles : **mélange des classes** (tour de rôle entre les classes), **ordre alphabétique dans la salle**, tables numérotées
//! de 1 à n en sautant les tables verrouillées, salles remplies dans l'ordre donné, une table de distance au moins deux
//! entre voisins séparés (réparation par échange à l'intérieur d'une salle).

use std::collections::{BTreeMap, HashSet};

use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct CandidatPlacement {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    /// Classe du candidat à la date de l'épreuve ; `None` : regroupés ensemble.
    pub classe: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
    /// Le candidat a une mesure « salle à part » : il n'est placé que dans une salle à part.
    pub besoin_salle_a_part: bool,
}

#[derive(Debug, Clone)]
pub struct SallePlacement {
    pub salle_epreuve_id: Uuid,
    pub capacite_utile: usize,
    /// Salle à part : réservée aux candidats qui en ont besoin, jamais remplie par les autres.
    pub a_part: bool,
    /// Tables déjà occupées par des places verrouillées.
    pub tables_prises: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceCalculee {
    pub candidat_id: Uuid,
    pub salle_epreuve_id: Uuid,
    pub numero_table: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub places: Vec<PlaceCalculee>,
    pub sans_place: Vec<Uuid>,
    /// Paires de candidats voisins qu'aucun échange n'a séparées.
    pub voisins_restants: Vec<(Uuid, Uuid)>,
}

fn cle_nom(c: &CandidatPlacement) -> (String, String, Uuid) {
    (c.nom.to_lowercase(), c.prenom.to_lowercase(), c.candidat_id)
}

/// Tour de rôle entre les classes : une personne de chaque classe à chaque passage, classes triées par identifiant.
fn melanger(candidats: &[CandidatPlacement]) -> Vec<&CandidatPlacement> {
    let mut par_classe: BTreeMap<Option<Uuid>, Vec<&CandidatPlacement>> = BTreeMap::new();
    for c in candidats {
        par_classe.entry(c.classe).or_default().push(c);
    }
    for v in par_classe.values_mut() {
        v.sort_by_key(|c| cle_nom(c));
    }
    let mut files: Vec<std::vec::IntoIter<&CandidatPlacement>> =
        par_classe.into_values().map(Vec::into_iter).collect();
    let mut sortie = Vec::with_capacity(candidats.len());
    loop {
        let mut avance = false;
        for f in files.iter_mut() {
            if let Some(c) = f.next() {
                sortie.push(c);
                avance = true;
            }
        }
        if !avance {
            break;
        }
    }
    sortie
}

/// Calcule un plan. `voisins` : paires d'**élèves** à ne pas placer côte à côte. Les candidats qui ont besoin d'une salle à
/// part n'entrent que dans les salles à part ; les autres n'y entrent jamais.
pub fn proposer(
    candidats: &[CandidatPlacement],
    salles: &[SallePlacement],
    voisins: &[(Uuid, Uuid)],
) -> Plan {
    let (besoin, autres): (Vec<_>, Vec<_>) = candidats
        .iter()
        .cloned()
        .partition(|c| c.besoin_salle_a_part);
    let (a_part, normales): (Vec<_>, Vec<_>) = salles.iter().cloned().partition(|s| s.a_part);
    let mut plan = placer(&autres, &normales, voisins);
    let p2 = placer(&besoin, &a_part, voisins);
    plan.places.extend(p2.places);
    plan.sans_place.extend(p2.sans_place);
    plan.voisins_restants.extend(p2.voisins_restants);
    plan
}

fn placer(
    candidats: &[CandidatPlacement],
    salles: &[SallePlacement],
    voisins: &[(Uuid, Uuid)],
) -> Plan {
    let sequence = melanger(candidats);
    let mut restants = sequence.into_iter();
    let mut plan = Plan::default();
    let mut par_salle: Vec<(Uuid, Vec<&CandidatPlacement>, Vec<u16>)> = Vec::new();
    for s in salles {
        let libres = s.capacite_utile.saturating_sub(s.tables_prises.len());
        let mut dans: Vec<&CandidatPlacement> = restants.by_ref().take(libres).collect();
        dans.sort_by_key(|c| cle_nom(c));
        // Tables libres, dans l'ordre : 1, 2, 3… sauf les tables verrouillées.
        let prises: HashSet<u16> = s.tables_prises.iter().copied().collect();
        let tables: Vec<u16> = (1u16..)
            .filter(|t| !prises.contains(t))
            .take(dans.len())
            .collect();
        par_salle.push((s.salle_epreuve_id, dans, tables));
    }
    plan.sans_place = restants.map(|c| c.candidat_id).collect();
    // Réparation des voisins : à l'intérieur d'une salle, on échange le second de la paire avec une table éloignée.
    let paires: HashSet<(Uuid, Uuid)> = voisins
        .iter()
        .flat_map(|(a, b)| [(*a, *b), (*b, *a)])
        .collect();
    for (_, dans, tables) in par_salle.iter_mut() {
        for _ in 0..dans.len().saturating_mul(2) {
            let Some((i, j)) = trouver_voisins(dans, tables, &paires) else {
                break;
            };
            // Échange de j avec la table k la plus éloignée de i qui ne crée pas de nouveau voisinage interdit.
            let mut meilleur: Option<usize> = None;
            for k in 0..dans.len() {
                if k == i || k == j || tables[k].abs_diff(tables[i]) < 2 {
                    continue;
                }
                let mut essai = dans.clone();
                essai.swap(j, k);
                if trouver_voisins(&essai, tables, &paires).is_none()
                    || voisinages(&essai, tables, &paires) < voisinages(dans, tables, &paires)
                {
                    meilleur = Some(k);
                    break;
                }
            }
            match meilleur {
                Some(k) => dans.swap(j, k),
                None => break,
            }
        }
    }
    for (salle, dans, tables) in &par_salle {
        for (c, t) in dans.iter().zip(tables) {
            plan.places.push(PlaceCalculee {
                candidat_id: c.candidat_id,
                salle_epreuve_id: *salle,
                numero_table: *t,
            });
        }
        for (i, j) in voisins_adjacents(dans, tables, &paires) {
            plan.voisins_restants
                .push((dans[i].candidat_id, dans[j].candidat_id));
        }
    }
    plan
}

fn voisins_adjacents(
    dans: &[&CandidatPlacement],
    tables: &[u16],
    paires: &HashSet<(Uuid, Uuid)>,
) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    for i in 0..dans.len() {
        for j in (i + 1)..dans.len() {
            if tables[i].abs_diff(tables[j]) <= 1
                && paires.contains(&(dans[i].eleve_id, dans[j].eleve_id))
            {
                v.push((i, j));
            }
        }
    }
    v
}

fn voisinages(
    dans: &[&CandidatPlacement],
    tables: &[u16],
    paires: &HashSet<(Uuid, Uuid)>,
) -> usize {
    voisins_adjacents(dans, tables, paires).len()
}

fn trouver_voisins(
    dans: &[&CandidatPlacement],
    tables: &[u16],
    paires: &HashSet<(Uuid, Uuid)>,
) -> Option<(usize, usize)> {
    voisins_adjacents(dans, tables, paires).into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn cand(i: u128, classe: u128, nom: &str) -> CandidatPlacement {
        CandidatPlacement {
            candidat_id: u(i),
            eleve_id: u(1000 + i),
            classe: Some(u(classe)),
            nom: nom.into(),
            prenom: "X".into(),
            besoin_salle_a_part: false,
        }
    }

    fn salle(i: u128, cap: usize) -> SallePlacement {
        SallePlacement {
            salle_epreuve_id: u(500 + i),
            capacite_utile: cap,
            a_part: false,
            tables_prises: vec![],
        }
    }

    #[test]
    fn deterministe_et_chaque_candidat_une_fois() {
        let c: Vec<_> = (1..=10)
            .map(|i| cand(i, 1 + (i % 3), &format!("N{:02}", 10 - i)))
            .collect();
        let s = vec![salle(1, 4), salle(2, 4), salle(3, 4)];
        let a = proposer(&c, &s, &[]);
        assert_eq!(a, proposer(&c, &s, &[]));
        assert_eq!(a.places.len(), 10);
        assert!(a.sans_place.is_empty());
        let vus: HashSet<_> = a.places.iter().map(|p| p.candidat_id).collect();
        assert_eq!(vus.len(), 10);
        for sl in &s {
            let n = a
                .places
                .iter()
                .filter(|p| p.salle_epreuve_id == sl.salle_epreuve_id)
                .count();
            assert!(n <= sl.capacite_utile);
        }
    }

    #[test]
    fn capacite_insuffisante_signalee() {
        let c: Vec<_> = (1..=5).map(|i| cand(i, 1, "N")).collect();
        let a = proposer(&c, &[salle(1, 2), salle(2, 1)], &[]);
        assert_eq!(a.places.len(), 3);
        assert_eq!(a.sans_place.len(), 2);
    }

    #[test]
    fn tables_alphabetiques_en_sautant_les_verrouillees() {
        let c = vec![cand(1, 1, "Zola"), cand(2, 1, "Adam"), cand(3, 1, "Moreau")];
        let mut s = salle(1, 5);
        s.tables_prises = vec![1, 3];
        let a = proposer(&c, &[s], &[]);
        let t = |id: u128| {
            a.places
                .iter()
                .find(|p| p.candidat_id == u(id))
                .unwrap()
                .numero_table
        };
        assert_eq!(
            (t(2), t(3), t(1)),
            (2, 4, 5),
            "Adam, Moreau, Zola sur les tables libres"
        );
    }

    #[test]
    fn classes_melangees() {
        // Deux classes de trois : la première salle de trois places mêle les deux classes.
        let c = vec![
            cand(1, 1, "A"),
            cand(2, 1, "B"),
            cand(3, 1, "C"),
            cand(4, 2, "D"),
            cand(5, 2, "E"),
            cand(6, 2, "F"),
        ];
        let a = proposer(&c, &[salle(1, 3), salle(2, 3)], &[]);
        let classes: HashSet<_> = a
            .places
            .iter()
            .filter(|p| p.salle_epreuve_id == u(501))
            .map(|p| if p.candidat_id.as_u128() <= 3 { 1 } else { 2 })
            .collect();
        assert_eq!(classes.len(), 2);
    }

    #[test]
    fn voisins_separes() {
        // Dans une salle de six, 1 et 2 (alphabétiques voisins) sont à séparer.
        let c: Vec<_> = (1..=6).map(|i| cand(i, 1, &format!("N{i}"))).collect();
        let a = proposer(&c, &[salle(1, 6)], &[(u(1001), u(1002))]);
        assert!(a.voisins_restants.is_empty());
        let t = |id: u128| {
            a.places
                .iter()
                .find(|p| p.candidat_id == u(id))
                .unwrap()
                .numero_table
        };
        assert!(t(1).abs_diff(t(2)) >= 2);
    }

    #[test]
    fn salle_a_part_reservee_a_ceux_qui_en_ont_besoin() {
        let mut c: Vec<_> = (1..=4).map(|i| cand(i, 1, &format!("N{i}"))).collect();
        c[0].besoin_salle_a_part = true;
        let mut part = salle(2, 3);
        part.a_part = true;
        let a = proposer(&c, &[salle(1, 5), part], &[]);
        let dans = |salle_id: u128| -> Vec<Uuid> {
            a.places
                .iter()
                .filter(|p| p.salle_epreuve_id == u(salle_id))
                .map(|p| p.candidat_id)
                .collect()
        };
        assert_eq!(
            dans(502),
            vec![u(1)],
            "seul le candidat qui en a besoin est en salle à part"
        );
        assert_eq!(dans(501).len(), 3);
        // Sans salle à part, le candidat reste sans place : on ne le mêle pas aux autres.
        let b = proposer(&c, &[salle(1, 5)], &[]);
        assert_eq!(b.sans_place, vec![u(1)]);
    }

    #[test]
    fn voisins_irreparables_signales() {
        // Deux candidats dans une salle de deux : impossible à séparer.
        let c = vec![cand(1, 1, "A"), cand(2, 1, "B")];
        let a = proposer(&c, &[salle(1, 2)], &[(u(1001), u(1002))]);
        assert_eq!(a.voisins_restants.len(), 1);
    }
}
