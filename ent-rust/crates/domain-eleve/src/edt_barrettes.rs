//! Barrettes (STR-58) : des cours alignés ont lieu au même moment. Avant le calcul, les séances de même durée et
//! de même semaine des cours d'une barrette sont réunies en une seule, qui réserve tous les professeurs, tous les
//! élèves et une salle par cours. Quand une séance de la barrette ne peut plus bouger, les autres visent sa case.

use std::collections::{BTreeMap, HashMap, HashSet};

use uuid::Uuid;

use super::{Entree, Mode, Piece, Position};

/// Ce que la préparation retient pour le calcul puis pour le résultat.
#[derive(Default)]
pub(super) struct Barrettes {
    /// Séances absorbées, par séance porteuse.
    pub suiveuses: HashMap<Uuid, Vec<Piece>>,
    /// Cours d'origine réunis sous un cours porteur.
    pub membres: HashMap<Uuid, Vec<Uuid>>,
    /// Case imposée par une séance de la même barrette qui ne bouge pas.
    pub imposees: HashMap<Uuid, (i16, usize)>,
}

fn fixe(p: &Piece, mode: Mode) -> Option<(i16, usize)> {
    p.actuelle.as_ref().filter(|_| p.verrouillee || mode == Mode::Completer).map(|a| (a.jour, a.debut))
}

/// Réunit les séances des cours alignés. Deux cours qui partagent un professeur ne sont jamais réunis.
pub(super) fn reunir(e: &mut Entree, mode: Mode) -> Barrettes {
    let mut out = Barrettes::default();
    let mut groupes: BTreeMap<Uuid, Vec<usize>> = BTreeMap::new();
    for (i, c) in e.cours.iter().enumerate() {
        if let Some(b) = c.barrette {
            groupes.entry(b).or_default().push(i);
        }
    }
    let mut porteurs: HashMap<Vec<Uuid>, Uuid> = HashMap::new();
    let mut absorbees: HashSet<Uuid> = HashSet::new();
    let mut remplacees: HashMap<Uuid, Piece> = HashMap::new();
    for membres in groupes.values().filter(|m| m.len() > 1) {
        // Séances par (durée, semaine) puis par cours, celles qui ne bougent pas en premier.
        let mut par_forme: BTreeMap<(usize, &str), Vec<Vec<&Piece>>> = BTreeMap::new();
        for (rang, &i) in membres.iter().enumerate() {
            for p in e.pieces.iter().filter(|p| p.cours_id == e.cours[i].id) {
                let l = par_forme.entry((p.duree, p.semaine.as_str())).or_insert_with(|| vec![Vec::new(); membres.len()]);
                l[rang].push(p);
            }
        }
        for mut listes in par_forme.into_values() {
            for l in &mut listes {
                l.sort_by_key(|p| (fixe(p, mode).map_or((1, 0, 0), |(j, d)| (0, j, d)), p.id));
            }
            let combien = listes.iter().map(Vec::len).max().unwrap_or(0);
            for k in 0..combien {
                let lot: Vec<(usize, &Piece)> =
                    listes.iter().enumerate().filter_map(|(rang, l)| l.get(k).map(|p| (membres[rang], *p))).collect();
                if lot.len() < 2 {
                    continue;
                }
                if let Some(case) = lot.iter().find_map(|(_, p)| fixe(p, mode)) {
                    for (_, p) in lot.iter().filter(|(_, p)| fixe(p, mode).is_none()) {
                        out.imposees.insert(p.id, case);
                    }
                    continue;
                }
                let mut profs = HashSet::new();
                let reunis: Vec<(usize, &Piece)> = lot
                    .into_iter()
                    .filter(|(i, _)| {
                        let libres = e.cours[*i].intervenants.iter().all(|a| !profs.contains(a));
                        if libres {
                            profs.extend(e.cours[*i].intervenants.iter().copied());
                        }
                        libres
                    })
                    .collect();
                let Some((&(_, premiere), suite)) = reunis.split_first() else { continue };
                if suite.is_empty() {
                    continue;
                }
                let ids: Vec<Uuid> = reunis.iter().map(|(i, _)| e.cours[*i].id).collect();
                let porteur = *porteurs.entry(ids.clone()).or_insert_with(Uuid::new_v4);
                out.membres.insert(porteur, ids);
                let mut tete = premiere.clone();
                tete.cours_id = porteur;
                // La place actuelle n'est gardée que si toute la barrette y est déjà.
                if let Some(a) = tete.actuelle.take() {
                    if suite.iter().all(|(_, p)| p.actuelle.as_ref().is_some_and(|x| x.jour == a.jour && x.debut == a.debut)) {
                        tete.actuelle = Some(a);
                    }
                }
                out.suiveuses.insert(tete.id, suite.iter().map(|(_, p)| (*p).clone()).collect());
                absorbees.extend(suite.iter().map(|(_, p)| p.id));
                remplacees.insert(tete.id, tete);
            }
        }
    }
    e.pieces.retain(|p| !absorbees.contains(&p.id));
    for p in &mut e.pieces {
        if let Some(n) = remplacees.remove(&p.id) {
            *p = n;
        }
    }
    let mut porteurs: Vec<(Uuid, Vec<Uuid>)> = out.membres.iter().map(|(a, b)| (*a, b.clone())).collect();
    porteurs.sort_by_key(|(_, ids)| ids.clone());
    for (porteur, ids) in porteurs {
        let membres: Vec<_> = ids.iter().filter_map(|id| e.cours.iter().find(|c| c.id == *id).cloned()).collect();
        let Some(mut c) = membres.first().cloned() else { continue };
        c.id = porteur;
        c.intervenants = membres.iter().flat_map(|m| m.intervenants.iter().copied()).collect();
        c.eleves = membres.iter().flat_map(|m| m.eleves.iter().copied()).collect();
        let fermees: HashSet<_> = ids.iter().filter_map(|id| e.interdits_cours.get(id)).flatten().copied().collect();
        if !fermees.is_empty() {
            e.interdits_cours.insert(porteur, fermees);
        }
        if let Some(l) = ids.iter().find_map(|id| e.limites_cours.get(id)).copied() {
            e.limites_cours.insert(porteur, l);
        }
        e.cours.push(c);
    }
    out
}

/// Position d'une séance absorbée : la case de sa porteuse, avec ses propres salles.
pub(super) fn position_suiveuse(porteuse: &Position, lieux: Vec<Uuid>) -> Position {
    Position { jour: porteuse.jour, debut: porteuse.debut, lieux }
}
