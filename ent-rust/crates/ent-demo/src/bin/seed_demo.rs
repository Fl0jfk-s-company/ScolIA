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
        [o, dossier, b, url] if o == "--charger" && b == "--base" => charger(dossier, url),
        _ => {
            eprintln!(
                "usage : seed_demo --verifier <dossier> | --base <url> | --charger <dossier> --base <url>"
            );
            ExitCode::from(64)
        }
    }
}

/// Charge le jeu dans une base **locale ou de labo** vide, par les services métier (palier « structure »).
fn charger(dossier: &str, url: &str) -> ExitCode {
    let (s, e) = (
        std::env::var("SCOLA_ENV").ok(),
        std::env::var("ENT_ENV").ok(),
    );
    if let Err(e) = ent_demo::exiger_base_locale(url, s.as_deref(), e.as_deref()) {
        eprintln!("{e}");
        return ExitCode::from(3);
    }
    let jeu = match ent_demo::Jeu::lire(Path::new(dossier)) {
        Ok(j) => j,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let anomalies = ent_demo::controler(&jeu);
    if !anomalies.is_empty() {
        anomalies.iter().for_each(|l| eprintln!("{l}"));
        return ExitCode::from(1);
    }
    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(4);
        }
    };
    let resultat = rt.block_on(async {
        let ent = ent_db::PgEnt::connect(url)
            .await
            .map_err(|e| format!("connexion : {e}"))?;
        ent.migrate()
            .await
            .map_err(|e| format!("migrations : {e}"))?;
        let r = ent_demo::ecrire::charger_structure(&ent, &jeu)
            .await
            .map_err(|e| e.to_string())?;
        ent_demo::ecrire::charger_periodes_et_calendrier(&ent, &jeu, &r)
            .await
            .map_err(|e| e.to_string())?;
        ent_demo::ecrire::charger_salles(&ent, &jeu, &r)
            .await
            .map_err(|e| e.to_string())?;
        ent_demo::ecrire::charger_personnels(&ent, &jeu, &r)
            .await
            .map_err(|e| e.to_string())?;
        Ok::<_, String>(r)
    });
    match resultat {
        Ok(r) => {
            println!(
                "chargé : établissement {}, année {}, {} matières, {} classes",
                r.etablissement_id,
                r.annee_id,
                r.matieres.len(),
                r.classes.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(5)
        }
    }
}
