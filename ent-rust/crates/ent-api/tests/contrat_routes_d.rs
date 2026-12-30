//! Contrat mobile par module : les fichiers `contrat/mobile/routes.d/*.txt` ont le bon format et ne dupliquent ni
//! `routes.txt` ni un autre module. Les bancs Kotlin et Swift les lisent avec la liste historique.

use std::collections::BTreeMap;
use std::path::Path;

fn lignes(fichier: &Path) -> Vec<String> {
    std::fs::read_to_string(fichier)
        .unwrap_or_else(|e| panic!("{} : {e}", fichier.display()))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(String::from)
        .collect()
}

#[test]
fn routes_par_module_bien_formees_et_sans_doublon() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../contrat/mobile");
    let mut vues: BTreeMap<String, String> = lignes(&racine.join("routes.txt"))
        .into_iter()
        .map(|l| (l, "routes.txt".to_string()))
        .collect();
    let mut erreurs = Vec::new();
    let mut fichiers: Vec<_> = std::fs::read_dir(racine.join("routes.d"))
        .map(|d| d.flatten().map(|e| e.path()).collect())
        .unwrap_or_default();
    fichiers.sort();
    for f in fichiers
        .iter()
        .filter(|f| f.extension().is_some_and(|e| e == "txt"))
    {
        let nom = f.file_name().unwrap().to_string_lossy().to_string();
        for l in lignes(f) {
            let ok = l.split_once(' ').is_some_and(|(m, c)| {
                ["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&m)
                    && c.starts_with('/')
                    && !c.contains(' ')
            });
            if !ok {
                erreurs.push(format!("{nom} : « {l} » : attendu « MÉTHODE /chemin »"));
            }
            if let Some(autre) = vues.insert(l.clone(), nom.clone()) {
                erreurs.push(format!("{nom} : « {l} » déjà déclarée dans {autre}"));
            }
        }
    }
    assert!(erreurs.is_empty(), "{}", erreurs.join("\n"));
}
