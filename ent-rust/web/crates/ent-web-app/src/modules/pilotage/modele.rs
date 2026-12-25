//! Logique d'écran pure du pilotage : bornes de période, phrases de valeur, comparaison N-1, regroupement du catalogue. Sans Leptos ni
//! réseau ; testée en natif.

use chrono::{Datelike, NaiveDate};
use ent_types::pilotage::{ComparaisonDto, IndicateurDto, ValeurDto};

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

/// Une ligne par cellule de la période actuelle, rapprochée de l'équivalente de l'an dernier par modalité.
pub fn lignes_comparaison(c: &ComparaisonDto, unite: &str) -> Vec<LigneComparaison> {
    c.actuelle
        .iter()
        .map(|a| {
            let p = c.precedente.iter().find(|p| p.modalite_id == a.modalite_id);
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
                _ => None,
            };
            LigneComparaison {
                libelle: libelle_cellule(a),
                actuelle: phrase_valeur(a, unite),
                precedente: match (c.periode_precedente_id, p) {
                    (None, _) => "Non calculée".into(),
                    (Some(_), None) => "—".into(),
                    (Some(_), Some(p)) => phrase_valeur(p, unite),
                },
                variation,
                raison: (a.diffusion != "publiable").then(|| libelle_diffusion(&a.diffusion)),
            }
        })
        .collect()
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
pub const CALCULES: [&str; 8] = [
    "effectifs.au_jour",
    "effectifs.moyen",
    "effectifs.majeurs",
    "effectifs.nouveaux",
    "effectifs.redoublants",
    "structure.divisions",
    "assiduite.taux_absenteisme_depp",
    "assiduite.eleves_seuil_r131_7",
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
        assert!(est_calcule("effectifs.au_jour") && !est_calcule("finances.facture"));
    }

    #[test]
    fn le_libelle_se_lit_sans_balise_ni_code_interne() {
        assert_eq!(
            libelle_affiche("élèves (définition d'usage, réglable S-4704) — **compte**, pas liste"),
            "élèves (définition d'usage, réglable) — compte, pas liste"
        );
    }
}
