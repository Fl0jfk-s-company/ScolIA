//! Garde statique des espaces de travail (socle 32, lots ET0 et ET1) : sans base, sans feature `labo` ; tourne en CI avec et
//! sans labo. Elle protège les propriétés qui font la sécurité du domaine et qu'un test fonctionnel ne verrait pas si un futur lot
//! contournait le chemin unique :
//!
//! 1. tout SQL qui touche une table `ent_espace*` vit dans les fichiers du domaine (ou dans la liste déclarée) ;
//! 2. toute commande publique `espaces_*` du service passe par `espaces_debut` (droit D-017 vérifié avant la transaction + personne du compte) ; les tâches de
//!    fond sont déclarées et motivées ; une exception inutilisée fait échouer le test (la liste ne ment pas) ;
//! 3. **aucun octet de fichier ne transite par l'API** : l'écriture dans le magasin (`objet_put`, `.put(`) n'existe que dans la
//!    copie d'une version (retour arrière) et la recopie d'un dépôt validé sous sa clé définitive — l'envoi est direct, à taille signée (ND32-14, R-ET21) ;
//! 4. un lien (`presigner()`) n'est émis qu'après `acces_element` (contrôle des droits, R-ET9) ou, pour un envoi, après la
//!    réservation de quota ;
//! 5. la logique n'appelle jamais l'horloge (`Utc::now`, `now()` SQL) : l'instant est un paramètre (règle 33) ;
//! 6. les migrations 2640 à 2644 n'ont ni JSON, ni tableau, ni BYTEA (D-036), et chaque table porte la RLS d'établissement.

use std::path::{Path, PathBuf};

/// Fichiers autorisés à contenir du SQL sur `ent_espace*`.
const FICHIERS_SQL_ESPACES: &[(&str, &str)] = &[
    ("espaces_service.rs", "espaces, membres, invitations, quota, journal"),
    ("espaces_contenu.rs", "dossiers, éléments, dépôt direct, versions, corbeille"),
    ("espaces_partages.rs", "partages nominatifs"),
    ("espaces_quota.rs", "compteurs de quota et réservations (ET0)"),
    ("espaces_taches.rs", "analyse, expiration, purge, élagage, réconciliation"),
    ("espaces_cours.rs", "espaces de cours : proposition, ouverture, membres, reconduction (ET2)"),
    ("espaces_branchements.rs", "branchements : pièces figées vers la remise et la messagerie (ET8)"),
    ("espaces_casier.rs", "casier : appartenance à un espace et version remise (ET7)"),
    ("espaces_echanges.rs", "commentaires, signalements, masquage (ET6)"),
    ("espaces_admin.rs", "volumes, quotas, gel, effacements programmés (ET9, ET11)"),
    ("espaces_portfolio.rs", "portfolio de l'élève (ET10)"),
    ("espaces_notes.rs", "liens et pages d'un espace (ET4)"),
    ("visio_classe_outils.rs", "visio : vérifie en lecture que l'hôte accède au support qu'il montre (socle 33)"),
    ("visio_continuite_plan.rs", "visio : compte en lecture les classes sans espace de cours ouvert (continuité pédagogique)"),
    ("registre_donnees.rs", "catalogue statique des tables"),
    ("migrate.rs", "migrations (rôle propriétaire)"),
    ("pra.rs", "sauvegarde / restauration (rôle propriétaire)"),
    ("conservation_nettoyages.rs", "catalogue statique des nettoyages (noms de tables, aucune requête)"),
    ("garde_espaces.rs", "ce fichier"),
];

