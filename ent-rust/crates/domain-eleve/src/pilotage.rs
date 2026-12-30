//! Socle 47 (pilotage), lot PI1 : **moteur de diffusion** — les règles pures du secret statistique (`47_PILOTAGE.md` §8.1) : seuil primaire
//! k, seuil du complément, masquage secondaire dans un tableau à totaux, arrondi des taux, période minimale, axes et croisements permis.
//! Aucune base ici : la porte unique du serveur appelle ces fonctions sur les effectifs qu'elle lit. Déterministe (CPI-08).

use std::cmp::Ordering;

/// Seuil standard (indicateurs S0) et seuil des indicateurs sensibles (S1).
pub const K_STANDARD: i64 = 5;
pub const K_SENSIBLE: i64 = 10;
/// En dessous de cet effectif, un taux s'affiche arrondi à l'unité et précédé de « ≈ » (règle 8).
pub const EFFECTIF_TAUX_PRECIS: i64 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sensibilite {
    S0,
    S1,
    /// Réservé au service : le pilotage ne reçoit que le total publié par le service, jamais de cellule.
    S2,
}

impl Sensibilite {
    pub fn depuis(code: &str) -> Option<Self> {
        match code {
            "S0" => Some(Self::S0),
            "S1" => Some(Self::S1),
            "S2" => Some(Self::S2),
            _ => None,
        }
    }
    /// Seuil de la classe de sensibilité (§8.3).
    pub fn k_classe(self) -> i64 {
        match self {
            Self::S0 => K_STANDARD,
            Self::S1 | Self::S2 => K_SENSIBLE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Diffusion {
    Publiable,
    MasquePrimaire,
    MasqueSecondaire,
    /// Dénominateur ou effectif nul : rien à dire (jamais un « 0 % » qui prétendrait mesurer).
    SansObjet,
    /// Données sources incomplètes : la valeur n'est pas affichée comme fiable.
    Incomplet,
}

impl Diffusion {
    pub fn masquee(self) -> bool {
        matches!(self, Self::MasquePrimaire | Self::MasqueSecondaire)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErreurPilotage {
    /// L'établissement veut baisser le seuil sous celui de l'indicateur (S-4700).
    SeuilBaisse,
    SeuilInvalide,
    /// Axe de santé, handicap, religion, origine… : jamais un axe (règle 7).
    AxeInterdit,
    TropDAxes,
    CroisementInterdit,
    /// Le jour n'est permis que pour l'établissement entier.
    PeriodeTropFine,
    /// Indicateur réservé au service (S2) : aucune cellule.
    ReserveAuService,
}

/// Seuil appliqué : le plus haut entre celui de la version de l'indicateur, celui de sa classe de sensibilité et celui que
/// l'établissement a choisi. L'établissement peut monter k, **jamais le baisser** : un choix inférieur au seuil de l'indicateur est refusé.
pub fn k_applique(
    k_defaut: i64,
    sensibilite: Sensibilite,
    k_etablissement: Option<i64>,
) -> Result<i64, ErreurPilotage> {
    if sensibilite == Sensibilite::S2 {
        return Err(ErreurPilotage::ReserveAuService);
    }
    let plancher = k_defaut.max(sensibilite.k_classe());
    match k_etablissement {
        None => Ok(plancher),
        Some(k) if k < K_STANDARD => Err(ErreurPilotage::SeuilInvalide),
        Some(k) if k < plancher => Err(ErreurPilotage::SeuilBaisse),
        Some(k) => Ok(k),
    }
}

/// Règles de la cellule : seuil `k` et, pour les parts sensibles, le contrôle du complément (règle 3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Regles {
    pub k: i64,
    pub complement: bool,
}

/// Une cellule : son effectif de base (les personnes comptées), et celui du complément (les non-concernés) pour une part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cellule {
    pub effectif_base: i64,
    pub effectif_complement: Option<i64>,
    pub incomplet: bool,
}

/// Règle 2 et 3 : seuil primaire, puis seuil du complément. Un effectif nul est « sans objet ».
pub fn diffusion_primaire(c: Cellule, r: Regles) -> Diffusion {
    if c.incomplet {
        return Diffusion::Incomplet;
    }
    if c.effectif_base <= 0 {
        return Diffusion::SansObjet;
    }
    if c.effectif_base < r.k {
        return Diffusion::MasquePrimaire;
    }
    if r.complement && c.effectif_complement.is_some_and(|n| n < r.k) {
        return Diffusion::MasquePrimaire;
    }
    Diffusion::Publiable
}

/// Règle 4 : dans un tableau à **totaux de ligne et de colonne affichés**, une ligne ou une colonne qui n'a qu'une case masquée la laisserait
/// retrouver par soustraction : la plus petite case publiable de la même ligne (ou colonne) est masquée à son tour, jusqu'à stabilité.
/// Algorithme déterministe : plus petit effectif, à égalité le plus petit indice. Renvoie `false` si une ligne ou une colonne ne peut pas
/// être protégée (aucune case publiable à masquer) : l'appelant doit alors masquer le total.
pub fn masquage_secondaire(diffusions: &mut [Vec<Diffusion>], effectifs: &[Vec<i64>]) -> bool {
    let (nl, nc) = (diffusions.len(), diffusions.first().map_or(0, Vec::len));
    let mut protegee = true;
    loop {
        let mut change = false;
        for i in 0..nl {
            let cases: Vec<(usize, usize)> = (0..nc).map(|j| (i, j)).collect();
            change |= proteger(diffusions, effectifs, &cases, &mut protegee);
        }
        for j in 0..nc {
            let cases: Vec<(usize, usize)> = (0..nl).map(|i| (i, j)).collect();
            change |= proteger(diffusions, effectifs, &cases, &mut protegee);
        }
        if !change {
            return protegee;
        }
    }
}

fn proteger(
    d: &mut [Vec<Diffusion>],
    eff: &[Vec<i64>],
    cases: &[(usize, usize)],
    protegee: &mut bool,
) -> bool {
    let masquees = cases.iter().filter(|&&(i, j)| d[i][j].masquee()).count();
    if masquees != 1 {
        return false;
    }
    let cible = cases
        .iter()
        .copied()
        .filter(|&(i, j)| d[i][j] == Diffusion::Publiable)
        .min_by(|&(i1, j1), &(i2, j2)| {
            eff[i1][j1]
                .cmp(&eff[i2][j2])
                .then(Ordering::Equal)
                .then((i1, j1).cmp(&(i2, j2)))
        });
    match cible {
        Some((i, j)) => {
            d[i][j] = Diffusion::MasqueSecondaire;
            true
        }
        None => {
            *protegee = false;
            false
        }
    }
}

/// Un taux prêt à afficher.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TauxAffiche {
    /// Pourcentage en dixièmes (125 = 12,5 %), ou en unités entières × 10 quand `approche` (120 = ≈ 12 %).
    pub dixiemes: i64,
    pub approche: bool,
}

impl TauxAffiche {
    pub fn texte(self) -> String {
        if self.approche {
            format!("≈ {} %", self.dixiemes / 10)
        } else {
            format!("{},{} %", self.dixiemes / 10, self.dixiemes % 10)
        }
    }
}

/// Règle 8 : un taux sur un effectif de base inférieur à 30 est arrondi à l'unité (« ≈ 12 % ») ; sinon une décimale. Calcul en entiers
/// (arrondi à la demi-unité supérieure). `None` si le dénominateur est nul ou si le numérateur dépasse le dénominateur.
pub fn arrondir_taux(
    numerateur: i64,
    denominateur: i64,
    effectif_base: i64,
) -> Option<TauxAffiche> {
    if denominateur <= 0 || numerateur < 0 || numerateur > denominateur {
        return None;
    }
    if effectif_base < EFFECTIF_TAUX_PRECIS {
        let unites = (numerateur * 100 * 2 + denominateur) / (2 * denominateur);
        Some(TauxAffiche {
            dixiemes: unites * 10,
            approche: true,
        })
    } else {
        let dixiemes = (numerateur * 1000 * 2 + denominateur) / (2 * denominateur);
        Some(TauxAffiche {
            dixiemes,
            approche: false,
        })
    }
}

/// Finesse de la période, de la plus fine à la plus large.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Finesse {
    Jour,
    Semaine,
    Mois,
    Periode,
    Annee,
}

impl Finesse {
    pub fn depuis(code: &str) -> Option<Self> {
        match code {
            "jour" => Some(Self::Jour),
            "semaine" => Some(Self::Semaine),
            "mois" => Some(Self::Mois),
            "periode" | "periode_evaluation" | "trimestre" => Some(Self::Periode),
            "annee" => Some(Self::Annee),
            _ => None,
        }
    }
}

/// Règle 6 : jamais plus fin que la période minimale de l'indicateur ; le jour n'existe que pour l'établissement entier ; la semaine est la
/// plus fine pour une classe. Pas d'intervalle libre : la période est choisie dans le calendrier.
pub fn periode_permise(
    demandee: Finesse,
    minimale: Finesse,
    etablissement_entier: bool,
) -> Result<(), ErreurPilotage> {
    if demandee < minimale {
        return Err(ErreurPilotage::PeriodeTropFine);
    }
    if demandee == Finesse::Jour && !etablissement_entier {
        return Err(ErreurPilotage::PeriodeTropFine);
    }
    Ok(())
}

/// Axes interdits partout (règle 7). Un code d'axe du catalogue n'a jamais ces racines ; le contrôle sert de garde si un axe est ajouté.
pub fn axe_interdit_partout(code: &str) -> bool {
    const RACINES: [&str; 12] = [
        "sante",
        "handicap",
        "medical",
        "religion",
        "origine",
        "nationalite",
        "opinion",
        "greve",
        "orientation",
        "pap",
        "pps",
        "ulis",
    ];
    RACINES.iter().any(|r| code.contains(r)) || code.contains("upe2a") || code.contains("segpa")
}

/// Un axe tel que le catalogue le décrit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axe<'a> {
    pub code: &'a str,
    pub interdit_s1: bool,
}

