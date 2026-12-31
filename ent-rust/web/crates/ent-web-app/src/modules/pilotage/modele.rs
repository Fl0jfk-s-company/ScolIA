//! Logique d'écran pure du pilotage : bornes de période, phrases de valeur, comparaison N-1, regroupement du catalogue. Sans Leptos ni
//! réseau ; testée en natif.

use chrono::{Datelike, NaiveDate};
use ent_types::pilotage::{ComparaisonDto, IndicateurDto, TuileModeleBody, ValeurDto};

/// Natures de période proposées à l'écran (jamais un intervalle libre).
pub const NATURES: [(&str, &str); 3] = [
    ("annee", "Année scolaire"),
    ("mois", "Mois"),
    ("jour", "Jour"),
];

/// Bornes d'une période : l'année scolaire entière, le mois civil entier de `jour`, ou ce seul `jour`.
pub fn bornes_periode(
    nature: &str,
    annee_debut: NaiveDate,
    annee_fin: NaiveDate,
    jour: NaiveDate,
) -> Result<(NaiveDate, NaiveDate), String> {
    match nature {
        "annee" => Ok((annee_debut, annee_fin)),
        "jour" => Ok((jour, jour)),
        "mois" => {
            let debut =
                NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).ok_or("mois invalide")?;
            let (y, m) = if jour.month() == 12 {
                (jour.year() + 1, 1)
            } else {
                (jour.year(), jour.month() + 1)
            };
            let fin = NaiveDate::from_ymd_opt(y, m, 1)
                .and_then(|d| d.pred_opt())
                .ok_or("mois invalide")?;
            Ok((debut, fin))
        }
        _ => Err("nature de période inconnue".into()),
    }
}

/// Le jour choisi appartient-il à l'année scolaire ? (Le serveur revérifie : ceci évite un aller-retour inutile.)
pub fn jour_dans_annee(jour: NaiveDate, debut: NaiveDate, fin: NaiveDate) -> bool {
    jour >= debut && jour <= fin
}

pub fn libelle_diffusion(diffusion: &str) -> &'static str {
    match diffusion {
        "publiable" => "Publié",
        "masque_primaire" => "Masqué : effectif trop faible pour être diffusé",
        "masque_secondaire" => "Masqué : protège une autre cellule masquée",
        "incomplet" => "Source incomplète : valeur non diffusée",
        _ => "Sans objet",
    }
}

fn nombre(x: f64) -> String {
    if (x - x.round()).abs() < 1e-9 {
        format!("{}", x.round() as i64)
    } else {
        format!("{x:.1}").replace('.', ",")
    }
}

/// Valeur affichée d'une cellule : le taux arrondi du serveur, sinon le nombre ; « — » (jamais un zéro) quand elle est masquée.
pub fn phrase_valeur(v: &ValeurDto, unite: &str) -> String {
    if v.diffusion != "publiable" {
        return "—".into();
    }
    if unite == "taux" {
        if let Some(t) = &v.taux {
            return t.clone();
        }
    }
    match v.numerateur {
        Some(n) if unite == "duree" => format!("{} j", nombre(n)),
        Some(n) if unite == "montant" => format!("{} €", nombre(n)),
        Some(n) => nombre(n),
        None => "—".into(),
    }
}

