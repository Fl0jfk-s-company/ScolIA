//! Rapprochement d'un enregistrement entrant avec une entité locale (§6.5, R-X7) — logique pure.
//!
//! Ordre : (1) correspondance mémorisée ; (2) identifiant externe confirmé, dans l'établissement
//! seulement (D-013) ; (3) candidats par identité, **jamais appliqués seuls** ; (4) nouvel
//! enregistrement. Un foyer n'est jamais rapproché par libellé ou adresse. Une collision
//! d'identifiant (même identifiant, plusieurs entités) n'est pas résolue par le moteur.
//!
//! Les accès aux données passent par le trait [`Domaine`] (ports des socles 2, 4, 5, 6) :
//! ce module ne connaît ni la base ni les tables des autres domaines (D-026).

use std::collections::HashMap;
use uuid::Uuid;

/// Types d'entités dont le rapprochement est connu du moteur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TypeEntite {
    Eleve,
    Personne,
    Foyer,
    Agent,
    Division,
    Groupe,
    Service,
    Matiere,
}

impl TypeEntite {
    /// Entité qui change d'une année à l'autre : la correspondance porte l'année, pour qu'un
    /// code de division réattribué ne pointe pas vers l'ancienne classe.
    pub fn annuelle(self) -> bool {
        matches!(self, Self::Division | Self::Groupe | Self::Service)
    }

    /// Le rapprochement par identité (nom, naissance…) a un sens pour ce type.
    /// Jamais pour un foyer : un foyer ne se reconnaît ni par libellé ni par adresse.
    pub fn rapprochable_par_identite(self) -> bool {
        matches!(self, Self::Eleve | Self::Personne | Self::Agent)
    }
}

/// Clé d'une correspondance mémorisée (la famille est celle du connecteur : siecle, sts, aaf…).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CleCorrespondance {
    pub famille: String,
    pub type_entite: TypeEntite,
    pub cle_source: String,
    /// Millésime pour une entité annuelle, `None` sinon.
    pub annee: Option<i32>,
}

impl CleCorrespondance {
    pub fn nouvelle(famille: &str, t: TypeEntite, cle_source: &str, annee: i32) -> Self {
        Self {
            famille: famille.to_string(),
            type_entite: t,
            cle_source: cle_source.to_string(),
            annee: t.annuelle().then_some(annee),
        }
    }
}

/// Nature d'une correspondance confirmée par un humain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nature {
    /// « C'est la même entité. »
    Meme(Uuid),
    /// « Ce n'est pas elle » : ne plus proposer cette entité pour cette clé source.
    Distinct(Uuid),
}

/// Mémoire des correspondances confirmées (lecture seule ici).
#[derive(Debug, Clone, Default)]
pub struct Memoire {
    lignes: HashMap<CleCorrespondance, Vec<Nature>>,
}

impl Memoire {
    pub fn ajouter(&mut self, cle: CleCorrespondance, n: Nature) {
        self.lignes.entry(cle).or_default().push(n);
    }

