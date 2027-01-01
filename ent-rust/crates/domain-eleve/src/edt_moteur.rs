//! Génération automatique de l'emploi du temps (socle 10, lots T8b et T16, `10_EMPLOI_DU_TEMPS.md` §11).
//!
//! Moteur maison, pur (aucune entrée-sortie) et déterministe : mêmes entrées et même graine donnent le même résultat.
//! Construction « pièce la plus contrainte d'abord » avec chaînes d'éjection bornées, puis amélioration par déplacements
//! qui ne dégradent jamais le coût. Aucun code repris d'un autre logiciel (FET est sous AGPL, D-005).

use std::collections::{BTreeSet, HashMap, HashSet};

use uuid::Uuid;

/// Créneaux au plus par jour (les occupations sont des masques sur 64 bits).
pub const CRENEAUX_MAX: usize = 64;

/// Lieu d'une séance ou case d'un créneau : `(jour 1..7, index du créneau dans la journée)`.
pub type Case = (i16, usize);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Position {
    pub jour: i16,
    pub debut: usize,
    pub lieux: Vec<Uuid>,
}

#[derive(Debug, Clone)]
pub struct Piece {
    pub id: Uuid,
    pub cours_id: Uuid,
    pub duree: usize,
    /// `toutes` ou une étiquette de semaine (`A`, `B`…).
    pub semaine: String,
    pub type_lieu: Option<String>,
    pub lieu_impose: Option<Uuid>,
    /// Place actuelle dans le brouillon de départ, s'il y en a une.
    pub actuelle: Option<Position>,
    /// Ne bouge jamais (verrou posé à la main, ou placement conservé).
    pub verrouillee: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Cours {
    pub id: Uuid,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub intervenants: Vec<Uuid>,
    pub eleves: BTreeSet<Uuid>,
    /// Barrette (STR-58) : les cours d'une même barrette ont lieu au même moment.
    pub barrette: Option<Uuid>,
}

/// Un seuil de journée : obligatoire (jamais aggravé) ou souhaité (se paie `poids`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seuil {
    pub minutes: u16,
    pub obligatoire: bool,
    pub poids: i64,
}

/// Limites d'une journée pour une personne (élèves d'un cours, ou professeur).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Limite {
    /// Pause de midi minimale, quand la journée a des cours le matin et l'après-midi.
    pub pause: Option<Seuil>,
    /// Durée maximale du premier au dernier cours.
    pub amplitude: Option<Seuil>,
}

#[derive(Debug, Clone, Default)]
pub struct Entree {
    /// Jours ouvrés, dans l'ordre.
    pub jours: Vec<i16>,
    /// Demi-journée de chaque créneau de la journée, dans l'ordre (un bloc ne la traverse jamais).
    pub demi_journees: Vec<String>,
    pub pieces: Vec<Piece>,
    pub cours: Vec<Cours>,
    /// `(salle, type)`.
    pub salles: Vec<(Uuid, String)>,
    /// Plages fermées à tout l'établissement.
    pub interdits: HashSet<Case>,
    /// Plages fermées à certains cours seulement (contraintes d'un niveau, d'une classe ou d'un groupe).
    pub interdits_cours: HashMap<Uuid, HashSet<Case>>,
    /// Indisponibilités dures par intervenant.
    pub indispos: HashMap<Uuid, HashSet<Case>>,
    /// Indisponibilités dures par salle.
    pub lieux_bloques: HashMap<Uuid, HashSet<Case>>,
    /// Début et fin de chaque créneau, en minutes depuis minuit (même ordre que `demi_journees`).
    /// Vide : les limites de journée ne s'appliquent pas.
    pub horaires: Vec<(u16, u16)>,
    /// Limites côté élèves, par cours.
    pub limites_cours: HashMap<Uuid, Limite>,
    /// Limites de chaque professeur.
    pub limite_profs: Limite,
    /// Plages que l'intervenant préfère éviter (vœux arbitrés « souples »).
    pub evites: HashMap<Uuid, HashSet<Case>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Tout ce qui est déjà placé reste ; on place le reste.
    Completer,
    /// Seuls les placements verrouillés restent ; tout le reste est recalculé.
    Recalculer,
    /// On garde au maximum l'existant : seuls les placements en conflit (ou absents) bougent.
    Reparer,
}

#[derive(Debug, Clone, Copy)]
pub struct Reglage {
    pub mode: Mode,
    pub graine: u64,
    /// Budget de travail (nombre de cases essayées) : borne le calcul sans dépendre de l'horloge.
    pub budget: u64,
}

impl Default for Reglage {
    fn default() -> Self {
        Self { mode: Mode::Completer, graine: 1, budget: 4_000_000 }
    }
}

