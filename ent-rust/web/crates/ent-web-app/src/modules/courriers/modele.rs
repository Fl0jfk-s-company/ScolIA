//! Logique de l'écran « Courriers et listes » (pure, testée en natif).

use std::collections::BTreeMap;

use ent_web_api::{ChampCourrier, ModeleCourrier};

/// Ce qu'il faut désigner pour pré-remplir un document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cible {
    Eleve,
    Classe,
    Agent,
    Aucune,
}

pub fn cible_de(domaine: &str, code: &str) -> Cible {
    match (domaine, code) {
        ("listes", "liste_classe" | "appel_secours" | "etiquettes_adresses") => Cible::Classe,
        ("listes", _) => Cible::Aucune,
        ("personnel", _) => Cible::Agent,
        (
            "conseils",
            "convocation_conseil_classe" | "pv_conseil_classe" | "convocation_rencontre_parents",
        ) => Cible::Aucune,
        ("stages", "circulaire_sortie" | "emargement_epreuve" | "ordre_mission_accompagnateur") => {
            Cible::Aucune
        }
        _ => Cible::Eleve,
    }
}

pub fn libelle_domaine(d: &str) -> &'static str {
    match d {
        "assiduite" => "Assiduité",
        "discipline" => "Discipline",
        "conseils" => "Conseils et orientation",
        "stages" => "Stages, sorties et examens",
        "personnel" => "Personnel",
        "listes" => "Listes et impressions",
        "scolarite" => "Scolarité et courrier",
        "finances" => "Frais de scolarité",
        "inscription" => "Inscription et réinscription",
        _ => "Autres",
    }
}

