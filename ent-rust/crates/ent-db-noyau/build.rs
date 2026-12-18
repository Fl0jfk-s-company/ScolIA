//! Génère le registre des migrations (`MIGRATIONS`, `MIGRATION_TAG`) depuis le répertoire `ent-rust/migrations/`.
//!
//! Pourquoi (18-12) : le tableau était écrit à la main dans `migrate.rs`, avec une constante `MIGRATION_TAG` et une
//! section de `docs/socles/MIGRATIONS.md` : trois points d'ajout en fin de fichier, donc un conflit à chaque
//! versement entre PR portant des migrations. Désormais une migration = un fichier `.sql` déposé dans `migrations/`.
//!
//! Ordre (règle 38, T1) :
//! 1. d'abord les fichiers de `ent-db/src/migrations_versees.txt`, dans l'ordre de ce fichier (figé) ;
//! 2. puis les autres fichiers `.sql`, triés par (numéro, nom). Une migration nouvelle passe donc toujours APRÈS
//!    les versées, jamais au milieu.
//!
//! `MIGRATION_TAG` = fichier de plus haut numéro du répertoire (à numéro égal : ordre alphabétique du nom).

use std::{env, fs, path::PathBuf};

fn numero(nom: &str) -> u32 {
    nom.split('_')
        .next()
        .and_then(|p| p.parse::<u32>().ok())
        .unwrap_or(0)
}

fn main() {
    let racine = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let dossier = racine
        .join("../../migrations")
        .canonicalize()
        .expect("répertoire ent-rust/migrations introuvable");
    let versees = racine.join("../ent-db/src/migrations_versees.txt");
    println!("cargo:rerun-if-changed={}", dossier.display());
    println!("cargo:rerun-if-changed={}", versees.display());
    println!("cargo:rerun-if-changed=build.rs");

    let mut sur_disque: Vec<String> = fs::read_dir(&dossier)
        .unwrap_or_else(|e| panic!("lecture de {} : {e}", dossier.display()))
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "sql"))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    sur_disque.sort_by(|a, b| (numero(a), a).cmp(&(numero(b), b)));
    assert!(
        !sur_disque.is_empty(),
        "aucune migration dans {}",
        dossier.display()
    );

    let figees: Vec<String> = fs::read_to_string(&versees)
        .unwrap_or_else(|e| panic!("lecture de {} : {e}", versees.display()))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect();
    for (i, nom) in figees.iter().enumerate() {
        assert!(
            sur_disque.contains(nom),
            "Règle 38 : la migration versée `{nom}` (migrations_versees.txt, ligne {}) n'existe plus dans {} \
             (une migration versée ne se retire ni ne se renomme)",
            i + 1,
            dossier.display()
        );
    }

    let mut ordre = figees.clone();
    ordre.extend(sur_disque.iter().filter(|n| !figees.contains(n)).cloned());
    let tag = sur_disque.last().expect("au moins une migration").clone();

    let mut code = String::from(
        "/// Généré par `build.rs` (ent-db-noyau) : ne pas éditer. Voir `migrate.rs`.\n\
         pub const MIGRATIONS: &[(&str, &str)] = &[\n",
    );
    for nom in &ordre {
        let chemin = dossier.join(format!("{nom}.sql"));
        code.push_str(&format!(
            "    ({nom:?}, include_str!({:?})),\n",
            chemin.to_string_lossy()
        ));
    }
    code.push_str("];\n\n");
    code.push_str(
        "/// Tag de la **dernière** migration du socle (plus haut numéro du répertoire `migrations/`) — exposé par\n\
         /// `/health` pour qu'un appelant (orchestrateur, PRA, support) sache quel schéma tourne réellement.\n",
    );
    code.push_str(&format!("pub const MIGRATION_TAG: &str = {tag:?};\n"));

    let sortie = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("migrations_gen.rs");
    fs::write(&sortie, code).unwrap_or_else(|e| panic!("écriture de {} : {e}", sortie.display()));
}
