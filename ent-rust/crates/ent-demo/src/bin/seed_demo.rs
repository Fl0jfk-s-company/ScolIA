//! `seed_demo --verifier <dossier>` : contrôle hors ligne du jeu de démonstration (aucune base, aucun réseau).
//! `seed_demo --base <url>` : vérifie seulement que la cible est autorisée (local ou labo) ; le chargement en base
//! s'ajoute étape par étape (voir `docs/socles/28_DEMO_CHARGEUR_LIVRAISON.md`).

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [o, dossier] if o == "--verifier" => {
            let jeu = match ent_demo::Jeu::lire(Path::new(dossier)) {
                Ok(j) => j,
                Err(e) => {
                    eprintln!("{e}");
                    return ExitCode::from(2);
                }
            };
            let a = ent_demo::controler(&jeu);
            if a.is_empty() {
                println!("OK : {} fichiers, jeu cohérent", jeu.tables.len());
                ExitCode::SUCCESS
            } else {
                a.iter().for_each(|l| eprintln!("{l}"));
                ExitCode::from(1)
            }
        }
        [o, url] if o == "--base" => {
            let (s, e) = (
                std::env::var("SCOLA_ENV").ok(),
                std::env::var("ENT_ENV").ok(),
            );
            match ent_demo::exiger_base_locale(url, s.as_deref(), e.as_deref()) {
                Ok(()) => {
                    println!("cible autorisée ; aucune étape de chargement en base n'est encore branchée");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("{e}");
                    ExitCode::from(3)
                }
            }
        }
        _ => {
            eprintln!("usage : seed_demo --verifier <dossier> | --base <url>");
            ExitCode::from(64)
        }
    }
}