/// Commandes publiques qui n'appellent pas `espaces_moi`, avec la raison.
const SANS_ESPACES_MOI: &[(&str, &str)] = &[
    ("espaces_analyser_versions", "tâche de fond (système) : aucun acteur humain ; analyse les versions en attente de l'établissement"),
    ("espaces_liberer_reservations_expirees", "tâche de fond (système) : libère les réservations échues de l'établissement"),
    ("espaces_proposer_cours", "tâche de fond (système) : propose un espace par cours à la rentrée (ETR-100), idempotente"),
    ("espaces_proposer_annee_en_cours", "tâche de fond (système) : appelle `espaces_proposer_cours` pour l'année en cours"),
    ("espaces_proposer_cours_tous_etablissements", "ordonnanceur : parcourt les établissements et appelle la proposition"),
    ("espaces_purger_corbeille", "tâche de fond (système) : efface les éléments échus (30 jours)"),
    ("espaces_elaguer_versions", "tâche de fond (système) : élagage S-3210"),
    ("espaces_reconcilier_occupation", "tâche de fond (système) : recalcul des compteurs"),
    ("espaces_tache_tous_etablissements", "ordonnanceur : parcourt les établissements et appelle les tâches ci-dessus"),
    ("espaces_recevoir_envoi_local", "récepteur de l'envoi local : la session et le jeton signé sont vérifiés par la route ; la réservation du demandeur l'est ici"),
    ("espaces_lien_telechargement", "délègue à `lien_fichier`, qui appelle `espaces_debut` puis `acces_element` avant d'émettre le lien"),
    ("espaces_lien_apercu", "délègue à `lien_fichier`, qui appelle `espaces_debut` puis `acces_element` avant d'émettre le lien"),
    ("espaces_joindre_a_la_remise", "délègue à `espaces_fichier_a_joindre`, qui appelle `espaces_debut` puis `acces_element`"),
    ("espaces_joindre_au_message", "délègue à `espaces_fichier_a_joindre`, qui appelle `espaces_debut` puis `acces_element`"),
    ("espaces_quota", "délègue à `espaces_lister` (qui appelle `espaces_debut`) avant de lire quoi que ce soit"),
];

/// Écritures dans le magasin d'objets autorisées dans le domaine : des recopies côté serveur, jamais un envoi du navigateur.
const ECRITURES_MAGASIN: &[(&str, &str)] = &[
    (
        "espaces_finaliser_depot",
        "recopie des octets contrôlés sous une clé neuve : l'URL d'envoi, encore valable, ne peut plus remplacer le fichier validé",
    ),
    ("espaces_version_restaurer", "copie d'un objet déjà analysé sous une clé neuve : le retour arrière crée une version"),
    (
        "espaces_recevoir_envoi_local",
        "récepteur de l'envoi du mode local (labo) : vérifie la réservation, le demandeur et la taille signée avant d'écrire ; absent en production (S3)",
    ),
];

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
}

fn lire(nom: &str) -> String {
    std::fs::read_to_string(src_dir().join(nom)).unwrap_or_else(|e| panic!("lecture {nom} : {e}"))
}