pub fn libelle_cellule(v: &ValeurDto) -> String {
    match (&v.modalite_libelle, v.modalite_id) {
        (Some(l), _) => l.clone(),
        (None, Some(_)) => "Niveau masqué".into(),
        (None, None) => "Établissement".into(),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct LigneComparaison {
    pub libelle: String,
    pub actuelle: String,
    pub precedente: String,
    /// Écart chiffré, seulement quand les deux côtés sont publiés et sont des nombres.
    pub variation: Option<String>,
    /// Pourquoi la valeur actuelle n'est pas affichée (lecteur d'écran), `None` si elle l'est.
    pub raison: Option<&'static str>,
}

/// Longueur d'une barre du graphique, en pourcentage de la plus grande ; une cellule masquée n'a pas de barre.
pub fn longueurs_barres(valeurs: &[Option<f64>]) -> Vec<u32> {
    let max = valeurs.iter().flatten().copied().fold(0.0_f64, f64::max);
    valeurs
        .iter()
        .map(|v| match v {
            Some(v) if max > 0.0 && *v > 0.0 => {
                ((v / max) * 100.0).round().clamp(1.0, 100.0) as u32
            }
            _ => 0,
        })
        .collect()
}

/// La grandeur tracée : la part pour un taux, le compte sinon ; rien pour une cellule non publiable.
pub fn grandeur(v: &ValeurDto, unite: &str) -> Option<f64> {
    if v.diffusion != "publiable" {
        return None;
    }
    match (unite, v.numerateur, v.denominateur) {
        ("taux", Some(n), Some(d)) if d > 0.0 => Some(n / d),
        ("taux", _, _) => None,
        (_, n, _) => n,
    }
}

/// Une ligne par cellule de la période actuelle, rapprochée de l'équivalente de l'an dernier par modalité.
pub fn lignes_comparaison(c: &ComparaisonDto, unite: &str) -> Vec<LigneComparaison> {
    c.actuelle
        .iter()
        .map(|a| {
            let p = c.precedente.iter().find(|p| p.modalite_id == a.modalite_id);
            let repris = c
                .externe
                .iter()
                .find(|x| x.modalite_id == a.modalite_id)
                .filter(|_| c.periode_precedente_id.is_none());
            let variation = match (p, a.diffusion.as_str(), a.numerateur) {
                (Some(p), "publiable", Some(x))
                    if p.diffusion == "publiable" && unite != "taux" =>
                {
                    p.numerateur.map(|y| {
                        let d = x - y;
                        if d.abs() < 1e-9 {
                            "stable".to_string()
                        } else if d > 0.0 {
                            format!("+{}", nombre(d))
                        } else {
                            format!("−{}", nombre(-d))
                        }
                    })
                }
                _ => repris.and_then(|r| match (a.diffusion.as_str(), a.numerateur) {
                    ("publiable", Some(x)) if unite != "taux" => {
                        let d = x - r.valeur;
                        Some(if d.abs() < 1e-9 {
                            "stable".to_string()
                        } else if d > 0.0 {
                            format!("+{}", nombre(d))
                        } else {
                            format!("−{}", nombre(-d))
                        })
                    }
                    _ => None,
                }),
            };
            LigneComparaison {
                libelle: libelle_cellule(a),
                actuelle: phrase_valeur(a, unite),
                precedente: match (c.periode_precedente_id, p) {
                    (None, _) => match repris {
                        Some(r) => format!("{} (source externe)", nombre(r.valeur)),
                        None => "Non calculée".into(),
                    },
                    (Some(_), None) => "—".into(),
                    (Some(_), Some(p)) => phrase_valeur(p, unite),
                },
                variation,
                raison: (a.diffusion != "publiable").then(|| libelle_diffusion(&a.diffusion)),
            }
        })
        .collect()
}

pub const PROFILS: [(&str, &str); 8] = [
    ("direction", "Direction"),
    ("adjoint", "Adjoint"),
    ("cpe", "Vie scolaire"),
    ("secretariat", "Secrétariat"),
    ("gestion", "Gestion"),
    ("inclusion", "Inclusion"),
    ("professeur", "Professeur"),
    ("dpo", "Protection des données"),
];

/// Largeurs de tuile admises par le serveur (grille de 12 colonnes).
pub const LARGEURS: [(&str, &str); 4] = [
    ("4", "Un tiers"),
    ("6", "La moitié"),
    ("8", "Deux tiers"),
    ("12", "Toute la largeur"),
];

const TUILES_MAX: usize = 20;

/// Ce que l'écran de composition sait d'un indicateur.
pub struct ChoixTuile {
    pub code: String,
    pub retenu: bool,
    pub largeur: String,
}

/// Composition à envoyer : les tuiles déjà là gardent leur place, les nouvelles se rangent à la suite.
pub fn composer_modele(
    existant: &[TuileModeleBody],
    choix: &[ChoixTuile],
) -> Result<Vec<TuileModeleBody>, String> {
    let tuile = |c: &ChoixTuile| TuileModeleBody {
        code: c.code.clone(),
        largeur: c.largeur.parse().unwrap_or(4),
    };
    let mut sortie: Vec<TuileModeleBody> = existant
        .iter()
        .filter_map(|t| choix.iter().find(|c| c.retenu && c.code == t.code))
        .map(tuile)
        .collect();
    for c in choix.iter().filter(|c| c.retenu) {
        if !sortie.iter().any(|t| t.code == c.code) {
            sortie.push(tuile(c));
        }
    }
    if sortie.len() > TUILES_MAX {
        return Err(format!("Un tableau compte au plus {TUILES_MAX} tuiles."));
    }
    Ok(sortie)
}

/// Seuil saisi : vide ou égal au départ, on suit la valeur de départ ; plus haut, on le relève ; plus bas, refusé.
pub fn lire_seuil(saisie: &str, k_defaut: i64) -> Result<Option<i64>, String> {
    let s = saisie.trim();
    if s.is_empty() {
        return Ok(None);
    }
    let k: i64 = s
        .parse()
        .map_err(|_| "Le seuil est un nombre entier.".to_string())?;
    if k < k_defaut {
        Err(format!("Le seuil ne descend pas sous {k_defaut}."))
    } else if k > 1000 {
        Err("Le seuil ne dépasse pas 1000.".to_string())
    } else {
        Ok((k > k_defaut).then_some(k))
    }
}

/// Page où agir sur un indicateur, quand il en existe une.
pub fn page_du_domaine(code: &str) -> Option<&'static str> {
    use crate::noyau::navigation as n;
    match code.split('.').next().unwrap_or_default() {
        "effectifs" => Some(n::ELEVES),
        "assiduite" => Some(n::VIE_SCOLAIRE),
        "inscriptions" => Some(n::INSCRIPTIONS),
        "finances" => Some(n::COMPTABILITE),
        _ => None,
    }
}

/// Libellé du domaine dans le catalogue.
pub fn libelle_domaine(code: &str) -> &'static str {
    match code {
        "effectifs" => "Effectifs",
        "structure" => "Structure",
        "assiduite" => "Assiduité",
        "inscriptions" => "Inscriptions",
        "finances" => "Finances",
        "resultats" => "Résultats",
        "pedagogie" => "Pédagogie",
        "sante" => "Santé",
        "communication" => "Communication",
        "discipline" => "Discipline",
        "services" => "Services",
        "personnels" => "Personnels",
        _ => "Autres",
    }
}