/// Pourquoi une pièce n'a pas de place : nombre de cases écartées pour chaque motif (une case peut en cumuler plusieurs).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Raison {
    pub cases: u32,
    pub trop_long: bool,
    pub plage_fermee: u32,
    pub intervenant_indisponible: u32,
    pub intervenant_pris: u32,
    pub classe_prise: u32,
    pub salle_prise: u32,
    pub aucune_salle_du_type: bool,
    /// Cases écartées par une limite de journée obligatoire (pause de midi, amplitude).
    pub journee_hors_limite: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonPlacee {
    pub piece_id: Uuid,
    pub cours_id: Uuid,
    pub duree: usize,
    pub raison: Raison,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Qualite {
    /// Créneaux libres coincés entre deux cours, côté classes et groupes.
    pub trous_classes: u32,
    pub trous_professeurs: u32,
    /// Fois où une même matière revient deux fois le même jour.
    pub repetitions: u32,
    /// Séances posées sur une plage que le professeur préférait éviter.
    pub voeux_non_suivis: u32,
    /// Journées (classe ou professeur) dont la pause de midi est trop courte.
    pub pauses_courtes: u32,
    /// Journées (classe ou professeur) trop longues.
    pub journees_longues: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resultat {
    pub placements: Vec<(Uuid, Position)>,
    pub non_placees: Vec<NonPlacee>,
    /// Pièces qui avaient une place et en ont changé.
    pub deplacees: u32,
    pub qualite: Qualite,
    /// Le budget de calcul a été épuisé : un nouvel essai avec une autre graine peut faire mieux.
    pub budget_epuise: bool,
}

struct Alea(u64);

impl Alea {
    fn suivant(&mut self) -> u64 {
        // SplitMix64 : petit, stable d'une version de Rust à l'autre.
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn sous(&mut self, n: usize) -> usize {
        usize::try_from(self.suivant() % n.max(1) as u64).unwrap_or(0)
    }
}

fn exige(piece: &Piece) -> bool {
    piece.lieu_impose.is_some() || piece.type_lieu.is_some()
}

fn semaines_se_recoupent(a: &str, b: &str) -> bool {
    a == "toutes" || b == "toutes" || a == b
}

struct Etat<'a> {
    e: &'a Entree,
    /// Index du cours de chaque pièce.
    cours_de: Vec<usize>,
    /// Deux cours partagent des élèves.
    conflit_public: Vec<Vec<bool>>,
    /// Classes ou groupes occupés par chaque cours (plusieurs pour une barrette réunie).
    publics: Vec<Vec<Uuid>>,
    barrettes: barrettes::Barrettes,
    position: Vec<Option<Position>>,
    /// Pièces posées, par jour (indice = jour).
    par_jour: [Vec<usize>; 8],
    budget: u64,
    mode: Mode,
}

impl<'a> Etat<'a> {
    fn cours(&self, p: usize) -> &'a Cours {
        &self.e.cours[self.cours_de[p]]
    }

    fn fermee(&self, p: usize, case: Case) -> bool {
        self.e.interdits.contains(&case) || self.e.interdits_cours.get(&self.cours(p).id).is_some_and(|s| s.contains(&case))
    }

    fn payer(&mut self) -> bool {
        if self.budget == 0 {
            return false;
        }
        self.budget -= 1;
        true
    }

    /// La case est possible sans regarder les autres pièces.
    fn case_ouverte(&self, p: usize, jour: i16, debut: usize) -> bool {
        let piece = &self.e.pieces[p];
        let fin = debut + piece.duree;
        if fin > self.e.demi_journees.len() {
            return false;
        }
        if self.barrettes.imposees.get(&piece.id).is_some_and(|c| *c != (jour, debut)) {
            return false;
        }
        let demi = &self.e.demi_journees[debut];
        (debut..fin).all(|i| {
            &self.e.demi_journees[i] == demi
                && !self.fermee(p, (jour, i))
                && !self
                    .cours(p)
                    .intervenants
                    .iter()
                    .any(|a| self.e.indispos.get(a).is_some_and(|s| s.contains(&(jour, i))))
        })
    }

    fn chevauche(&self, q: usize, p: usize, debut: usize) -> bool {
        let Some(pos) = &self.position[q] else { return false };
        let piece = &self.e.pieces[p];
        let autre = &self.e.pieces[q];
        pos.debut < debut + piece.duree
            && debut < pos.debut + autre.duree
            && semaines_se_recoupent(&piece.semaine, &autre.semaine)
    }

    fn partage_personnes(&self, p: usize, q: usize) -> bool {
        let (a, b) = (self.cours_de[p], self.cours_de[q]);
        a == b
            || self.conflit_public[a][b]
            || self.cours(p).intervenants.iter().any(|x| self.cours(q).intervenants.contains(x))
    }

    fn salles_pour(&self, piece: &Piece) -> Vec<Uuid> {
        if let Some(l) = piece.lieu_impose {
            return vec![l];
        }
        match &piece.type_lieu {
            Some(t) => self.e.salles.iter().filter(|(_, x)| x == t).map(|(id, _)| *id).collect(),
            None => Vec::new(),
        }
    }

    fn salles_possibles(&self, p: usize) -> Vec<Uuid> {
        self.salles_pour(&self.e.pieces[p])
    }

    fn exige_salle(&self, p: usize) -> bool {
        exige(&self.e.pieces[p])
    }

    /// Choix de la salle pour une case, en écartant celles prises par `occupants`. `None` : aucune salle libre.
    fn salle_de(
        &self,
        p: usize,
        piece: &Piece,
        jour: i16,
        debut: usize,
        ignores: &[usize],
        prises: &[Uuid],
    ) -> Option<Vec<Uuid>> {
        let duree = piece.duree;
        let dispo = |l: Uuid| !prises.contains(&l) && self.salle_dispo(p, l, jour, debut, duree, ignores);
        if !exige(piece) {
            // Une pièce sans exigence garde les salles qu'elle avait, si elles sont libres.
            let anciennes = piece.actuelle.as_ref().map(|a| a.lieux.clone()).unwrap_or_default();
            return Some(
                anciennes
                    .into_iter()
                    .filter(|l| dispo(*l))
                    .collect(),
            );
        }
        let mut possibles = self.salles_pour(piece);
        // La salle d'origine d'abord (stabilité).
        if let Some(a) = &piece.actuelle {
            // Plusieurs salles déjà réservées ensemble : on les garde toutes si elles restent libres.
            if a.lieux.len() > 1
                && a.lieux.iter().any(|l| possibles.contains(l))
                && a.lieux.iter().all(|l| dispo(*l))
            {
                return Some(a.lieux.clone());
            }
            possibles.sort_by_key(|l| !a.lieux.contains(l));
        }
        possibles
            .into_iter()
            .find(|l| dispo(*l))
            .map(|l| vec![l])
    }

    /// Salles d'une séance et de celles qu'elle porte (barrette), toutes différentes.
    fn salles_lot(&self, p: usize, jour: i16, debut: usize, ignores: &[usize]) -> Option<Vec<Vec<Uuid>>> {
        let piece = &self.e.pieces[p];
        let suite = self.barrettes.suiveuses.get(&piece.id).map(Vec::as_slice).unwrap_or_default();
        let mut prises = Vec::new();
        let mut lot = Vec::with_capacity(1 + suite.len());
        for x in std::iter::once(piece).chain(suite) {
            let lieux = self.salle_de(p, x, jour, debut, ignores, &prises)?;
            prises.extend(lieux.iter().copied());
            lot.push(lieux);
        }
        Some(lot)
    }

    fn salle_libre(&self, p: usize, jour: i16, debut: usize, ignores: &[usize]) -> Option<Vec<Uuid>> {
        self.salles_lot(p, jour, debut, ignores).map(|l| l.concat())
    }

    fn salle_dispo(&self, p: usize, salle: Uuid, jour: i16, debut: usize, duree: usize, ignores: &[usize]) -> bool {
        if (debut..debut + duree).any(|i| self.e.lieux_bloques.get(&salle).is_some_and(|s| s.contains(&(jour, i)))) {
            return false;
        }
        !self.par_jour[jour as usize].iter().any(|&q| {
            q != p
                && !ignores.contains(&q)
                && self.chevauche(q, p, debut)
                && self.position[q].as_ref().is_some_and(|x| x.lieux.contains(&salle))
        })
    }

    /// Pièces posées qui empêchent de mettre `p` sur cette case pour une raison de personnes.
    fn gene(&self, p: usize, jour: i16, debut: usize) -> Vec<usize> {
        self.par_jour[jour as usize]
            .iter()
            .copied()
            .filter(|&q| q != p && self.chevauche(q, p, debut) && self.partage_personnes(p, q))
            .collect()
    }

    /// Minutes de dépassement `(pause, amplitude)` d'une journée occupée selon `masque`.
    fn depassement(&self, masque: u64, l: &Limite) -> (i64, i64) {
        let h = &self.e.horaires;
        if h.len() < self.e.demi_journees.len() || masque == 0 {
            return (0, 0);
        }
        let occupes = || (0..self.e.demi_journees.len()).filter(|i| masque & (1 << i) != 0);
        let amplitude = l.amplitude.map_or(0, |s| {
            let premier = occupes().next().map_or(0, |i| h[i].0);
            let dernier = occupes().next_back().map_or(0, |i| h[i].1);
            (i64::from(dernier) - i64::from(premier) - i64::from(s.minutes)).max(0)
        });
        let pause = l.pause.map_or(0, |s| {
            let matin = occupes().rfind(|&i| self.e.demi_journees[i] == "matin");
            let apres = occupes().find(|&i| self.e.demi_journees[i] != "matin");
            match (matin, apres) {
                (Some(m), Some(a)) => (i64::from(s.minutes) - (i64::from(h[a].0) - i64::from(h[m].1))).max(0),
                _ => 0,
            }
        });
        (pause, amplitude)
    }

    /// Les journées touchées par `p` posée sur cette case : masques avant et après, avec leurs limites.
    fn journees(&self, p: usize, jour: i16, debut: usize, ignores: &[usize]) -> Vec<(u64, u64, Limite)> {
        let cours = self.cours(p);
        let moi = self.cours_de[p];
        let bits: u64 = (debut..debut + self.e.pieces[p].duree).fold(0, |m, i| m | (1 << i));
        let mut v = Vec::with_capacity(1 + cours.intervenants.len());
        let hors = |q: usize| q != p && !ignores.contains(&q);
        if let Some(l) = self.e.limites_cours.get(&cours.id) {
            let m = self.masque(jour, |q| {
                let x = self.cours_de[q];
                hors(q) && (x == moi || self.conflit_public[moi][x])
            });
            v.push((m, m | bits, *l));
        }
        if self.e.limite_profs != Limite::default() {
            for a in &cours.intervenants {
                let m = self.masque(jour, |q| hors(q) && self.cours(q).intervenants.contains(a));
                v.push((m, m | bits, self.e.limite_profs));
            }
        }
        v
    }

    /// Aucune limite obligatoire n'est aggravée.
    fn limites_ok(&self, p: usize, jour: i16, debut: usize, ignores: &[usize]) -> bool {
        self.journees(p, jour, debut, ignores).into_iter().all(|(avant, apres, l)| {
            let (a, b) = (self.depassement(avant, &l), self.depassement(apres, &l));
            !(l.pause.is_some_and(|s| s.obligatoire) && b.0 > a.0 || l.amplitude.is_some_and(|s| s.obligatoire) && b.1 > a.1)
        })
    }

    /// Coût des limites souhaitées.
    fn cout_limites(&self, p: usize, jour: i16, debut: usize) -> i64 {
        let mut c = 0;
        for (avant, apres, l) in self.journees(p, jour, debut, &[]) {
            let (a, b) = (self.depassement(avant, &l), self.depassement(apres, &l));
            for (seuil, x, y) in [(l.pause, a.0, b.0), (l.amplitude, a.1, b.1)] {
                if let Some(s) = seuil {
                    // Un forfait par journée qui dépasse, plus un point par quart d'heure en trop.
                    c += s.poids * (i64::from(y > 0) - i64::from(x > 0)) + (y - x) / 15;
                }
            }
        }
        c
    }

    /// Position libre (personnes et salle) sur cette case, ou `None`.
    fn libre(&self, p: usize, jour: i16, debut: usize) -> Option<Position> {
        if !self.case_ouverte(p, jour, debut)
            || !self.gene(p, jour, debut).is_empty()
            || !self.limites_ok(p, jour, debut, &[])
        {
            return None;
        }
        self.salle_libre(p, jour, debut, &[]).map(|lieux| Position { jour, debut, lieux })
    }

    fn poser(&mut self, p: usize, pos: Position) {
        self.par_jour[pos.jour as usize].push(p);
        self.position[p] = Some(pos);
    }

    fn oter(&mut self, p: usize) -> Option<Position> {
        let pos = self.position[p].take()?;
        self.par_jour[pos.jour as usize].retain(|&q| q != p);
        Some(pos)
    }

    /// Occupation (masque de créneaux) d'un jour pour les pièces retenues par `garde`.
    fn masque(&self, jour: i16, garde: impl Fn(usize) -> bool) -> u64 {
        let mut m = 0u64;
        for &q in &self.par_jour[jour as usize] {
            if let Some(pos) = &self.position[q] {
                if garde(q) {
                    for i in pos.debut..pos.debut + self.e.pieces[q].duree {
                        m |= 1 << i;
                    }
                }
            }
        }
        m
    }

    /// Nombre de pièces déjà posées de l'intervenant `a` qui tombent sur une plage qu'il préfère éviter.
    fn voeux_non_suivis_de(&self, a: Uuid) -> i64 {
        let Some(evites) = self.e.evites.get(&a) else { return 0 };
        let mut n = 0;
        for jour in &self.e.jours {
            for &q in &self.par_jour[*jour as usize] {
                if let Some(pos) = &self.position[q] {
                    if self.cours(q).intervenants.contains(&a)
                        && (pos.debut..pos.debut + self.e.pieces[q].duree).any(|i| evites.contains(&(*jour, i)))
                    {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// Vœux non suivis : total, et somme des carrés par intervenant (plus petite quand ils sont mieux partagés).
    fn bilan_voeux(&self) -> (i64, i64) {
        self.e.evites.keys().fold((0, 0), |(t, c), a| {
            let n = self.voeux_non_suivis_de(*a);
            (t + n, c + n * n)
        })
    }

    fn partager_voeux(&mut self, mobiles: &[usize]) {
        let mut bilan = self.bilan_voeux();
        for &i in mobiles {
            for &j in mobiles {
                if i == j || bilan.0 == 0 || self.e.pieces[i].duree != self.e.pieces[j].duree {
                    continue;
                }
                if !self.payer() {
                    return;
                }
                let (Some(a), Some(b)) = (self.position[i].clone(), self.position[j].clone()) else { continue };
                if (a.jour, a.debut) == (b.jour, b.debut) {
                    continue;
                }
                let avant = self.qualite();
                self.oter(i);
                self.oter(j);
                if let Some(x) = self.libre(i, b.jour, b.debut) {
                    self.poser(i, x);
                    if let Some(y) = self.libre(j, a.jour, a.debut) {
                        self.poser(j, y);
                        let apres = self.bilan_voeux();
                        let q = self.qualite();
                        if apres.0 <= bilan.0
                            && apres.1 < bilan.1
                            && q.trous_classes <= avant.trous_classes
                            && q.pauses_courtes <= avant.pauses_courtes
                            && q.journees_longues <= avant.journees_longues
                        {
                            bilan = apres;
                            continue;
                        }
                        self.oter(j);
                    }
                    self.oter(i);
                }
                self.poser(i, a);
                self.poser(j, b);
            }
        }
    }

    /// Coût des préférences pour la pièce `p` posée en `pos` (la pièce ne doit pas être posée).
    fn cout(&mut self, p: usize, pos: &Position) -> i64 {
        let cours = self.cours(p);
        let moi = self.cours_de[p];
        let bits: u64 = (pos.debut..pos.debut + self.e.pieces[p].duree).fold(0, |m, i| m | (1 << i));
        let mut c = 0i64;
        // Classe ou groupe : trous, charge de la journée, matière répétée.
        let classe = self.masque(pos.jour, |q| {
            let x = self.cours_de[q];
            x == moi || self.conflit_public[moi][x]
        });
        c += 10 * (i64::from(trous(classe | bits)) - i64::from(trous(classe)));
        let charge = i64::from(classe.count_ones());
        c += charge; // répartir la semaine : une journée déjà chargée coûte davantage.
        if self.par_jour[pos.jour as usize].iter().any(|&q| self.cours_de[q] == moi) {
            c += 25;
        }
        for a in &cours.intervenants {
            let prof = self.masque(pos.jour, |q| self.cours(q).intervenants.contains(a));
            c += 4 * (i64::from(trous(prof | bits)) - i64::from(trous(prof)));
            if let Some(ev) = self.e.evites.get(a) {
                if (pos.debut..pos.debut + self.e.pieces[p].duree).any(|i| ev.contains(&(pos.jour, i))) {
                    // Équité : un vœu de plus non suivi coûte davantage à qui en a déjà, pour ne pas charger le même.
                    c += 20 + 15 * self.voeux_non_suivis_de(*a);
                }
            }
        }
        c += self.cout_limites(p, pos.jour, pos.debut);
        // Les fins de journée en dernier.
        c += i64::try_from(pos.debut).unwrap_or(0) / 3;
        // Stabilité : déplacer une pièce déjà connue coûte.
        if let Some(a) = &self.e.pieces[p].actuelle {
            if self.mode == Mode::Reparer && (a.jour != pos.jour || a.debut != pos.debut) {
                let proche = if a.jour == pos.jour { 0 } else { 100 };
                c += 1000 + proche;
            }
        }
        c
    }

    /// Meilleure case libre pour `p` (égalités départagées par la graine).
    fn meilleure(&mut self, p: usize, alea: &mut Alea) -> Option<(i64, Position)> {
        let mut meilleur: Option<(i64, u64, Position)> = None;
        for jour in self.e.jours.clone() {
            for debut in 0..self.e.demi_journees.len() {
                if !self.payer() {
                    return meilleur.map(|(c, _, p)| (c, p));
                }
                let Some(pos) = self.libre(p, jour, debut) else { continue };
                let c = self.cout(p, &pos);
                let t = alea.suivant();
                if meilleur.as_ref().is_none_or(|(mc, mt, _)| (c, t) < (*mc, *mt)) {
                    meilleur = Some((c, t, pos));
                }
            }
        }
        meilleur.map(|(c, _, p)| (c, p))
    }

    /// Pose `p`, en déplaçant au besoin quelques pièces gênantes (chaîne d'éjection bornée).
    fn inserer(&mut self, p: usize, profondeur: u8, fige: &mut Vec<bool>, alea: &mut Alea) -> bool {
        if let Some((_, pos)) = self.meilleure(p, alea) {
            self.poser(p, pos);
            return true;
        }
        if profondeur == 0 {
            return false;
        }
        let mut candidats: Vec<(usize, u64, i16, usize, Vec<usize>)> = Vec::new();
        for jour in self.e.jours.clone() {
            for debut in 0..self.e.demi_journees.len() {
                if !self.payer() {
                    return false;
                }
                if !self.case_ouverte(p, jour, debut) {
                    continue;
                }
                let mut gene = self.gene(p, jour, debut);
                if self.salle_libre(p, jour, debut, &gene).is_none() {
                    // La salle manque : éjecter aussi une pièce qui l'occupe.
                    let salles = self.salles_possibles(p);
                    let occupant = self.par_jour[jour as usize].iter().copied().find(|&q| {
                        !fige[q]
                            && !gene.contains(&q)
                            && self.chevauche(q, p, debut)
                            && self.position[q].as_ref().is_some_and(|x| x.lieux.iter().any(|l| salles.contains(l)))
                    });
                    match occupant {
                        Some(q) => gene.push(q),
                        None => continue,
                    }
                }
                if gene.is_empty()
                    || gene.len() > 2
                    || gene.iter().any(|&q| fige[q])
                    || !self.limites_ok(p, jour, debut, &gene)
                {
                    continue;
                }
                candidats.push((gene.len(), alea.suivant(), jour, debut, gene));
            }
        }
        candidats.sort_by_key(|a| (a.0, a.1));
        for (_, _, jour, debut, gene) in candidats.into_iter().take(6) {
            if self.budget == 0 {
                return false;
            }
            // Une chaîne plus profonde peut déplacer d'autres pièces : l'état entier est repris en cas d'échec, sinon une
            // séance déjà placée se retrouverait sans place.
            let avant = (self.position.clone(), self.par_jour.clone());
            for &q in &gene {
                self.oter(q);
            }
            let pose = self.salle_libre(p, jour, debut, &[]).map(|lieux| Position { jour, debut, lieux });
            if let Some(pos) = pose {
                self.poser(p, pos);
                fige[p] = true;
                let tout = gene.iter().all(|&q| self.inserer(q, profondeur - 1, fige, alea));
                fige[p] = false;
                if tout {
                    return true;
                }
            }
            (self.position, self.par_jour) = avant;
        }
        false
    }

    fn raison(&self, p: usize) -> Raison {
        let piece = &self.e.pieces[p];
        let mut r = Raison {
            aucune_salle_du_type: self.exige_salle(p) && self.salles_possibles(p).is_empty(),
            ..Default::default()
        };
        let n = self.e.demi_journees.len();
        for &jour in &self.e.jours {
            for debut in 0..n {
                let fin = debut + piece.duree;
                if fin > n || (debut..fin).any(|i| self.e.demi_journees[i] != self.e.demi_journees[debut]) {
                    continue;
                }
                r.cases += 1;
                if (debut..fin).any(|i| self.fermee(p, (jour, i))) {
                    r.plage_fermee += 1;
                    continue;
                }
                let indispo = self.cours(p).intervenants.iter().any(|a| {
                    self.e.indispos.get(a).is_some_and(|s| (debut..fin).any(|i| s.contains(&(jour, i))))
                });
                if indispo {
                    r.intervenant_indisponible += 1;
                }
                let gene = self.gene(p, jour, debut);
                if gene.iter().any(|&q| {
                    self.cours(p).intervenants.iter().any(|x| self.cours(q).intervenants.contains(x))
                }) {
                    r.intervenant_pris += 1;
                }
                if gene.iter().any(|&q| {
                    let (a, b) = (self.cours_de[p], self.cours_de[q]);
                    a == b || self.conflit_public[a][b]
                }) {
                    r.classe_prise += 1;
                }
                if self.salle_libre(p, jour, debut, &[]).is_none() {
                    r.salle_prise += 1;
                }
                if !self.limites_ok(p, jour, debut, &[]) {
                    r.journee_hors_limite += 1;
                }
            }
        }
        r.trop_long = r.cases == 0;
        r
    }

    fn qualite(&self) -> Qualite {
        let mut q = Qualite::default();
        let mut classes: BTreeSet<Uuid> = BTreeSet::new();
        let mut profs: BTreeSet<Uuid> = BTreeSet::new();
        for (i, c) in self.e.cours.iter().enumerate() {
            classes.extend(self.publics[i].iter().copied());
            profs.extend(c.intervenants.iter().copied());
        }
        for &jour in &self.e.jours {
            // Limites de journée : par classe (ou groupe) puis par professeur.
            for k in &classes {
                let du = |p: usize| self.publics[self.cours_de[p]].contains(k);
                let limite = self.e.cours.iter().find(|c| c.classe_id.or(c.groupe_id) == Some(*k));
                if let Some(l) = limite.and_then(|c| self.e.limites_cours.get(&c.id)) {
                    let (pause, amplitude) = self.depassement(self.masque(jour, du), l);
                    q.pauses_courtes += u32::from(pause > 0);
                    q.journees_longues += u32::from(amplitude > 0);
                }
            }
            for a in &profs {
                let m = self.masque(jour, |p| self.cours(p).intervenants.contains(a));
                let (pause, amplitude) = self.depassement(m, &self.e.limite_profs);
                q.pauses_courtes += u32::from(pause > 0);
                q.journees_longues += u32::from(amplitude > 0);
            }
            for k in &classes {
                q.trous_classes += trous(self.masque(jour, |p| self.publics[self.cours_de[p]].contains(k)));
            }
            for a in &profs {
                q.trous_professeurs += trous(self.masque(jour, |p| self.cours(p).intervenants.contains(a)));
            }
            let mut vus = HashSet::new();
            for &p in &self.par_jour[jour as usize] {
                if !vus.insert(self.cours_de[p]) {
                    q.repetitions += 1;
                }
                let Some(pos) = &self.position[p] else { continue };
                let evite = self.cours(p).intervenants.iter().any(|a| {
                    self.e
                        .evites
                        .get(a)
                        .is_some_and(|s| (pos.debut..pos.debut + self.e.pieces[p].duree).any(|i| s.contains(&(jour, i))))
                });
                if evite {
                    q.voeux_non_suivis += 1;
                }
            }
        }
        q
    }
}

/// Créneaux libres coincés entre le premier et le dernier créneau occupés.
fn trous(m: u64) -> u32 {
    if m == 0 {
        return 0;
    }
    let largeur = 64 - m.leading_zeros() - m.trailing_zeros();
    largeur - m.count_ones()
}

/// Calcule un emploi du temps. Les jours hors 1..7 et les grilles de plus de [`CRENEAUX_MAX`] créneaux sont ignorés.
pub fn generer(entree: &Entree, r: Reglage) -> Resultat {
    let mut e = entree.clone();
    e.jours.retain(|j| (1..=7).contains(j));
    e.demi_journees.truncate(CRENEAUX_MAX);
    // Une pièce dont le cours est inconnu (fermé) est laissée de côté.
    let connus: HashSet<Uuid> = e.cours.iter().map(|c| c.id).collect();
    e.pieces.retain(|p| connus.contains(&p.cours_id) && p.duree >= 1);
    let barrettes = barrettes::reunir(&mut e, r.mode);
    let index: HashMap<Uuid, usize> = e.cours.iter().enumerate().map(|(i, c)| (c.id, i)).collect();
    // Les cours d'origine réunis sous chaque cours (lui-même s'il n'est pas porteur).
    let membres: Vec<Vec<usize>> = e
        .cours
        .iter()
        .enumerate()
        .map(|(i, c)| match barrettes.membres.get(&c.id) {
            Some(ids) => ids.iter().filter_map(|id| index.get(id).copied()).collect(),
            None => vec![i],
        })
        .collect();
    let publics: Vec<Vec<Uuid>> = membres
        .iter()
        .map(|m| m.iter().filter_map(|&x| e.cours[x].classe_id.or(e.cours[x].groupe_id)).collect())
        .collect();
    let en_conflit = |x: usize, y: usize| {
        let (a, b) = (&e.cours[x], &e.cours[y]);
        let meme_classe = a.classe_id.is_some() && a.classe_id == b.classe_id;
        if x == y || a.barrette.is_some() && a.barrette == b.barrette && !meme_classe {
            // Alignés : les élèves choisissent l'un des cours.
            return false;
        }
        meme_classe || a.groupe_id.is_some() && a.groupe_id == b.groupe_id || !a.eleves.is_disjoint(&b.eleves)
    };
    let conflit: Vec<Vec<bool>> = (0..e.cours.len())
        .map(|i| {
            (0..e.cours.len())
                .map(|j| i != j && membres[i].iter().any(|&x| membres[j].iter().any(|&y| en_conflit(x, y))))
                .collect()
        })
        .collect();
    let total = e.pieces.len();
    let mut etat = Etat {
        e: &e,
        cours_de: e.pieces.iter().map(|p| index[&p.cours_id]).collect(),
        conflit_public: conflit,
        publics,
        barrettes,
        position: vec![None; total],
        par_jour: Default::default(),
        budget: r.budget,
        mode: r.mode,
    };
    let mut alea = Alea(r.graine);
    let mut fige = vec![false; total];

    // 1. Ce qui ne bouge pas.
    for (i, p) in e.pieces.iter().enumerate() {
        let garde = p.verrouillee || r.mode == Mode::Completer;
        if let (true, Some(a)) = (garde, &p.actuelle) {
            // Même un jour non ouvré (samedi refermé depuis) : un verrou ne bouge jamais.
            if (1..=7).contains(&a.jour) {
                etat.poser(i, a.clone());
                fige[i] = true;
            }
        }
    }
    // 2. En réparation, ce qui reste valable garde sa place (déplaçable seulement pour faire de la place).
    if r.mode == Mode::Reparer {
        for (i, p) in e.pieces.iter().enumerate() {
            let Some(a) = &p.actuelle else { continue };
            if etat.position[i].is_some() || !e.jours.contains(&a.jour) || !etat.case_ouverte(i, a.jour, a.debut) {
                continue;
            }
            if !etat.gene(i, a.jour, a.debut).is_empty() {
                continue;
            }
            if let Some(lieux) = etat.salle_libre(i, a.jour, a.debut, &[]) {
                etat.poser(i, Position { jour: a.jour, debut: a.debut, lieux });
            }
        }
    }
    // 3. Le reste, du plus contraint au moins contraint.
    let mut ordre: Vec<(usize, i64, i64, u64, usize)> = (0..total)
        .filter(|&i| etat.position[i].is_none())
        .map(|i| {
            let cases = e
                .jours
                .iter()
                .flat_map(|&j| (0..e.demi_journees.len()).map(move |d| (j, d)))
                .filter(|&(j, d)| etat.case_ouverte(i, j, d))
                .count();
            let degre = (0..total).filter(|&q| q != i && etat.partage_personnes(i, q)).count();
            let salle = if etat.exige_salle(i) { etat.salles_possibles(i).len() } else { usize::MAX };
            (
                cases.min(salle.saturating_mul(cases)),
                -(e.pieces[i].duree as i64),
                -(degre as i64),
                alea.suivant(),
                i,
            )
        })
        .collect();
    ordre.sort_unstable();
    let mut restantes: Vec<usize> = Vec::new();
    for (.., i) in ordre {
        if !etat.inserer(i, 3, &mut fige, &mut alea) {
            restantes.push(i);
        }
    }
    // Les pièces éjectées sans retour possible, et une seconde chance aux autres.
    let mut a_placer: Vec<usize> = (0..total).filter(|&i| etat.position[i].is_none()).collect();
    for _ in 0..3 {
        if a_placer.is_empty() {
            break;
        }
        a_placer.retain(|&i| etat.position[i].is_none() && !etat.inserer(i, 3, &mut fige, &mut alea));
        a_placer = (0..total).filter(|&i| etat.position[i].is_none()).collect();
    }

    // 4. Amélioration : déplacer une pièce libre seulement si cela coûte moins.
    let mobiles: Vec<usize> = (0..total)
        .filter(|&i| !fige[i] && etat.position[i].is_some())
        .filter(|&i| r.mode != Mode::Reparer || e.pieces[i].actuelle.as_ref() != etat.position[i].as_ref())
        .collect();
    let tours = mobiles.len().saturating_mul(12).min(20_000);
    for _ in 0..tours {
        if etat.budget == 0 {
            break;
        }
        let i = mobiles[alea.sous(mobiles.len())];
        let Some(avant) = etat.oter(i) else { continue };
        let cout_avant = etat.cout(i, &avant);
        match etat.meilleure(i, &mut alea) {
            Some((c, pos)) if c < cout_avant => etat.poser(i, pos),
            _ => etat.poser(i, avant),
        }
    }

    // 5. Équité : échanger deux pièces quand cela répartit mieux les vœux non suivis, sans en créer davantage.
    etat.partager_voeux(&mobiles);

    let mut res = Resultat { qualite: etat.qualite(), budget_epuise: etat.budget == 0, ..Default::default() };
    let ejectee = |p: &Piece, pos: &Position| {
        p.actuelle.as_ref().is_some_and(|a| a.jour != pos.jour || a.debut != pos.debut)
    };
    for (i, p) in e.pieces.iter().enumerate() {
        let suite = etat.barrettes.suiveuses.get(&p.id).map(Vec::as_slice).unwrap_or_default();
        let origine = |cours: Uuid| etat.barrettes.membres.get(&cours).and_then(|m| m.first().copied()).unwrap_or(cours);
        match etat.position[i].clone() {
            Some(pos) => {
                // Les salles d'une barrette se répartissent entre ses séances.
                let lot = if suite.is_empty() { None } else { etat.salles_lot(i, pos.jour, pos.debut, &[]) };
                let mut lot = lot.unwrap_or_else(|| vec![pos.lieux.clone()]).into_iter();
                res.deplacees += u32::from(ejectee(p, &pos));
                let tete = barrettes::position_suiveuse(&pos, lot.next().unwrap_or_default());
                res.placements.push((p.id, tete));
                for x in suite {
                    let x_pos = barrettes::position_suiveuse(&pos, lot.next().unwrap_or_default());
                    res.deplacees += u32::from(ejectee(x, &x_pos));
                    res.placements.push((x.id, x_pos));
                }
            }
            None => {
                let raison = etat.raison(i);
                res.non_placees.push(NonPlacee { piece_id: p.id, cours_id: origine(p.cours_id), duree: p.duree, raison: raison.clone() });
                for x in suite {
                    res.non_placees.push(NonPlacee { piece_id: x.id, cours_id: x.cours_id, duree: x.duree, raison: raison.clone() });
                }
            }
        }
    }
    res
}

#[path = "edt_barrettes.rs"]
mod barrettes;

#[cfg(test)]
#[path = "edt_moteur_tests.rs"]
mod tests;
