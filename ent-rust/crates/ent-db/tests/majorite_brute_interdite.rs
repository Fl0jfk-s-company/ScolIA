//! Garde statique (audit 2026-12-11, passe 2, P2-1) : la majorité d'un élève ne se calcule jamais par
//! `date_naissance + 18 ans` dans le code de production. On passe par `ent_eleve_est_majeur(…)` ou
//! `ent_eleve_majorite_le(…)` (précision et statut de la date, 29 février, date inconnue = mineur).
//! Sans base : ne dépend que des fichiers sources.

use std::fs;

#[test]
fn aucune_majorite_calculee_en_brut_dans_ent_db() {
    let dossier = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
    let mut fautes = Vec::new();
    for e in fs::read_dir(dossier).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("rs") {
            continue;
        }
        let nom = p.file_name().unwrap().to_str().unwrap().to_string();
        if nom.starts_with("tests_") {
            continue;
        }
        for (i, ligne) in fs::read_to_string(&p).unwrap().lines().enumerate() {
            let bas = ligne.to_ascii_lowercase();
            if bas.contains("'18 years'") || bas.contains("'18 year'") {
                fautes.push(format!("{nom}:{} {}", i + 1, ligne.trim()));
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "majorité calculée en brut (utiliser ent_eleve_est_majeur) :\n{}",
        fautes.join("\n")
    );
}