/// Règle 5 : au plus deux axes croisés ; aucun axe interdit ; pour un indicateur sensible, deux axes marqués « interdit S1 » ne se croisent pas
/// (division × sexe) ; les croisements interdits explicitement par la version sont refusés (motif × classe pour la santé).
pub fn croisement_permis(
    sensibilite: Sensibilite,
    axes: &[Axe<'_>],
    interdits: &[(&str, &str)],
) -> Result<(), ErreurPilotage> {
    if sensibilite == Sensibilite::S2 {
        return Err(ErreurPilotage::ReserveAuService);
    }
    if axes.len() > 2 {
        return Err(ErreurPilotage::TropDAxes);
    }
    if axes.iter().any(|a| axe_interdit_partout(a.code)) {
        return Err(ErreurPilotage::AxeInterdit);
    }
    if let [a, b] = axes {
        if sensibilite == Sensibilite::S1 && a.interdit_s1 && b.interdit_s1 {
            return Err(ErreurPilotage::CroisementInterdit);
        }
        if interdits
            .iter()
            .any(|&(x, y)| (x == a.code && y == b.code) || (x == b.code && y == a.code))
        {
            return Err(ErreurPilotage::CroisementInterdit);
        }
    }
    Ok(())
}

/// Profils de tableau de bord (`47_PILOTAGE.md` §10.2). Les familles et les élèves n'ont aucun tableau de pilotage.
pub const PROFILS_TABLEAU: [&str; 8] = [
    "direction",
    "adjoint",
    "cpe",
    "secretariat",
    "gestion",
    "professeur",
    "inclusion",
    "dpo",
];
/// Largeurs permises sur la grille de 12 colonnes.
pub const LARGEURS_TUILE: [i16; 4] = [4, 6, 8, 12];
pub const TUILES_MAX: usize = 20;
pub const EPINGLES_MAX: usize = 12;

pub fn profil_tableau_valide(code: &str) -> bool {
    PROFILS_TABLEAU.contains(&code)
}

/// Profils de tableau qu'une personne peut ouvrir (R-PI : un tableau n'est pas visible hors du profil). La direction voit tous les
/// profils, comme quiconque règle le pilotage (« voir comme », valeurs toujours limitées à ses propres droits) ; les autres voient le
/// leur, plus « dpo » si elles arbitrent les demandes de droits.
pub fn profils_permis(
    role: &str,
    regle_le_pilotage: bool,
    arbitre_droits: bool,
) -> Vec<&'static str> {
    if regle_le_pilotage || matches!(role, "admin" | "direction") {
        return PROFILS_TABLEAU.to_vec();
    }
    let mut v: Vec<&'static str> = match role {
        "cpe" => vec!["cpe"],
        "administratif" => vec!["secretariat"],
        "compta" => vec!["gestion"],
        "prof" => vec!["professeur"],
        "infirmerie" | "psy" => vec!["inclusion"],
        // Sans tableau à eux : celui du secrétariat, si l'établissement leur a donné le droit de lire le pilotage.
        "accueil" | "personnel" => vec!["secretariat"],
        _ => Vec::new(),
    };
    if arbitre_droits {
        v.push("dpo");
    }
    v
}