/// Indicateurs regroupés par domaine (ordre alphabétique du libellé), seuls ceux dont un port existe sont proposés au calcul.
pub fn groupes_catalogue(catalogue: &[IndicateurDto]) -> Vec<(&'static str, Vec<IndicateurDto>)> {
    let mut groupes: Vec<(&'static str, Vec<IndicateurDto>)> = Vec::new();
    for i in catalogue {
        let nom = libelle_domaine(&i.domaine);
        match groupes.iter_mut().find(|(n, _)| *n == nom) {
            Some((_, l)) => l.push(i.clone()),
            None => groupes.push((nom, vec![i.clone()])),
        }
    }
    groupes.sort_by(|a, b| a.0.cmp(b.0));
    for (_, l) in &mut groupes {
        l.sort_by(|a, b| a.code.cmp(&b.code));
    }
    groupes
}

/// Indicateurs que les ports du serveur savent calculer aujourd'hui (liste du serveur, `ent-db::pilotage_pi4`).
pub const CALCULES: [&str; 27] = [
    "effectifs.au_jour",
    "effectifs.moyen",
    "effectifs.majeurs",
    "effectifs.nouveaux",
    "effectifs.redoublants",
    "effectifs.entrees",
    "effectifs.sorties",
    "structure.divisions",
    "assiduite.taux_absenteisme_depp",
    "assiduite.eleves_seuil_r131_7",
    "inscriptions.entonnoir",
    "inscriptions.desistements",
    "inscriptions.reinscription_taux",
    "resultats.mentions_conseil",
    "resultats.non_notes",
    "finances.facture",
    "finances.encaisse",
    "finances.recouvrement",
    "finances.impayes_anciennete",
    "discipline.punitions",
    "discipline.sanctions",
    "discipline.incidents",
    "services.sorties_nombre",
    "services.sorties_participation",
    "services.internat_occupation",
    "communication.lecture_informations",
    "personnels.effectifs",
];

/// Libellé du catalogue tel qu'il se lit à l'écran : sans les marques de mise en forme ni les codes internes de réglage.
pub fn libelle_affiche(libelle: &str) -> String {
    libelle
        .replace("**", "")
        .replace(", réglable S-4704", ", réglable")
}

pub fn est_calcule(code: &str) -> bool {
    CALCULES.contains(&code)
}

pub fn unite_de<'a>(catalogue: &'a [IndicateurDto], code: &str) -> &'a str {
    catalogue
        .iter()
        .find(|i| i.code == code)
        .map(|i| i.unite.as_str())
        .unwrap_or("effectif")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_barres_suivent_la_plus_grande_et_ignorent_les_masquees() {
        assert_eq!(
            longueurs_barres(&[Some(50.0), None, Some(200.0), Some(0.0)]),
            vec![25, 0, 100, 0]
        );
        assert_eq!(longueurs_barres(&[None, Some(0.0)]), vec![0, 0]);
    }
    use chrono::{DateTime, Utc};
    use uuid::Uuid;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    fn valeur(m: Option<u128>, diff: &str, n: Option<f64>, taux: Option<&str>) -> ValeurDto {
        ValeurDto {
            modalite_id: m.map(Uuid::from_u128),
            modalite_libelle: m.map(|x| format!("Niveau {x}")),
            diffusion: diff.into(),
            numerateur: n,
            denominateur: None,
            effectif_base: n.map(|x| x as i64),
            taux: taux.map(String::from),
            fiabilite_pct: None,
            calcule_le: DateTime::<Utc>::from_timestamp(0, 0).unwrap(),
        }
    }

    #[test]
    fn bornes_du_mois_et_de_decembre() {
        let (a, f) = (d(2026, 9, 1), d(2027, 8, 31));
        assert_eq!(
            bornes_periode("mois", a, f, d(2027, 2, 10)).unwrap(),
            (d(2027, 2, 1), d(2027, 2, 28))
        );
        assert_eq!(
            bornes_periode("mois", a, f, d(2026, 12, 18)).unwrap(),
            (d(2026, 12, 1), d(2026, 12, 31))
        );
        assert_eq!(
            bornes_periode("annee", a, f, d(2027, 2, 10)).unwrap(),
            (a, f)
        );
        assert_eq!(
            bornes_periode("jour", a, f, d(2027, 2, 10)).unwrap(),
            (d(2027, 2, 10), d(2027, 2, 10))
        );
        assert!(bornes_periode("semaine_libre", a, f, d(2027, 2, 10)).is_err());
    }

    #[test]
    fn une_cellule_masquee_n_affiche_jamais_un_nombre() {
        let v = valeur(Some(1), "masque_primaire", Some(3.0), None);
        assert_eq!(phrase_valeur(&v, "effectif"), "—");
        let v = valeur(Some(1), "publiable", Some(12.0), None);
        assert_eq!(phrase_valeur(&v, "effectif"), "12");
        let v = valeur(None, "publiable", Some(12.5), Some("≈ 12 %"));
        assert_eq!(phrase_valeur(&v, "taux"), "≈ 12 %");
        assert_eq!(phrase_valeur(&v, "moyenne"), "12,5");
        assert_eq!(
            phrase_valeur(&valeur(None, "publiable", Some(4.0), None), "duree"),
            "4 j"
        );
    }

    #[test]
    fn comparaison_rapproche_par_modalite_et_ne_chiffre_que_du_publie() {
        let c = ComparaisonDto {
            code: "effectifs.au_jour".into(),
            periode_id: Uuid::nil(),
            actuelle: vec![
                valeur(None, "publiable", Some(120.0), None),
                valeur(Some(1), "publiable", Some(30.0), None),
                valeur(Some(2), "masque_primaire", None, None),
            ],
            externe: vec![],
            mention: None,
            periode_precedente_id: Some(Uuid::from_u128(9)),
            precedente: vec![
                valeur(None, "publiable", Some(110.0), None),
                valeur(Some(1), "publiable", Some(30.0), None),
                valeur(Some(2), "publiable", Some(8.0), None),
            ],
        };
        let l = lignes_comparaison(&c, "effectif");
        assert_eq!(l[0].variation.as_deref(), Some("+10"));
        assert_eq!(l[1].variation.as_deref(), Some("stable"));
        assert_eq!(l[2].actuelle, "—");
        assert_eq!(
            l[2].raison,
            Some("Masqué : effectif trop faible pour être diffusé")
        );
        assert_eq!(l[0].raison, None);
        assert_eq!(
            l[2].variation, None,
            "aucun écart pour une cellule masquée : il révélerait le chiffre"
        );
        let sans = ComparaisonDto {
            periode_precedente_id: None,
            precedente: vec![],
            ..c
        };
        assert!(lignes_comparaison(&sans, "effectif")
            .iter()
            .all(|x| x.precedente == "Non calculée" && x.variation.is_none()));
        // Chiffres repris de l'ancien logiciel : montrés comme tels, écart calculé pour un effectif publié.
        let repris = ComparaisonDto {
            externe: vec![ent_types::pilotage::ValeurExterneDto {
                modalite_id: None,
                cellule: "Établissement".into(),
                valeur: 100.0,
                source: "charlemagne".into(),
            }],
            ..sans
        };
        let l = lignes_comparaison(&repris, "effectif");
        assert_eq!(
            (l[0].precedente.as_str(), l[0].variation.as_deref()),
            ("100 (source externe)", Some("+20"))
        );
        assert_eq!(l[1].precedente, "Non calculée");
    }

    #[test]
    fn le_catalogue_se_regroupe_par_domaine() {
        let i = |code: &str, dom: &str| IndicateurDto {
            code: code.into(),
            domaine: dom.into(),
            libelle: code.into(),
            sensibilite: "S0".into(),
            unite: "effectif".into(),
            periode_min: "mois".into(),
            k: 5,
            complement: false,
            axes: vec![],
        };
        let g = groupes_catalogue(&[
            i("b.x", "effectifs"),
            i("a.y", "assiduite"),
            i("a.z", "effectifs"),
        ]);
        assert_eq!(
            g.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            vec!["Assiduité", "Effectifs"]
        );
        assert_eq!(
            g[1].1.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(),
            vec!["a.z", "b.x"]
        );
        assert!(
            est_calcule("effectifs.au_jour")
                && est_calcule("finances.facture")
                && !est_calcule("resultats.moyennes")
        );
    }

    #[test]
    fn le_libelle_se_lit_sans_balise_ni_code_interne() {
        assert_eq!(
            libelle_affiche("élèves (définition d'usage, réglable S-4704) — **compte**, pas liste"),
            "élèves (définition d'usage, réglable) — compte, pas liste"
        );
    }
}