fn fichiers_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("lecture {}: {e}", dir.display())) {
        let p = e.unwrap().path();
        if p.is_dir() {
            fichiers_rs(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

/// Code de production d'un fichier : sans le module de tests (`#[cfg(test)]`) ni les lignes de commentaire.
fn production(src: &str) -> String {
    let coupe = src.find("#[cfg(test)]").unwrap_or(src.len());
    src[..coupe]
        .lines()
        .filter(|l| !l.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Découpe en fonctions `(nom, corps)` sur les en-têtes `fn` en tête de ligne (indentation 0 ou 4).
fn fonctions(src: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut courant: Option<(String, String)> = None;
    for ligne in src.lines() {
        let sans = ligne.trim_start();
        let indent = ligne.len() - sans.len();
        let debut = [
            "pub async fn ",
            "pub(crate) async fn ",
            "async fn ",
            "pub fn ",
            "pub(crate) fn ",
            "fn ",
        ]
        .iter()
        .find_map(|p| sans.strip_prefix(p));
        if let (Some(reste), true) = (debut, indent <= 4) {
            if let Some(f) = courant.take() {
                out.push(f);
            }
            let nom: String = reste
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            courant = Some((nom, String::new()));
        }
        if let Some((_, corps)) = courant.as_mut() {
            corps.push_str(ligne);
            corps.push('\n');
        }
    }
    if let Some(f) = courant {
        out.push(f);
    }
    out
}

const FICHIERS_DOMAINE: &[&str] = &[
    "espaces_service.rs",
    "espaces_contenu.rs",
    "espaces_partages.rs",
    "espaces_quota.rs",
    "espaces_taches.rs",
    "espaces_cours.rs",
    "espaces_casier.rs",
    "espaces_echanges.rs",
    "espaces_admin.rs",
    "espaces_portfolio.rs",
    "espaces_branchements.rs",
    "espaces_notes.rs",
];

/// 1. Le SQL des tables `ent_espace*` ne vit que dans les fichiers du domaine.
#[test]
fn sql_des_espaces_uniquement_dans_les_fichiers_du_domaine() {
    let mut fichiers = Vec::new();
    fichiers_rs(&src_dir(), &mut fichiers);
    let mut fautes = Vec::new();
    for f in fichiers {
        let nom = f.file_name().unwrap().to_string_lossy().to_string();
        if FICHIERS_SQL_ESPACES.iter().any(|(n, _)| *n == nom) || nom.starts_with("tests_") {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        if production(&src).contains("ent_espace") {
            fautes.push(nom);
        }
    }
    assert!(
        fautes.is_empty(),
        "SQL sur `ent_espace*` hors des fichiers du domaine : {fautes:?}"
    );
}

/// 2. Toute commande publique du service passe par `espaces_moi` ; les exceptions sont motivées et utilisées.
#[test]
fn chaque_commande_publique_verifie_le_droit_par_espaces_moi() {
    let mut utilisees = std::collections::BTreeSet::new();
    let mut fautes = Vec::new();
    for f in FICHIERS_DOMAINE {
        for (nom, corps) in fonctions(&production(&lire(f))) {
            let en_tete = corps.lines().next().unwrap_or("");
            if !nom.starts_with("espaces_")
                || !en_tete.contains("pub async fn ")
                || corps.contains("espaces_debut(")
            {
                continue;
            }
            match SANS_ESPACES_MOI.iter().find(|(n, _)| *n == nom) {
                Some(_) => {
                    utilisees.insert(nom);
                }
                None => fautes.push(format!("{f}::{nom}")),
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "commande sans `espaces_debut` (droit D-017) et sans exception motivée : {fautes:?}"
    );
    for (n, _) in SANS_ESPACES_MOI {
        assert!(utilisees.contains(*n), "exception inutilisée (la fonction appelle désormais `espaces_debut`, ou n'existe plus) : {n}");
    }
}

/// 3. Aucun octet de fichier n'est écrit par l'API hors la copie d'une version.
#[test]
fn aucun_octet_de_fichier_ne_transite_par_l_api() {
    let mut utilisees = std::collections::BTreeSet::new();
    let mut fautes = Vec::new();
    for f in FICHIERS_DOMAINE {
        for (nom, corps) in fonctions(&production(&lire(f))) {
            let ecrit = corps.contains("objet_put(")
                || corps.contains(".put(")
                || corps.contains("stocker_objet(");
            if !ecrit {
                continue;
            }
            match ECRITURES_MAGASIN.iter().find(|(n, _)| *n == nom) {
                Some(_) => {
                    utilisees.insert(nom);
                }
                None => fautes.push(format!("{f}::{nom}")),
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "écriture d'octets dans le magasin hors exception : {fautes:?}"
    );
    for (n, _) in ECRITURES_MAGASIN {
        assert!(utilisees.contains(*n), "exception inutilisée : {n}");
    }
}

/// 4. Un lien d'accès n'est émis qu'après contrôle des droits ; un envoi qu'après réservation du quota.
#[test]
fn aucun_lien_sans_controle_des_droits() {
    let mut fautes = Vec::new();
    let mut telechargement = false;
    let mut envoi = false;
    for f in FICHIERS_DOMAINE {
        for (nom, corps) in fonctions(&production(&lire(f))) {
            if corps.contains(".issue(") {
                telechargement = true;
                // Seule exception : le casier. Le destinataire n'a aucun rôle dans l'espace ; son droit vient de la remise,
                // vérifiée par `casier_lecteur` (l'élève lui-même ou son responsable).
                let casier = (*f == "espaces_casier.rs"
                    && nom == "casier_lien"
                    && corps.contains("casier_lecteur("))
                    || (*f == "espaces_portfolio.rs"
                        && nom == "portfolio_lien"
                        && corps.contains("portfolio_lecteur("));
                if !corps.contains("acces_element(") && !casier {
                    fautes.push(format!("{f}::{nom} émet un lien sans `acces_element`"));
                }
            }
            if corps.contains(".issue_upload(") {
                envoi = true;
                if !corps.contains("quota_reserver(") {
                    fautes.push(format!(
                        "{f}::{nom} émet une URL d'envoi sans réserver le quota"
                    ));
                }
            }
        }
    }
    assert!(fautes.is_empty(), "{fautes:?}");
    assert!(
        telechargement && envoi,
        "la garde ne voit plus d'émission de lien : à mettre à jour"
    );
}

/// 5. La logique ne lit jamais l'horloge : l'instant est un paramètre.
#[test]
fn aucune_horloge_dans_la_logique_des_espaces() {
    let mut fautes = Vec::new();
    for f in FICHIERS_DOMAINE.iter().chain(&["espaces.rs"]) {
        let prod = production(&lire(f));
        for (i, l) in prod.lines().enumerate() {
            let bas = l.to_ascii_lowercase();
            // Les motifs sont assemblés pour que ce fichier ne contienne pas lui-même les formes que la garde « jour UTC » interdit.
            let formes = [
                ["Utc", "::now"].concat(),
                "SystemTime".to_string(),
                ["now", "()"].concat(),
                ["current", "_date"].concat(),
                ["current", "_timestamp"].concat(),
            ];
            if formes
                .iter()
                .any(|f| l.contains(f.as_str()) || bas.contains(&f.to_ascii_lowercase()))
            {
                fautes.push(format!("{f}:{} {}", i + 1, l.trim()));
            }
        }
    }
    assert!(
        fautes.is_empty(),
        "horloge dans la logique des espaces (règle 33) : {fautes:?}"
    );
}

/// 6. Migrations 2640 à 2644 et 7770 à 7774 : ni JSON, ni tableau, ni BYTEA ; RLS posée sur chaque table créée.
#[test]
fn migrations_des_espaces_sans_json_ni_tableau_ni_bytea_et_avec_rls() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
    for n in [
        "2640_esp_et0_quotas",
        "2641_esp_espaces_membres",
        "2642_esp_dossiers_elements_versions",
        "2643_esp_partages_journal",
        "2644_esp_et2_cours",
        "7770_esp_casier",
        "7771_esp_conversion",
        "7772_esp_echanges",
        "7773_esp_administration",
        "7774_esp_portfolio",
    ] {
        let sql = std::fs::read_to_string(dir.join(format!("{n}.sql")))
            .unwrap_or_else(|e| panic!("{n} : {e}"));
        let code: String = sql
            .lines()
            .map(|l| l.split("--").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n")
            .to_ascii_lowercase();
        for interdit in ["jsonb", " json", "bytea", "[]", "array["] {
            // `ARRAY[` n'est admis que dans l'appel `ent_rls_poser(ARRAY[…])` ; `'[]'` n'est admis que comme bornes de `daterange`.
            let occurrences = code.matches(interdit).count();
            let tolere = match interdit {
                "array[" => code.matches("ent_rls_poser(array[").count(),
                "[]" => code.matches("'[]'").count(),
                _ => 0,
            };
            assert_eq!(occurrences, tolere, "{n} : `{interdit}` interdit (D-036)");
        }
        let tables: Vec<String> = code
            .split("create table if not exists ")
            .skip(1)
            .map(|s| {
                s.split(|c: char| c.is_whitespace() || c == '(')
                    .next()
                    .unwrap()
                    .to_string()
            })
            .collect();
        // 2644 (ET2) n'ajoute aucune table : colonnes, index et une fonction seulement.
        assert!(
            !tables.is_empty() || n.starts_with("2644"),
            "{n} : aucune table"
        );
        for t in tables {
            assert!(
                code.contains(&format!("'{t}'")),
                "{n} : la table {t} n'est pas dans l'appel `ent_rls_poser` (RLS d'établissement)"
            );
        }
    }
}

/// 7. Les tâches de fond des espaces sont réellement lancées par le serveur : une fonction « de tâche » que personne n'appelle
///    laisse l'établissement sans aucun espace de cours.
#[test]
fn les_taches_de_fond_des_espaces_sont_branchees() {
    let taches = std::fs::read_to_string(src_dir().join("../../ent-api/src/taches.rs"))
        .expect("taches.rs d'ent-api");
    let prod = production(&taches);
    for f in [
        "espaces_tache_tous_etablissements(",
        "espaces_proposer_cours_tous_etablissements(",
    ] {
        assert!(
            prod.contains(f),
            "{f} n'est appelée par aucune tâche du serveur"
        );
    }
}