/// Documents groupés par domaine, dans l'ordre du serveur, filtrés par un mot du titre.
pub fn grouper<'a>(
    modeles: &'a [ModeleCourrier],
    recherche: &str,
) -> Vec<(&'static str, Vec<&'a ModeleCourrier>)> {
    let q = recherche.trim().to_lowercase();
    let mut out: Vec<(&'static str, Vec<&ModeleCourrier>)> = Vec::new();
    for m in modeles
        .iter()
        .filter(|m| q.is_empty() || m.titre.to_lowercase().contains(&q))
    {
        let d = libelle_domaine(&m.domaine);
        match out.iter_mut().find(|(x, _)| *x == d) {
            Some((_, l)) => l.push(m),
            None => out.push((d, vec![m])),
        }
    }
    out
}

/// Champ long : saisi sur plusieurs lignes.
pub fn est_long(cle: &str) -> bool {
    matches!(
        cle,
        "motif"
            | "motifs"
            | "objectifs"
            | "activites"
            | "taches"
            | "modifications"
            | "ordre_du_jour"
            | "situation"
            | "decisions"
            | "bilan"
            | "delegues"
            | "parents"
            | "observations"
            | "parole_eleve"
            | "parole_famille"
            | "texte"
            | "echeances"
            | "services"
            | "reductions"
            | "impayes"
            | "regle_depart"
            | "suite"
            | "documents"
            | "tarifs"
            | "pieces"
            | "modalites"
            | "options"
            | "aides"
            | "presents"
            | "membres"
            | "responsables"
            | "quotite"
            | "remuneration"
            | "recours"
    )
}

/// Les courriers d'élève qui se font aussi pour une classe ou une liste (le serveur le revérifie).
pub fn se_fait_en_serie(domaine: &str, code: &str) -> bool {
    matches!(
        domaine,
        "scolarite" | "finances" | "inscription" | "assiduite"
    ) && cible_de(domaine, code) == Cible::Eleve
}

/// Ce qui a été corrigé à la main sur un cas : seul cela part avec le lot.
pub fn corrections(
    rempli: &BTreeMap<String, String>,
    saisie: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    saisie
        .iter()
        .filter(|(k, v)| v.as_str() != rempli.get(*k).map_or("", String::as_str))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Les champs qu'on peut saisir une fois pour tout le lot : ceux que l'ENT n'a remplis pour aucun élève. Les autres
/// (nom, classe…) diffèrent d'un élève à l'autre et ne se corrigent que cas par cas.
pub fn champs_communs(cles: &[String], lignes: &[&BTreeMap<String, String>]) -> Vec<String> {
    cles.iter()
        .filter(|k| {
            lignes
                .iter()
                .all(|l| l.get(*k).is_none_or(|v| v.trim().is_empty()))
        })
        .cloned()
        .collect()
}

/// Libellés des champs obligatoires encore vides.
pub fn manquants(champs: &[ChampCourrier], saisie: &BTreeMap<String, String>) -> Vec<String> {
    champs
        .iter()
        .filter(|c| c.requis && saisie.get(&c.cle).is_none_or(|v| v.trim().is_empty()))
        .map(|c| c.libelle.clone())
        .collect()
}

/// Tableau affiché en texte : une ligne par rang, colonnes séparées par « ; ».
pub fn tableau_en_texte(lignes: &[Vec<String>]) -> String {
    lignes
        .iter()
        .map(|l| l.join(" ; "))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn texte_en_tableau(texte: &str, colonnes: usize) -> Vec<Vec<String>> {
    texte
        .lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let mut v: Vec<String> = l.split(';').map(|c| c.trim().to_string()).collect();
            v.resize(colonnes, String::new());
            v
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn m(code: &str, domaine: &str, titre: &str) -> ModeleCourrier {
        ModeleCourrier {
            code: code.into(),
            titre: titre.into(),
            domaine: domaine.into(),
            champs: vec![],
            tables: vec![],
            a_relire: None,
        }
    }

    #[test]
    fn groupes_et_recherche() {
        let l = vec![
            m("a", "assiduite", "Avis d'absence"),
            m("b", "listes", "Liste de classe"),
            m("c", "assiduite", "Billet"),
        ];
        let g = grouper(&l, "");
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].1.len(), 2);
        assert_eq!(grouper(&l, "CLASSE")[0].1[0].code, "b");
    }

    #[test]
    fn serie_et_corrections() {
        assert!(se_fait_en_serie("scolarite", "certificat_radiation"));
        assert!(!se_fait_en_serie("personnel", "certificat_travail"));
        assert!(!se_fait_en_serie("listes", "liste_classe"));
        let rempli = BTreeMap::from([("a".to_string(), "1".to_string())]);
        let saisie = BTreeMap::from([
            ("a".to_string(), "1".to_string()),
            ("b".to_string(), String::new()),
            ("c".to_string(), "x".to_string()),
        ]);
        assert_eq!(
            corrections(&rempli, &saisie),
            BTreeMap::from([("c".to_string(), "x".to_string())])
        );
    }

    #[test]
    fn valeurs_communes_jamais_sur_ce_qui_differe() {
        let cles = vec!["eleve".to_string(), "chef".to_string()];
        let a = BTreeMap::from([("eleve".to_string(), "A".to_string())]);
        let b = BTreeMap::new();
        assert_eq!(champs_communs(&cles, &[&a, &b]), vec!["chef".to_string()]);
    }

    #[test]
    fn cibles() {
        assert_eq!(cible_de("assiduite", "avis_absence"), Cible::Eleve);
        assert_eq!(cible_de("personnel", "certificat_travail"), Cible::Agent);
        assert_eq!(cible_de("listes", "liste_classe"), Cible::Classe);
        assert_eq!(cible_de("listes", "emargement_reunion"), Cible::Aucune);
    }

    #[test]
    fn champs_obligatoires_et_tableaux() {
        let c = vec![ChampCourrier {
            cle: "date".into(),
            libelle: "Date".into(),
            requis: true,
        }];
        assert_eq!(manquants(&c, &BTreeMap::new()), vec!["Date".to_string()]);
        let t = texte_en_tableau("a ; b\n\nc", 3);
        assert_eq!(t, vec![vec!["a", "b", ""], vec!["c", "", ""]]);
        assert_eq!(tableau_en_texte(&t[..1]), "a ; b ; ");
    }
}