#[cfg(test)]
mod tests_reglages {
    use super::*;

    fn choix(code: &str, retenu: bool, largeur: &str) -> ChoixTuile {
        ChoixTuile {
            code: code.into(),
            retenu,
            largeur: largeur.into(),
        }
    }

    #[test]
    fn la_composition_garde_l_ordre_et_range_les_nouvelles_a_la_suite() {
        let avant = vec![TuileModeleBody {
            code: "b".into(),
            largeur: 4,
        }];
        let t = composer_modele(&avant, &[choix("a", true, "6"), choix("b", true, "8")]).unwrap();
        let codes: Vec<_> = t.iter().map(|t| (t.code.as_str(), t.largeur)).collect();
        assert_eq!(codes, [("b", 8), ("a", 6)]);
        assert!(composer_modele(&avant, &[choix("b", false, "4")])
            .unwrap()
            .is_empty());
        let trop: Vec<_> = (0..21).map(|i| choix(&i.to_string(), true, "4")).collect();
        assert!(composer_modele(&[], &trop).is_err());
    }

    #[test]
    fn le_seuil_ne_descend_jamais_sous_le_depart() {
        assert_eq!(lire_seuil("", 5), Ok(None));
        assert_eq!(lire_seuil("5", 5), Ok(None));
        assert_eq!(lire_seuil(" 12 ", 5), Ok(Some(12)));
        assert!(lire_seuil("4", 5).is_err());
        assert!(lire_seuil("dix", 5).is_err());
    }
}
