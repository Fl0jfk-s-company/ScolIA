//! `ent-verif <archive.json>` : vérifie une archive d'exercice comptable (code de sortie 0 : conforme, 1 : anomalies, 2 : usage).
use ent_verif::{verifier, Archive};

fn main() {
    let Some(chemin) = std::env::args().nth(1) else {
        eprintln!("usage : ent-verif <archive.json>");
        std::process::exit(2);
    };
    let contenu = match std::fs::read_to_string(&chemin) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("lecture impossible : {e}");
            std::process::exit(2);
        }
    };
    let archive: Archive = match serde_json::from_str(&contenu) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("archive illisible : {e}");
            std::process::exit(2);
        }
    };
    let anomalies = verifier(&archive);
    if anomalies.is_empty() {
        println!(
            "conforme : {} écritures, {} sceau(x)",
            archive.ecritures.len(),
            archive.sceaux.len()
        );
    } else {
        for a in &anomalies {
            println!("ANOMALIE : {a}");
        }
        std::process::exit(1);
    }
}
