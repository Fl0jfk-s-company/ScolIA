//! Plan de classe (N5) : manipulation de la grille avant enregistrement (logique pure).

use std::collections::BTreeMap;

use ent_web_api::plan_classe_types::{
    PlacePlanDto, PlanClasseBody, PlanClasseDto, PLAN_DIMENSION_MAX,
};
use uuid::Uuid;

/// La grille en cours de saisie. La clé est (rang, place), à partir de 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grille {
    pub rangees: i16,
    pub colonnes: i16,
    pub places: BTreeMap<(i16, i16), Uuid>,
}

impl Grille {
    pub fn depuis(plan: &PlanClasseDto) -> Self {
        Self {
            rangees: plan.rangees,
            colonnes: plan.colonnes,
            places: plan
                .places
                .iter()
                .map(|p| ((p.rang, p.colonne), p.eleve_id))
                .collect(),
        }
    }

    pub fn corps(&self, version: i32) -> PlanClasseBody {
        PlanClasseBody {
            rangees: self.rangees,
            colonnes: self.colonnes,
            version,
            places: self
                .places
                .iter()
                .map(|(&(rang, colonne), &eleve_id)| PlacePlanDto {
                    rang,
                    colonne,
                    eleve_id,
                })
                .collect(),
        }
    }

    pub fn siege_de(&self, eleve: Uuid) -> Option<(i16, i16)> {
        self.places
            .iter()
            .find_map(|(siege, e)| (*e == eleve).then_some(*siege))
    }

    /// Installe l'élève à cette place. L'occupant prend la place quittée ; s'il n'y en avait pas, il redevient à placer.
    pub fn deplacer(&mut self, eleve: Uuid, destination: (i16, i16)) {
        let origine = self.siege_de(eleve);
        if let Some(o) = origine {
            self.places.remove(&o);
        }
        if let (Some(occupant), Some(o)) = (self.places.insert(destination, eleve), origine) {
            self.places.insert(o, occupant);
        }
    }

    pub fn retirer(&mut self, eleve: Uuid) {
        self.places.retain(|_, e| *e != eleve);
    }

    /// Installe les élèves qui n'ont pas de place sur les places libres, rang par rang. Renvoie ceux qui ne tiennent pas.
    pub fn placer_les_restants(&mut self, eleves: &[Uuid]) -> usize {
        let restants: Vec<Uuid> = eleves
            .iter()
            .copied()
            .filter(|e| self.siege_de(*e).is_none())
            .collect();
        let libres: Vec<(i16, i16)> = (1..=self.rangees)
            .flat_map(|r| (1..=self.colonnes).map(move |c| (r, c)))
            .filter(|s| !self.places.contains_key(s))
            .collect();
        for (siege, eleve) in libres.iter().zip(&restants) {
            self.places.insert(*siege, *eleve);
        }
        restants.len().saturating_sub(libres.len())
    }

    /// Range toute la classe dans l'ordre donné (l'ordre alphabétique du serveur).
    pub fn ranger(&mut self, eleves: &[Uuid]) -> usize {
        self.places.clear();
        self.placer_les_restants(eleves)
    }

    /// Change la taille de la grille ; les élèves qui en sortent redeviennent à placer.
    pub fn redimensionner(&mut self, rangees: i16, colonnes: i16) {
        self.rangees = rangees.clamp(1, PLAN_DIMENSION_MAX);
        self.colonnes = colonnes.clamp(1, PLAN_DIMENSION_MAX);
        let (r, c) = (self.rangees, self.colonnes);
        self.places
            .retain(|&(rang, colonne), _| rang <= r && colonne <= c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(n: u128) -> Vec<Uuid> {
        (1..=n).map(Uuid::from_u128).collect()
    }

    fn grille() -> Grille {
        Grille {
            rangees: 2,
            colonnes: 2,
            places: BTreeMap::new(),
        }
    }

    #[test]
    fn echange_de_deux_eleves_et_occupant_renvoye() {
        let e = ids(3);
        let mut g = grille();
        g.deplacer(e[0], (1, 1));
        g.deplacer(e[1], (1, 2));
        g.deplacer(e[0], (1, 2));
        assert_eq!(g.siege_de(e[0]), Some((1, 2)));
        assert_eq!(g.siege_de(e[1]), Some((1, 1)));
        g.deplacer(e[2], (1, 2));
        assert_eq!(g.siege_de(e[0]), None);
        g.retirer(e[2]);
        assert_eq!(g.places.len(), 1);
    }

    #[test]
    fn rangement_et_reduction_de_la_grille() {
        let e = ids(5);
        let mut g = grille();
        assert_eq!(g.ranger(&e), 1, "cinq élèves pour quatre places");
        assert_eq!(g.siege_de(e[2]), Some((2, 1)));
        g.redimensionner(1, 20);
        assert_eq!((g.rangees, g.colonnes, g.places.len()), (1, 12, 2));
        assert_eq!(g.placer_les_restants(&e), 0);
        assert_eq!(g.siege_de(e[4]), Some((1, 5)));
    }
}
