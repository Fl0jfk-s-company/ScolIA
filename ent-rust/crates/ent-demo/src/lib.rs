//! Fondation du chargeur de démonstration (`seed_demo`).
//!
//! Ce crate ne touche **aucune base** : il lit le jeu de données fictif (CSV `;` + `MANIFEST.json`), refuse de
//! viser autre chose qu'une base locale ou de labo, et contrôle hors ligne que le jeu est complet et cohérent
//! (colonnes et effectifs du manifeste, clés étrangères entre fichiers). Les étapes qui écrivent en base, par les
//! services métier et dans l'ordre de `MAPPING_TABLES.md`, s'ajoutent lot par lot au-dessus de ce socle.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub mod charger;
pub mod charger_attente_salle;
pub mod charger_cdi_prets;
pub mod charger_communication;
pub mod charger_documents;
pub mod charger_finances_demo;
pub mod charger_stages;
pub mod charger_modules;
pub mod charger_options;
mod charger_edt_postbac;
pub mod charger_premier_degre;
pub mod charger_services;
pub mod charger_vie;
pub mod charger_voyages;
pub mod charger_vie_scolaire;
pub mod paie_referentiel;

use thiserror::Error;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErreurDemo {
    #[error("écriture refusée : {0}")]
    Ecriture(String),
    #[error("base refusée : {0}")]
    BaseRefusee(&'static str),
    #[error("lecture de {0} impossible")]
    Lecture(String),
    #[error("manifeste illisible")]
    Manifeste,
}

/// Un fichier CSV du jeu : colonnes et lignes (séparateur `;`, UTF-8).
#[derive(Debug, Clone, Default)]
pub struct Table {
    pub colonnes: Vec<String>,
    pub lignes: Vec<Vec<String>>,
}

impl Table {
    pub fn lire_texte(texte: &str) -> Result<Self, csv::Error> {
        let mut r = csv::ReaderBuilder::new()
            .delimiter(b';')
            .flexible(false)
            .from_reader(texte.as_bytes());
        let colonnes = r.headers()?.iter().map(str::to_string).collect();
        let mut lignes = Vec::new();
        for rec in r.records() {
            lignes.push(rec?.iter().map(str::to_string).collect());
        }
        Ok(Self { colonnes, lignes })
    }

    fn index(&self, col: &str) -> Option<usize> {
        self.colonnes.iter().position(|c| c == col)
    }

    /// Valeurs d'une colonne (vide si la colonne n'existe pas).
    pub fn colonne(&self, col: &str) -> Vec<&str> {
        match self.index(col) {
            Some(i) => self.lignes.iter().map(|l| l[i].as_str()).collect(),
            None => Vec::new(),
        }
    }
}

/// Le jeu complet : nom de fichier (sans `.csv`) → table, plus le manifeste.
#[derive(Debug, Default)]
pub struct Jeu {
    pub tables: BTreeMap<String, Table>,
    pub manifeste: serde_json::Value,
}

impl Jeu {
    pub fn lire(dossier: &Path) -> Result<Self, ErreurDemo> {
        let man = dossier.join("MANIFEST.json");
        let manifeste = std::fs::read_to_string(&man)
            .map_err(|_| ErreurDemo::Lecture("MANIFEST.json".into()))
            .and_then(|t| serde_json::from_str(&t).map_err(|_| ErreurDemo::Manifeste))?;
        let mut tables = BTreeMap::new();
        let entrees = std::fs::read_dir(dossier)
            .map_err(|_| ErreurDemo::Lecture(dossier.display().to_string()))?;
        for e in entrees.flatten() {
            let p = e.path();
            if p.extension().and_then(|x| x.to_str()) != Some("csv") {
                continue;
            }
            let nom = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_string();
            let texte =
                std::fs::read_to_string(&p).map_err(|_| ErreurDemo::Lecture(nom.clone()))?;
            let t = Table::lire_texte(&texte).map_err(|_| ErreurDemo::Lecture(nom.clone()))?;
            tables.insert(nom, t);
        }
        Ok(Self { tables, manifeste })
    }

    fn colonne(&self, fichier: &str, col: &str) -> Vec<&str> {
        self.tables
            .get(fichier)
            .map(|t| t.colonne(col))
            .unwrap_or_default()
    }
}

/// Refuse toute base qui ne soit pas locale ou de labo (même règle que `seed:labo`) ; jamais d'écriture en production.
///
/// `env_scola` est la valeur de `SCOLA_ENV`, `env_ent` celle de `ENT_ENV`.
pub fn exiger_base_locale(
    url: &str,
    env_scola: Option<&str>,
    env_ent: Option<&str>,
) -> Result<(), ErreurDemo> {
    let prod = |v: Option<&str>| {
        v.is_some_and(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "prod" | "production"
            )
        })
    };
    if prod(env_scola) || prod(env_ent) {
        return Err(ErreurDemo::BaseRefusee("environnement de production"));
    }
    let apres = url
        .split_once("://")
        .map(|(_, r)| r)
        .ok_or(ErreurDemo::BaseRefusee("adresse illisible"))?;
    let autorite = apres.split(['/', '?']).next().unwrap_or_default();
    let hote_port = autorite
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(autorite);
    let hote = if let Some(r) = hote_port.strip_prefix('[') {
        r.split(']').next().unwrap_or_default()
    } else {
        hote_port.split(':').next().unwrap_or_default()
    };
    // `?host=` et `?hostaddr=` remplacent l'hôte de l'adresse au moment de la connexion (sqlx) : refusés.
    let parsee = url::Url::parse(url).map_err(|_| ErreurDemo::BaseRefusee("adresse illisible"))?;
    if parsee
        .query_pairs()
        .any(|(k, _)| k == "host" || k == "hostaddr")
    {
        return Err(ErreurDemo::BaseRefusee("paramètre host dans l'adresse"));
    }
    let local = matches!(hote, "127.0.0.1" | "localhost" | "::1");
    let labo = env_scola.is_some_and(|v| v.trim().eq_ignore_ascii_case("lab"));
    if local || labo {
        Ok(())
    } else {
        Err(ErreurDemo::BaseRefusee(
            "ni locale ni de labo (SCOLA_ENV=lab)",
        ))
    }
}