    fn meme(&self, cle: &CleCorrespondance) -> Vec<Uuid> {
        self.lignes
            .get(cle)
            .map(|v| {
                v.iter()
                    .filter_map(|n| {
                        if let Nature::Meme(id) = n {
                            Some(*id)
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn distincts(&self, cle: &CleCorrespondance) -> Vec<Uuid> {
        self.lignes
            .get(cle)
            .map(|v| {
                v.iter()
                    .filter_map(|n| {
                        if let Nature::Distinct(id) = n {
                            Some(*id)
                        } else {
                            None
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Identité minimale d'un enregistrement entrant, pour la recherche de candidats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identite {
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<chrono::NaiveDate>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Candidat {
    pub entite_id: Uuid,
    /// 0 à 100.
    pub score: u8,
    /// Raisons lisibles (« même date de naissance », « prénom proche »…), sans valeur personnelle.
    pub raisons: Vec<String>,
}

/// Ports du domaine propriétaire. L'implémentation lit dans l'établissement seulement.
pub trait Domaine {
    /// Entités portant cet identifiant externe **confirmé** (INE, identifiant SIECLE, STS…).
    fn par_identifiant(&self, t: TypeEntite, systeme: &str, valeur: &str) -> Vec<Uuid>;
    /// Candidats par identité (jamais appliqués seuls).
    fn candidats(&self, t: TypeEntite, id: &Identite) -> Vec<Candidat>;
}

/// Un enregistrement entrant, réduit à ce que le rapprochement lit.
#[derive(Debug, Clone)]
pub struct Entrant {
    pub ordre: i32,
    pub cle: CleCorrespondance,
    /// Identifiants externes portés par l'enregistrement : (système, valeur).
    pub identifiants: Vec<(String, String)>,
    pub identite: Option<Identite>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Rapprochement {
    /// Correspondance déjà confirmée une fois.
    Memorise(Uuid),
    /// Un identifiant confirmé désigne une seule entité (à mémoriser).
    Identifiant { entite_id: Uuid, systeme: String },
    /// Plusieurs entités pour un même identifiant, ou mémoire contradictoire : **non résolu**,
    /// devient une alerte de qualité du domaine (`conteste`).
    Collision(Vec<Uuid>),
    /// Candidats par identité : à proposer (« même élève ? »), jamais appliqués automatiquement.
    Candidats(Vec<Candidat>),
    /// Aucune piste : proposition de création.
    Nouveau,
}

/// Rapproche un enregistrement (R-X7).
pub fn rapprocher(e: &Entrant, memoire: &Memoire, domaine: &dyn Domaine) -> Rapprochement {
    // 1. Mémoire.
    let memes = dedup(memoire.meme(&e.cle));
    // Mémoire contradictoire : la même entité confirmée « même » et « distincte » → non résolu.
    if memes.iter().any(|m| memoire.distincts(&e.cle).contains(m)) {
        return Rapprochement::Collision(memes);
    }
    match memes.len() {
        1 => return Rapprochement::Memorise(memes[0]),
        n if n > 1 => return Rapprochement::Collision(memes),
        _ => {}
    }
    let distincts = memoire.distincts(&e.cle);

    // 2. Identifiants externes confirmés.
    let mut trouves: Vec<(Uuid, String)> = Vec::new();
    for (sys, val) in &e.identifiants {
        for id in domaine.par_identifiant(e.cle.type_entite, sys, val) {
            if !trouves.iter().any(|(i, _)| *i == id) {
                trouves.push((id, sys.clone()));
            }
        }
    }
    match trouves.len() {
        1 => {
            let (entite_id, systeme) = trouves.remove(0);
            if distincts.contains(&entite_id) {
                // Un humain a dit « pas elle » : on ne la repropose pas, on le signale.
                return Rapprochement::Collision(vec![entite_id]);
            }
            return Rapprochement::Identifiant { entite_id, systeme };
        }
        n if n > 1 => {
            return Rapprochement::Collision(trouves.into_iter().map(|(i, _)| i).collect())
        }
        _ => {}
    }

    // 3. Identité : jamais pour un foyer.
    if e.cle.type_entite.rapprochable_par_identite() {
        if let Some(id) = &e.identite {
            let mut c: Vec<Candidat> = domaine
                .candidats(e.cle.type_entite, id)
                .into_iter()
                .filter(|c| !distincts.contains(&c.entite_id))
                .collect();
            c.sort_by(|a, b| b.score.cmp(&a.score).then(a.entite_id.cmp(&b.entite_id)));
            if !c.is_empty() {
                return Rapprochement::Candidats(c);
            }
        }
    }

    // 4. Nouveau.
    Rapprochement::Nouveau
}

fn dedup(mut v: Vec<Uuid>) -> Vec<Uuid> {
    v.sort();
    v.dedup();
    v
}

/// Dédoublonnage dans le lot : deux enregistrements de même type et de même clé source sont
/// fusionnés **avant** le calcul des différences. Renvoie les ordres conservés et les doublons
/// `(ordre_doublon, ordre_conserve)`. Le premier rencontré est conservé.
pub fn dedoublonner_lot(entrants: &[Entrant]) -> (Vec<i32>, Vec<(i32, i32)>) {
    let mut vus: HashMap<&CleCorrespondance, i32> = HashMap::new();
    let (mut gardes, mut doublons) = (Vec::new(), Vec::new());
    for e in entrants {
        match vus.get(&e.cle) {
            Some(&premier) => doublons.push((e.ordre, premier)),
            None => {
                vus.insert(&e.cle, e.ordre);
                gardes.push(e.ordre);
            }
        }
    }
    (gardes, doublons)
}

/// Deux enregistrements **distincts** du même lot qui visent la même entité (après rapprochement)
/// doivent être fusionnés avant les différences : renvoie les groupes de plus d'un ordre.
pub fn viser_la_meme_entite(resultats: &[(i32, &Rapprochement)]) -> Vec<(Uuid, Vec<i32>)> {
    let mut par_entite: HashMap<Uuid, Vec<i32>> = HashMap::new();
    for (ordre, r) in resultats {
        let id = match r {
            Rapprochement::Memorise(id) => Some(*id),
            Rapprochement::Identifiant { entite_id, .. } => Some(*entite_id),
            _ => None,
        };
        if let Some(id) = id {
            par_entite.entry(id).or_default().push(*ordre);
        }
    }
    let mut groupes: Vec<_> = par_entite
        .into_iter()
        .filter(|(_, v)| v.len() > 1)
        .collect();
    groupes.sort_by_key(|(id, _)| *id);
    groupes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Faux {
        ids: Vec<(String, String, Uuid)>,
        cands: Vec<Candidat>,
    }

    impl Domaine for Faux {
        fn par_identifiant(&self, _: TypeEntite, s: &str, v: &str) -> Vec<Uuid> {
            self.ids
                .iter()
                .filter(|(a, b, _)| a == s && b == v)
                .map(|(_, _, i)| *i)
                .collect()
        }
        fn candidats(&self, _: TypeEntite, _: &Identite) -> Vec<Candidat> {
            self.cands.clone()
        }
    }

    fn u(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn entrant(t: TypeEntite, cle: &str) -> Entrant {
        Entrant {
            ordre: 1,
            cle: CleCorrespondance::nouvelle("siecle", t, cle, 2026),
            identifiants: vec![("INE".into(), "123".into())],
            identite: Some(Identite {
                nom: "Durand".into(),
                prenom: "Léa".into(),
                date_naissance: None,
            }),
        }
    }

    fn cand(n: u128, score: u8) -> Candidat {
        Candidat {
            entite_id: u(n),
            score,
            raisons: vec!["même date de naissance".into()],
        }
    }

    #[test]
    fn la_memoire_passe_avant_l_identifiant() {
        let e = entrant(TypeEntite::Eleve, "E1");
        let mut m = Memoire::default();
        m.ajouter(e.cle.clone(), Nature::Meme(u(1)));
        let d = Faux {
            ids: vec![("INE".into(), "123".into(), u(2))],
            ..Default::default()
        };
        assert_eq!(rapprocher(&e, &m, &d), Rapprochement::Memorise(u(1)));
    }

    #[test]
    fn identifiant_unique_puis_collision() {
        let e = entrant(TypeEntite::Eleve, "E1");
        let d = Faux {
            ids: vec![("INE".into(), "123".into(), u(2))],
            ..Default::default()
        };
        assert_eq!(
            rapprocher(&e, &Memoire::default(), &d),
            Rapprochement::Identifiant {
                entite_id: u(2),
                systeme: "INE".into()
            }
        );
        let d = Faux {
            ids: vec![
                ("INE".into(), "123".into(), u(2)),
                ("INE".into(), "123".into(), u(3)),
            ],
            ..Default::default()
        };
        assert_eq!(
            rapprocher(&e, &Memoire::default(), &d),
            Rapprochement::Collision(vec![u(2), u(3)])
        );
    }

    #[test]
    fn identite_donne_des_candidats_tries_jamais_une_application() {
        let mut e = entrant(TypeEntite::Eleve, "E1");
        e.identifiants.clear();
        let d = Faux {
            cands: vec![cand(5, 60), cand(4, 90)],
            ..Default::default()
        };
        match rapprocher(&e, &Memoire::default(), &d) {
            Rapprochement::Candidats(c) => assert_eq!(
                c.iter().map(|x| x.entite_id).collect::<Vec<_>>(),
                [u(4), u(5)]
            ),
            r => panic!("{r:?}"),
        }
    }

    #[test]
    fn un_foyer_n_est_jamais_rapproche_par_identite() {
        let mut e = entrant(TypeEntite::Foyer, "F1");
        e.identifiants.clear();
        let d = Faux {
            cands: vec![cand(5, 99)],
            ..Default::default()
        };
        assert_eq!(
            rapprocher(&e, &Memoire::default(), &d),
            Rapprochement::Nouveau
        );
    }

    #[test]
    fn un_candidat_refuse_une_fois_n_est_plus_propose() {
        let mut e = entrant(TypeEntite::Personne, "P1");
        e.identifiants.clear();
        let mut m = Memoire::default();
        m.ajouter(e.cle.clone(), Nature::Distinct(u(4)));
        let d = Faux {
            cands: vec![cand(4, 90)],
            ..Default::default()
        };
        assert_eq!(rapprocher(&e, &m, &d), Rapprochement::Nouveau);
    }

    #[test]
    fn identifiant_designant_une_entite_refusee_est_signale() {
        let e = entrant(TypeEntite::Eleve, "E1");
        let mut m = Memoire::default();
        m.ajouter(e.cle.clone(), Nature::Distinct(u(2)));
        let d = Faux {
            ids: vec![("INE".into(), "123".into(), u(2))],
            ..Default::default()
        };
        assert_eq!(rapprocher(&e, &m, &d), Rapprochement::Collision(vec![u(2)]));
    }

    #[test]
    fn memoire_contradictoire_est_signalee() {
        let e = entrant(TypeEntite::Eleve, "E1");
        let mut m = Memoire::default();
        m.ajouter(e.cle.clone(), Nature::Meme(u(1)));
        m.ajouter(e.cle.clone(), Nature::Distinct(u(1)));
        assert_eq!(
            rapprocher(&e, &m, &Faux::default()),
            Rapprochement::Collision(vec![u(1)])
        );
    }

    #[test]
    fn la_correspondance_d_une_division_porte_l_annee() {
        let a = CleCorrespondance::nouvelle("sts", TypeEntite::Division, "3A", 2025);
        let b = CleCorrespondance::nouvelle("sts", TypeEntite::Division, "3A", 2026);
        assert_ne!(a, b);
        let c = CleCorrespondance::nouvelle("siecle", TypeEntite::Eleve, "E1", 2025);
        let d = CleCorrespondance::nouvelle("siecle", TypeEntite::Eleve, "E1", 2026);
        assert_eq!(c, d);
    }

    #[test]
    fn dedoublonnage_dans_le_lot_garde_le_premier() {
        let mut a = entrant(TypeEntite::Eleve, "E1");
        let mut b = entrant(TypeEntite::Eleve, "E1");
        let mut c = entrant(TypeEntite::Eleve, "E2");
        a.ordre = 1;
        b.ordre = 2;
        c.ordre = 3;
        let (gardes, doublons) = dedoublonner_lot(&[a, b, c]);
        assert_eq!(gardes, [1, 3]);
        assert_eq!(doublons, [(2, 1)]);
    }

    #[test]
    fn deux_enregistrements_vers_la_meme_entite_sont_groupes() {
        let r1 = Rapprochement::Memorise(u(1));
        let r2 = Rapprochement::Identifiant {
            entite_id: u(1),
            systeme: "INE".into(),
        };
        let r3 = Rapprochement::Nouveau;
        let g = viser_la_meme_entite(&[(1, &r1), (2, &r2), (3, &r3)]);
        assert_eq!(g, vec![(u(1), vec![1, 2])]);
    }
}
