//! **Garde du socle 8, lot N11** (`docs/socles/08_NOTIFICATIONS.md`) : un message part par la brique de notification
//! (préférences, heures calmes, preuves), pas par un envoi direct au fournisseur.
//!
//! La liste ci-dessous est l'état des lieux des envois directs qui restent à basculer, avec leur nombre par fichier.
//! Elle ne doit que **diminuer** : un nouvel envoi direct fait échouer ce test (passer par `ntf` / `notifications`),
//! et un envoi basculé doit en être retiré. Certains resteront directs à juste titre (sécurité du compte, liens
//! de vérification d'une coordonnée, alerte d'exploitation).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const ENVOIS_DIRECTS: &[(&str, usize)] = &[
    ("ent-db/src/accueil_public.rs", 1),
    ("ent-db/src/activation_lettre.rs", 2),
    ("ent-db/src/comptes_inactifs.rs", 1),
    ("ent-db/src/comptes_securite.rs", 1),
    ("ent-db/src/contrat.rs", 1),
    ("ent-db/src/departs.rs", 1),
    ("ent-db/src/documents_demarches.rs", 1),
    ("ent-db/src/dossier_coordonnees.rs", 2),
    ("ent-db/src/eleve_coordonnee.rs", 2),
    ("ent-db/src/etat_service.rs", 1),
    ("ent-db/src/examens_ex15_liens.rs", 2),
    ("ent-db/src/inscriptions.rs", 3),
    ("ent-db/src/inscriptions_reactions.rs", 1),
    ("ent-db/src/orientation_commission.rs", 2),
    ("ent-db/src/orientation_courriers.rs", 1),
    ("ent-db/src/orientation_externes.rs", 2),
    ("ent-db/src/orientation_liens.rs", 2),
    ("ent-db/src/personnels_acces.rs", 1),
    ("ent-db/src/portes.rs", 1),
    ("ent-db/src/service.rs", 10),
    ("ent-db/src/stages_convention.rs", 2),
    ("ent-db/src/suivi_inscriptions.rs", 1),
    ("ent-db/src/visio_classe_invites.rs", 1),
    ("ent-db/src/voyages_prestataires_repo.rs", 2),
    ("ent-db/src/voyages_restauration_repo.rs", 1),
];

const FORMES: &[&str] = &["OutgoingMail {", "OutgoingSms {", "OutgoingPush {"];

fn parcourir(d: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(d).expect("source lisible").flatten() {
        let p = e.path();
        if p.is_dir() {
            parcourir(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

#[test]
fn aucun_nouvel_envoi_direct_hors_de_la_brique() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut fichiers = Vec::new();
    parcourir(&crates.join("ent-db/src"), &mut fichiers);
    parcourir(&crates.join("ent-api/src"), &mut fichiers);
    let mut trouves = BTreeMap::new();
    for p in fichiers {
        let nom = p
            .strip_prefix(&crates)
            .expect("sous crates")
            .to_string_lossy()
            .replace('\\', "/");
        let court = p.file_name().expect("nom").to_string_lossy().into_owned();
        // La brique elle-même et les essais ne comptent pas.
        if court.starts_with("tests_")
            || nom.starts_with("ent-db/src/ntf/")
            || nom == "ent-db/src/notifications.rs"
        {
            continue;
        }
        let texte = fs::read_to_string(&p).expect("source lisible");
        let n: usize = FORMES.iter().map(|f| texte.matches(f).count()).sum();
        if n > 0 {
            trouves.insert(nom, n);
        }
    }
    let attendus: BTreeMap<String, usize> = ENVOIS_DIRECTS
        .iter()
        .map(|(f, n)| ((*f).to_string(), *n))
        .collect();
    assert_eq!(trouves, attendus, "envois directs : passer par la brique de notification, ou retirer de la liste ce qui a été basculé");
}