/// Composition par défaut d'un profil (indicateurs du catalogue V1 déjà semés) : `(code d'indicateur, largeur)`. Un profil dont les
/// indicateurs ne sont pas encore au catalogue reçoit un tableau vide, jamais une tuile à zéro (R-PI26).
pub fn modele_par_defaut(profil: &str) -> Vec<(&'static str, i16)> {
    match profil {
        "direction" => vec![
            ("effectifs.au_jour", 4),
            ("assiduite.taux_absence", 4),
            ("effectifs.prevision_rentree", 4),
            ("inscriptions.entonnoir", 6),
            ("assiduite.eleves_seuil_r131_7", 6),
        ],
        "cpe" => vec![
            ("assiduite.taux_absence", 6),
            ("assiduite.retards", 6),
            ("assiduite.eleves_seuil_r131_7", 4),
            ("assiduite.delai_regularisation", 4),
        ],
        "secretariat" => vec![
            ("effectifs.au_jour", 8),
            ("effectifs.entrees", 4),
            ("effectifs.sorties", 4),
            ("inscriptions.entonnoir", 4),
        ],
        "professeur" => vec![("assiduite.taux_absence", 6)],
        _ => Vec::new(),
    }
}

/// Valide une composition : au plus `TUILES_MAX` tuiles, largeurs de la grille, pas deux fois la même tuile.
pub fn composition_valide(tuiles: &[(String, i16)]) -> bool {
    tuiles.len() <= TUILES_MAX
        && tuiles
            .iter()
            .all(|(c, l)| !c.trim().is_empty() && c.len() <= 80 && LARGEURS_TUILE.contains(l))
        && tuiles
            .iter()
            .enumerate()
            .all(|(i, (c, _))| tuiles.iter().skip(i + 1).all(|(d, _)| d != c))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cel(base: i64, compl: Option<i64>) -> Cellule {
        Cellule {
            effectif_base: base,
            effectif_complement: compl,
            incomplet: false,
        }
    }
    const R5: Regles = Regles {
        k: 5,
        complement: false,
    };

    #[test]
    fn seuil_primaire() {
        assert_eq!(
            diffusion_primaire(cel(4, None), R5),
            Diffusion::MasquePrimaire
        );
        assert_eq!(diffusion_primaire(cel(5, None), R5), Diffusion::Publiable);
        assert_eq!(diffusion_primaire(cel(0, None), R5), Diffusion::SansObjet);
        assert_eq!(
            diffusion_primaire(
                Cellule {
                    incomplet: true,
                    ..cel(50, None)
                },
                R5
            ),
            Diffusion::Incomplet
        );
    }

    #[test]
    fn complement_masque_la_part_qui_revele_les_exceptions() {
        let r = Regles {
            k: 10,
            complement: true,
        };
        // « tous les élèves de la 3C sauf 2 » : 28 concernés, 2 non concernés.
        assert_eq!(
            diffusion_primaire(cel(28, Some(2)), r),
            Diffusion::MasquePrimaire
        );
        assert_eq!(
            diffusion_primaire(cel(18, Some(12)), r),
            Diffusion::Publiable
        );
        // Sans contrôle du complément (indicateur non sensible), la même cellule est publiée.
        assert_eq!(
            diffusion_primaire(
                cel(28, Some(2)),
                Regles {
                    k: 10,
                    complement: false
                }
            ),
            Diffusion::Publiable
        );
    }

    #[test]
    fn l_etablissement_monte_k_et_ne_le_baisse_pas() {
        assert_eq!(k_applique(5, Sensibilite::S0, None), Ok(5));
        assert_eq!(k_applique(5, Sensibilite::S0, Some(8)), Ok(8));
        assert_eq!(
            k_applique(10, Sensibilite::S1, Some(5)),
            Err(ErreurPilotage::SeuilBaisse)
        );
        assert_eq!(k_applique(10, Sensibilite::S1, None), Ok(10));
        assert_eq!(
            k_applique(5, Sensibilite::S0, Some(3)),
            Err(ErreurPilotage::SeuilInvalide)
        );
        assert_eq!(
            k_applique(5, Sensibilite::S2, None),
            Err(ErreurPilotage::ReserveAuService)
        );
        // Un indicateur S0 dont la version exige 7 : on ne descend pas sous 7.
        assert_eq!(
            k_applique(7, Sensibilite::S0, Some(6)),
            Err(ErreurPilotage::SeuilBaisse)
        );
    }

    #[test]
    fn masquage_secondaire_d_une_case_isolee() {
        use Diffusion::*;
        // Une seule case masquée dans la ligne 0 et dans la colonne 1 : le total la révélerait.
        let mut d = vec![
            vec![Publiable, MasquePrimaire, Publiable],
            vec![Publiable, Publiable, Publiable],
        ];
        let e = vec![vec![40, 3, 25], vec![30, 22, 60]];
        assert!(masquage_secondaire(&mut d, &e));
        // Ligne 0 : la plus petite case publiable est (0,2) = 25 (contre (0,0) = 40) ; colonne 1 : la plus petite publiable est (1,1) = 22.
        assert_eq!(d[0][2], MasqueSecondaire);
        assert_eq!(d[1][1], MasqueSecondaire);
        // Chaque ligne et chaque colonne a désormais zéro ou au moins deux cases masquées.
        for (i, ligne) in d.iter().enumerate() {
            let n = ligne.iter().filter(|x| x.masquee()).count();
            assert!(n != 1, "ligne {i}");
        }
        for j in 0..3 {
            let n = d.iter().filter(|r| r[j].masquee()).count();
            assert!(n != 1, "colonne {j}");
        }
    }

    #[test]
    fn masquage_secondaire_stable_et_deterministe() {
        use Diffusion::*;
        let mut a = vec![vec![MasquePrimaire, Publiable], vec![Publiable, Publiable]];
        let mut b = a.clone();
        let e = vec![vec![2, 9], vec![9, 9]];
        let ok = masquage_secondaire(&mut a, &e);
        assert_eq!(ok, masquage_secondaire(&mut b, &e));
        assert_eq!(a, b);
        // Égalité d'effectifs : le plus petit indice l'emporte.
        assert_eq!(a[0][1], MasqueSecondaire);
        assert_eq!(a[1][0], MasqueSecondaire);
        // Tableau sans case masquée : rien ne change.
        let mut c = vec![vec![Publiable; 3]; 2];
        assert!(masquage_secondaire(&mut c, &[vec![9; 3], vec![9; 3]]));
        assert!(c.iter().flatten().all(|x| *x == Publiable));
    }

    #[test]
    fn case_isolee_sans_voisine_publiable_n_est_pas_protegeable() {
        use Diffusion::*;
        // La ligne n'a qu'une case masquée et aucune autre case publiable : le total doit être masqué par l'appelant.
        let mut d = vec![vec![MasquePrimaire, SansObjet]];
        assert!(!masquage_secondaire(&mut d, &[vec![2, 0]]));
    }

    #[test]
    fn taux_arrondis_selon_l_effectif() {
        assert_eq!(
            arrondir_taux(3, 25, 25).unwrap(),
            TauxAffiche {
                dixiemes: 120,
                approche: true
            }
        );
        assert_eq!(arrondir_taux(3, 25, 25).unwrap().texte(), "≈ 12 %");
        assert_eq!(arrondir_taux(1, 8, 8).unwrap().texte(), "≈ 13 %");
        assert_eq!(arrondir_taux(37, 120, 120).unwrap().texte(), "30,8 %");
        assert_eq!(arrondir_taux(0, 0, 0), None);
        assert_eq!(arrondir_taux(5, 4, 4), None);
        assert_eq!(arrondir_taux(30, 30, 30).unwrap().texte(), "100,0 %");
    }

    #[test]
    fn periodes() {
        assert!(periode_permise(Finesse::Jour, Finesse::Jour, true).is_ok());
        assert_eq!(
            periode_permise(Finesse::Jour, Finesse::Jour, false),
            Err(ErreurPilotage::PeriodeTropFine)
        );
        assert_eq!(
            periode_permise(Finesse::Semaine, Finesse::Mois, true),
            Err(ErreurPilotage::PeriodeTropFine)
        );
        assert!(periode_permise(Finesse::Annee, Finesse::Mois, false).is_ok());
        assert_eq!(Finesse::depuis("trimestre"), Some(Finesse::Periode));
        assert_eq!(Finesse::depuis("quinzaine"), None);
    }

    #[test]
    fn axes_et_croisements() {
        let niv = Axe {
            code: "niv",
            interdit_s1: false,
        };
        let div = Axe {
            code: "div",
            interdit_s1: true,
        };
        let sx = Axe {
            code: "sx",
            interdit_s1: true,
        };
        assert!(croisement_permis(Sensibilite::S0, &[niv, div], &[]).is_ok());
        assert!(
            croisement_permis(Sensibilite::S0, &[div, sx], &[]).is_ok(),
            "permis hors indicateur sensible"
        );
        assert_eq!(
            croisement_permis(Sensibilite::S1, &[div, sx], &[]),
            Err(ErreurPilotage::CroisementInterdit)
        );
        assert_eq!(
            croisement_permis(Sensibilite::S0, &[niv, div, sx], &[]),
            Err(ErreurPilotage::TropDAxes)
        );
        assert_eq!(
            croisement_permis(Sensibilite::S0, &[niv, div], &[("div", "niv")]),
            Err(ErreurPilotage::CroisementInterdit)
        );
        assert_eq!(
            croisement_permis(
                Sensibilite::S0,
                &[Axe {
                    code: "handicap",
                    interdit_s1: false
                }],
                &[]
            ),
            Err(ErreurPilotage::AxeInterdit)
        );
        assert_eq!(
            croisement_permis(Sensibilite::S2, &[niv], &[]),
            Err(ErreurPilotage::ReserveAuService)
        );
        assert!(axe_interdit_partout("motif_medical") && !axe_interdit_partout("niv"));
    }

    #[test]
    fn composition_et_modeles_par_defaut() {
        assert!(composition_valide(&[("a".into(), 4), ("b".into(), 12)]));
        assert!(!composition_valide(&[("a".into(), 5)]));
        assert!(!composition_valide(&[("a".into(), 4), ("a".into(), 6)]));
        assert!(!composition_valide(
            &(0..21).map(|i| (format!("c{i}"), 4)).collect::<Vec<_>>()
        ));
        for p in PROFILS_TABLEAU {
            let m: Vec<(String, i16)> = modele_par_defaut(p)
                .into_iter()
                .map(|(c, l)| (c.to_string(), l))
                .collect();
            assert!(composition_valide(&m), "{p}");
        }
        assert!(profil_tableau_valide("cpe") && !profil_tableau_valide("famille"));
        assert_eq!(profils_permis("cpe", false, false), vec!["cpe"]);
        assert_eq!(
            profils_permis("prof", false, true),
            vec!["professeur", "dpo"]
        );
        assert!(profils_permis("parent", false, false).is_empty());
        assert_eq!(
            profils_permis("direction", false, false).len(),
            PROFILS_TABLEAU.len()
        );
        assert_eq!(
            profils_permis("cpe", true, false).len(),
            PROFILS_TABLEAU.len()
        );
    }
}