/// Anomalies trouvées hors ligne ; vide = jeu sain.
pub fn controler(jeu: &Jeu) -> Vec<String> {
    let mut a = Vec::new();
    // 1. Manifeste : chaque fichier annoncé existe, avec ses colonnes et son effectif.
    match jeu.manifeste.as_object() {
        None => a.push("manifeste : objet attendu".into()),
        Some(m) => {
            for (nom, d) in m.iter().filter(|(k, _)| !k.starts_with('_')) {
                let Some(t) = jeu.tables.get(nom) else {
                    a.push(format!("{nom} : fichier absent"));
                    continue;
                };
                let attendues: Vec<&str> = d["colonnes"]
                    .as_array()
                    .map(|c| c.iter().filter_map(|x| x.as_str()).collect())
                    .unwrap_or_default();
                if attendues != t.colonnes.iter().map(String::as_str).collect::<Vec<_>>() {
                    a.push(format!("{nom} : colonnes différentes du manifeste"));
                }
                if let Some(n) = d["lignes"].as_u64() {
                    if n as usize != t.lignes.len() {
                        a.push(format!("{nom} : {} lignes, {n} annoncées", t.lignes.len()));
                    }
                }
            }
        }
    }
    // 2. Clés étrangères entre fichiers (existant dans le fichier cible, ou vide si la colonne est facultative).
    let doubles = |nom: &str, col: &str| {
        let mut vus = BTreeSet::new();
        jeu.colonne(nom, col)
            .into_iter()
            .filter(|v| !v.is_empty() && !vus.insert(*v))
            .count()
    };
    for (fichier, col) in [
        ("11_eleves", "id"),
        ("09_foyers", "id"),
        ("03_classes", "id"),
        ("10_responsables", "id"),
    ] {
        let n = doubles(fichier, col);
        if n > 0 {
            a.push(format!("{fichier}.{col} : {n} doublon(s)"));
        }
    }
    let liens: [(&str, &str, &str, &str, bool); 3] = [
        ("11_eleves", "foyer_id", "09_foyers", "id", false),
        (
            "12_liens_responsables",
            "eleve_id",
            "11_eleves",
            "id",
            false,
        ),
        (
            "12_liens_responsables",
            "responsable_id",
            "10_responsables",
            "id",
            false,
        ),
    ];
    for (src, col, cible, ccol, facultatif) in liens {
        if !jeu.tables.contains_key(src) || !jeu.tables.contains_key(cible) {
            continue;
        }
        let ids: BTreeSet<&str> = jeu.colonne(cible, ccol).into_iter().collect();
        let orphelins = jeu
            .colonne(src, col)
            .into_iter()
            .filter(|v| !(facultatif && v.is_empty()) && !ids.contains(v))
            .count();
        if orphelins > 0 {
            a.push(format!(
                "{src}.{col} : {orphelins} valeur(s) absente(s) de {cible}.{ccol}"
            ));
        }
    }
    // 3. Chaque élève est dans une classe connue.
    if jeu.tables.contains_key("11_eleves") && jeu.tables.contains_key("03_classes") {
        let classes: BTreeSet<&str> = jeu.colonne("03_classes", "code").into_iter().collect();
        let hors = jeu
            .colonne("11_eleves", "classe")
            .into_iter()
            .filter(|c| !classes.contains(c))
            .count();
        if hors > 0 {
            a.push(format!(
                "11_eleves.classe : {hors} élève(s) dans une classe inconnue"
            ));
        }
    }
    // 4. Un élève n'est que dans un groupe d'une même spécialité (« HU-S2 » = 2e groupe de « HU-S »).
    let inscrits: BTreeSet<(&str, &str)> = jeu
        .colonne("13_eleves_specialites", "eleve_id")
        .into_iter()
        .zip(jeu.colonne("13_eleves_specialites", "groupe_code"))
        .collect();
    let doubles_spe = inscrits
        .iter()
        .filter(|(e, g)| {
            g.strip_suffix('2')
                .is_some_and(|base| inscrits.contains(&(*e, base)))
        })
        .count();
    if doubles_spe > 0 {
        a.push(format!(
            "13_eleves_specialites : {doubles_spe} élève(s) dans deux groupes d'une même spécialité"
        ));
    }
    a.extend(charger_modules::controler_modules(jeu));
    a
}

#[cfg(test)]
mod tests;
