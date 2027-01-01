//! Garde statique de la messagerie (socle 16, R-M1 et R-M2) : **aucune lecture d'un fil, d'un
//! message, d'une pièce ou d'un accusé hors du contrôle d'accès unique**. Sans base, sans feature
//! `labo` : tourne en CI avec et sans labo.
//!
//! Trois contrôles :
//! 1. tout SQL qui touche une table `ent_msg*` vit dans `msg_repo.rs` (ou dans les fichiers
//!    déclarés ci-dessous) : un nouveau chemin d'accès ailleurs fait échouer le test ;
//! 2. chaque fonction de lecture de `msg_repo.rs` est **classée** (filtre intégré, lecture par
//!    identifiant, pont des rôles réservés) : une fonction non classée, ou une fonction
//!    classée « filtre intégré » qui n'appelle plus la vue `ent_msg_fil_lisible`, fait échouer le test ;
//! 3. toute fonction du service qui appelle une lecture **par identifiant** passe d'abord par
//!    `actor_can_access_fil` / `peut_lire_fil` (ou par le contrôle des pièces), sauf exception
//!    déclarée et motivée. Une exception inutilisée fait échouer le test (la liste ne ment pas).

use std::path::{Path, PathBuf};

/// Fichiers autorisés à contenir du SQL sur `ent_msg*` (le dépôt de la brique, la matrice M2 qui
/// ne lit que des participants, le registre, les migrations, la sauvegarde, la reprise des pièces).
const FICHIERS_SQL_MESSAGERIE: &[(&str, &str)] = &[
    (
        "msg_m13.rs",
        "aide M13 : l'analyse d'un fil lit les corps après `actor_can_access_fil`, personnel seulement",
    ),
    (
        "msg_conservation.rs",
        "conservation M11 : gestes de la direction (gel, effacement, destruction d'un lot visé), sans jamais rendre un contenu",
    ),
    (
        "msg_repo.rs",
        "dépôt de la brique : seul chemin SQL vers les fils, messages, pièces et accusés",
    ),
    (
        "msg_m2.rs",
        "matrice M2 : lit les participants d'un fil pour la séparation, jamais le contenu",
    ),
    (
        "msg_m3.rs",
        "boîtes de service M3 : chaque lecture passe par la membriété relue (`ent_msg_boite_membres`) ou `peut_lire_fil`",
    ),
    (
        "msg_m4.rs",
        "écrire mieux M4 : lots, modèles à portée, brouillons, correction, retrait, fusion et scission, tous bornés à l'auteur ou à `peut_lire_fil`",
    ),
    (
        "msg_cartes.rs",
        "cartes d'action et réponse d'absence : le fil se lit après `peut_lire_fil` ; une carte se pose sur son propre message, avec droit d'écrire",
    ),
    (
        "msg_m5.rs",
        "pièces M5 : chaque lecture passe par `actor_can_access_fil` (404 uniforme) ; l'analyse et la reprise sont des opérations de fond bornées par établissement",
    ),
    (
        "msg_m6.rs",
        "lecture et avis M6 : chaque lecture par identifiant passe d'abord par `actor_can_access_fil` ; « lu jusqu'à » ne s'écrit que pour une participation active",
    ),
    (
        "msg_m7.rs",
        "carnet M7a : lit les fils par le jugement groupé `actor_can_access_fils_lot` et la signature par `actor_can_access_fil` ; écriture bornée par `suivi.eleve`",
    ),
    (
        "msg_m8.rs",
        "gestes de l'élève M8a : chaque lecture par identifiant passe d'abord par `actor_can_access_fil` ; l'écriture ne touche que les participations du compte",
    ),
    (
        "msg_m10.rs",
        "vigilance M10a : agrégats de comptes et de dates sur les fils individuels adulte–élève, jamais le contenu ; réservé au référent désigné",
    ),
    (
        "msg_suite_a.rs",
        "compléments M2/M6/M9 : chaque lecture par identifiant passe d'abord par `actor_can_access_fil` ; les envois différés sont bornés à leur auteur ; délais de boîte sans contenu",
    ),
    (
        "pilotage_activite.rs",
        "délais de réponse collectifs (PI9) : dates et nombre de réponses par boîte C2, jamais un contenu, un nom ni une boîte confidentielle",
    ),
    (
        "msg_prof.rs",
        "famille vers professeur : pose le professeur choisi comme participant du fil que le parent vient d'ouvrir ; aucune lecture de fil ni de contenu",
    ),
    (
        "msg_m9.rs",
        "départ M9a : réservé à la direction ; redistribue des participations, jamais de lecture de contenu",
    ),
    (
        "msg_m11.rs",
        "conservation M11a : lots d'élimination réservés à la direction (fils clos seulement, jamais gelés ni C3) ; export personnel limité aux participations du compte et aux fils que `actor_can_access_fils_lot` lui ouvre",
    ),
    (
        "msg_m10b.rs",
        "gel M10b : ne lit aucun contenu ; la CPE passe par `actor_can_access_fil`, la levée est réservée à la direction",
    ),
    (
        "msg_m10c.rs",
        "signalements M10c : le signalement passe par `actor_can_access_fil` ; la liste et le traitement sont réservés à la direction et ne portent aucun contenu",
    ),
    (
        "msg_m10d.rs",
        "protection M10d : retrait par modération (direction, jamais de lecture de contenu) et restriction d'une personne",
    ),
    (
        "msg_m10e.rs",
        "supervision M10e : seul accès au contenu hors participation, direction ou référent désigné, motif écrit, 24 h, journalisé, jamais C3 ni « personnel » ; export d'un fil gelé par la direction, journalisé",
    ),
    (
        "msg_m10f.rs",
        "comportement et gels M10f : personnes d'un fil après `actor_can_access_fil`, gels sans contenu (direction), marque « personnel » par un participant",
    ),
    (
        "ia_commandes.rs",
        "assistant CH3b : brouillon de l'auteur seul, sujet et destinataires du fil lus après `peut_lire_fil` (`ia_cible_message_relue`), jamais de message",
    ),
    (
        "msg_traductions.rs",
        "traduction I-015 : chaque lecture passe par `actor_can_access_fil` ; refus de contenu avant tout envoi",
    ),
    ("registre_donnees.rs", "catalogue statique des tables"),
    ("migrate.rs", "migrations (rôle propriétaire)"),
    ("pra.rs", "sauvegarde / restauration (rôle propriétaire)"),
    (
        "reprise_bytea.rs",
        "reprise des pièces historiques vers le stockage objet (opération propriétaire)",
    ),
    ("garde_messagerie_lecture.rs", "ce fichier"),
];

/// Fonctions de lecture de `msg_repo.rs`, par catégorie.
/// A : le filtre de lecture est **dans** la requête (vue `ent_msg_fil_lisible` ou prédicat).
const FILTRE_INTEGRE: &[&str] = &[
    "fils_lisibles_famille",
    "fils_lisibles_personnel",
    "page_fils_personnel",
    "destinataires_famille_fil",
];
/// B : lecture par identifiant ; l'appelant a déjà appelé `peut_lire_fil` (contrôle 3).
const PAR_IDENTIFIANT: &[&str] = &[
    "get_fil",
    // Lot : l'appelant (le flux M12) applique le jugement de lecture groupé `actor_can_access_fils_lot`.
    "get_fils_lot",
    "list_messages",
    "list_accuses_fil",
    "list_pieces_meta_fil",
    "get_message",
    // Prédicat d'existence : l'appelant répond 404 (aucune lecture de contenu).
    "message_differe_d_autrui",
    "message_remis_pour",
    // Prédicat d'existence sous verrou (passe 5 : le SQL est dans la version brute, SQLSTATE lisible ; la version de
    // domaine n'est qu'une enveloppe sans SQL). Mêmes appelants, aucun contenu lu.
    "message_existe_sous_verrou_brut",
    "count_pieces_message",
    "count_non_lus_par_fils",
    "list_fils_eleve",
    "list_fils_eleves",
    "annuler_message_differe",
    // Dépôt d'une pièce sous verrou du message : l'appelant a déjà passé `actor_can_access_fil` (F1).
    "insert_piece",
    "peut_ecrire_fil",
    "compter_participants",
    "personnels_a_prevenir",
    // E-mail de secours : identifiants et dates seulement, aucun contenu ; la tâche n'écrit qu'aux destinataires des
    // avis push du fil, avec un texte neutre.
    "candidats_courriel_secours",
    "courriel_secours_utile",
];
/// C : pont des rôles réservés (D26), borné par `lit_fils_reserves` dans le service.
const PONT_ROLES_RESERVES: &[&str] = &["fils_non_traites"];

/// Fonctions du service qui appellent une lecture par identifiant **sans** appeler le contrôle de
/// lecture, avec la raison.
const EXCEPTIONS_SERVICE: &[(&str, &str)] = &[
    (
        "mentionner_rectification_for_actor",
        "droit de rectification : réservé à la direction (`exiger_direction_msg`), ajoute une mention et ne rend que son identifiant",
    ),
    (
        "effacer_message_for_actor",
        "droit à l'effacement : réservé à la direction (`exiger_direction_msg`), refusé si gel, signalement ou signature, ne rend aucun contenu",
    ),
    (
        "msg_courriels_secours",
        "tâche planifiée sans acteur : identifiants seulement, destinataires des avis du fil, texte neutre",
    ),
    (
        "ecrire_mot_famille_for_actor",
        "relit le fil qu'elle vient d'écrire pour l'avis ; lien communicant, autorité et droit « vie scolaire » relus avant l'écriture",
    ),
    (
        "ecrire_mot_a",
        "relit le fil qu'elle vient d'écrire pour l'avis ; droits relus avant l'écriture (`suivi.eleve`, `messagerie.eleve`)",
    ),
    (
    "count_msg_non_lus_par_fils",
    "compteur sur des identifiants issus d'une liste déjà filtrée (`enrich_msg_fils`)",
)];

const CONTROLES_LECTURE: &[&str] = &[
    "actor_can_access_fil",
    "peut_lire_fil",
    "piece_message_autorisee",
    "filtrer_fils_famille",
];

fn src_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src")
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

fn nom(p: &Path) -> String {
    p.file_name().unwrap().to_string_lossy().to_string()
}

/// Découpe un fichier en fonctions (`(nom, corps)`), sur les en-têtes `fn` en tête de ligne.
fn fonctions(src: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut courant: Option<(String, String)> = None;
    for ligne in src.lines() {
        let t = ligne.trim_start();
        let debut = [
            "pub async fn ",
            "pub(crate) async fn ",
            "async fn ",
            "pub fn ",
            "pub(crate) fn ",
            "fn ",
        ]
        .iter()
        .find_map(|p| t.strip_prefix(p));
        if let Some(reste) = debut {
            // Une fonction « de premier niveau » d'un bloc `impl` : indentation de 0 ou 4 espaces.
            let indent = ligne.len() - t.len();
            if indent <= 4 {
                if let Some(c) = courant.take() {
                    out.push(c);
                }
                let n: String = reste
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                courant = Some((n, String::new()));
            }
        }
        if let Some((_, corps)) = courant.as_mut() {
            corps.push_str(ligne);
            corps.push('\n');
        }
    }
    if let Some(c) = courant {
        out.push(c);
    }
    out
}

/// Tables qui portent du **contenu** de conversation (fils, messages, pièces, accusés, participants).
/// Les réglages, modèles et décisions sur les liens n'en sont pas : ils ne contiennent aucun échange.
const TABLES_CONTENU: &[&str] = &[
    "ent_msg",
    "ent_msg_fil",
    "ent_msg_piece",
    "ent_msg_accuse",
    "ent_msg_participant",
    "ent_msg_fil_eleve",
    "ent_msg_version",
    // M5 et M6 : journal d'accès aux pièces, « lu jusqu'à », cartes « document ».
    "ent_msg_piece_acces",
    "ent_msg_lecture",
    "ent_msg_carte_document",
    "ent_msg_carte_action",
    // M7a : mots du carnet et signatures.
    "ent_msg_mot",
    "ent_msg_mot_signature",
    "ent_msg_traduction",
];

/// Le texte d'une fonction **sans ses commentaires** (`//`, `///`, `/* … */`) : un nom de contrôle cité dans un
/// commentaire ne vaut pas appel (M6).
fn sans_commentaires(corps: &str) -> String {
    let mut sans_bloc = String::with_capacity(corps.len());
    let mut reste = corps;
    while let Some(d) = reste.find("/*") {
        sans_bloc.push_str(&reste[..d]);
        match reste[d + 2..].find("*/") {
            Some(f) => reste = &reste[d + 2 + f + 2..],
            None => {
                reste = "";
                break;
            }
        }
    }
    sans_bloc.push_str(reste);
    sans_bloc
        .lines()
        .map(|l| {
            // Un `//` dans un littéral de chaîne (URL) est conservé : on ne coupe qu'au premier `//` hors guillemets.
            let mut en_chaine = false;
            let b = l.as_bytes();
            let mut i = 0;
            while i < b.len() {
                match b[i] {
                    b'\\' if en_chaine => i += 1,
                    b'"' => en_chaine = !en_chaine,
                    b'/' if !en_chaine && b.get(i + 1) == Some(&b'/') => return &l[..i],
                    _ => {}
                }
                i += 1;
            }
            l
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn mots(texte: &str) -> Vec<&str> {
    texte
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|m| !m.is_empty())
        .collect()
}

/// Vrai si `texte` contient `FROM|JOIN|UPDATE|INTO` suivi d'une table de contenu de messagerie.
fn touche_table_msg(texte: &str) -> bool {
    mots(texte).windows(2).any(|w| {
        matches!(
            w[0].to_ascii_uppercase().as_str(),
            "FROM" | "JOIN" | "UPDATE" | "INTO"
        ) && TABLES_CONTENU.contains(&w[1])
    })
}

/// Vrai si `texte` **lit** (`FROM` ou `JOIN`) une table de contenu ou la vue `ent_msg_fil_lisible`.
fn lit_une_table_msg(texte: &str) -> bool {
    mots(texte).windows(2).any(|w| {
        matches!(w[0].to_ascii_uppercase().as_str(), "FROM" | "JOIN")
            && (TABLES_CONTENU.contains(&w[1]) || w[1] == "ent_msg_fil_lisible")
    })
}

/// 1. Aucun autre chemin SQL vers les tables de messagerie (dans tout le dépôt Rust du backend).
#[test]
fn le_sql_de_messagerie_n_existe_que_dans_les_fichiers_declares() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut tous = Vec::new();
    for crate_dir in std::fs::read_dir(&racine).unwrap().flatten() {
        let src = crate_dir.path().join("src");
        if src.is_dir() {
            fichiers_rs(&src, &mut tous);
        }
    }
    let mut fautifs = Vec::new();
    let mut vus = std::collections::BTreeSet::new();
    for f in tous {
        let n = nom(&f);
        // `garde_search_path.rs` : module de test (T1) qui nomme des tables `ent_msg*` dans ses preuves sur le catalogue.
        if n.starts_with("tests_") || n == "tests.rs" || n == "garde_search_path.rs" {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        // Les modules `#[cfg(test)]` de fin de fichier ne comptent pas.
        let src = src.split("\n#[cfg(test)]").next().unwrap_or("");
        if touche_table_msg(src) {
            if FICHIERS_SQL_MESSAGERIE.iter().any(|(a, _)| *a == n) {
                vus.insert(n);
            } else {
                fautifs.push(f.display().to_string());
            }
        }
    }
    assert!(
        fautifs.is_empty(),
        "SQL sur les tables ent_msg* hors des fichiers déclarés (R-M2 : un seul chemin de lecture) : {fautifs:?}"
    );
    assert!(
        vus.contains("msg_repo.rs"),
        "le dépôt de la brique doit être scanné"
    );
}

/// 2. Chaque lecture du dépôt est classée ; un « filtre intégré » appelle bien la vue.
#[test]
fn chaque_lecture_du_depot_de_messagerie_est_classee() {
    let src = std::fs::read_to_string(src_dir().join("msg_repo.rs")).unwrap();
    let src = src.split("\n#[cfg(test)]").next().unwrap();
    let mut non_classees = Vec::new();
    let mut lues = Vec::new();
    for (n, corps) in fonctions(src) {
        if !(corps.contains("pub async fn") || corps.contains("pub(crate) async fn")) || !lit_une_table_msg(&corps) {
            continue;
        }
        lues.push(n.clone());
        let classee = FILTRE_INTEGRE
            .iter()
            .chain(PAR_IDENTIFIANT)
            .chain(PONT_ROLES_RESERVES)
            .any(|c| *c == n);
        if !classee {
            non_classees.push(n.clone());
        }
        if FILTRE_INTEGRE.contains(&n.as_str())
            && !(corps.contains("ent_msg_fil_lisible")
                || corps.contains("PREDICAT_LISIBLE_PERSONNEL")
                || corps.contains("ent_msg_participant"))
        {
            panic!("`{n}` est classée « filtre intégré » mais n'appelle plus la vue ent_msg_fil_lisible");
        }
    }
    assert!(
        non_classees.is_empty(),
        "fonctions de lecture de msg_repo.rs non classées (ajoutez-les à la garde en justifiant) : {non_classees:?}"
    );
    // Une entrée de la garde qui ne correspond à aucune lecture est périmée.
    for c in FILTRE_INTEGRE
        .iter()
        .chain(PAR_IDENTIFIANT)
        .chain(PONT_ROLES_RESERVES)
    {
        assert!(
            lues.iter().any(|l| l == c),
            "entrée périmée dans la garde : `{c}`"
        );
    }
}

/// 3. Une lecture par identifiant est précédée du contrôle de lecture.
#[test]
fn toute_lecture_par_identifiant_passe_par_le_controle_de_lecture() {
    let mut fichiers = Vec::new();
    fichiers_rs(&src_dir(), &mut fichiers);
    let mut fautives = Vec::new();
    let mut exceptions_utilisees = std::collections::BTreeSet::new();
    for f in fichiers {
        let n = nom(&f);
        if n.starts_with("tests_") || n == "msg_repo.rs" || n == "garde_messagerie_lecture.rs" {
            continue;
        }
        let src = std::fs::read_to_string(&f).unwrap();
        let src = src.split("\n#[cfg(test)]").next().unwrap_or("");
        for (nom_fn, corps) in fonctions(src) {
            let compact: String = sans_commentaires(&corps).chars().filter(|c| !c.is_whitespace()).collect();
            let lit_par_id = PAR_IDENTIFIANT
                .iter()
                // « peut_ecrire_fil » et « personnels_a_prevenir » sont eux-mêmes des contrôles ou des
                // avis aux seuls participants : ils ne lisent pas de contenu.
                .filter(|m| {
                    !matches!(
                        **m,
                        "peut_ecrire_fil" | "compter_participants" | "personnels_a_prevenir"
                    )
                })
                .any(|m| compact.contains(&format!("messages.{m}(")));
            if !lit_par_id {
                continue;
            }
            // M6 : le contrôle doit être **appelé**, pas seulement cité (commentaire, texte).
            let code = sans_commentaires(&corps);
            if CONTROLES_LECTURE.iter().any(|c| code.contains(c)) {
                continue;
            }
            if EXCEPTIONS_SERVICE.iter().any(|(e, _)| *e == nom_fn) {
                exceptions_utilisees.insert(nom_fn);
                continue;
            }
            fautives.push(format!("{n}::{nom_fn}"));
        }
    }
    assert!(
        fautives.is_empty(),
        "fonctions qui lisent un fil par identifiant sans contrôle de lecture (R-M2) : {fautives:?}"
    );
    for (e, _) in EXCEPTIONS_SERVICE {
        assert!(
            exceptions_utilisees.contains(*e),
            "exception périmée dans la garde : `{e}`"
        );
    }
}

#[cfg(test)]
mod outils {
    use super::*;

    #[test]
    fn le_detecteur_de_tables_distingue_lecture_et_fonctions() {
        assert!(touche_table_msg("SELECT 1 FROM ent_msg m WHERE m.etablissement_id = 1"));
        assert!(touche_table_msg("INSERT INTO ent_msg_participant (a)"));
        assert!(touche_table_msg("UPDATE ent_msg_fil SET a = 1 -- etablissement_id"));
        assert!(!touche_table_msg("SELECT ent_msg_ajouter_participant($1)"));
        assert!(!touche_table_msg("SELECT ent_msg_remise_calme($1, $2)"));
        assert!(!touche_table_msg("SELECT 1 FROM ent_message_autre"));
        assert!(lit_une_table_msg("FROM ent_msg_fil_lisible($1, $3) l"));
    }

    #[test]
    fn le_decoupeur_de_fonctions_trouve_les_noms() {
        let f = fonctions(
            "impl X {\n    pub async fn a(&self) {\n        1\n    }\n    fn b() {}\n}\n",
        );
        assert_eq!(
            f.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(),
            vec!["a", "b"]
        );
    }
}

#[test]
fn un_controle_cite_en_commentaire_ne_vaut_pas_appel() {
    let corps = "fn lire() {\n    // actor_can_access_fil(...) viendra plus tard\n    /* peut_lire_fil */\n    let x = 1;\n}\n";
    let code = sans_commentaires(corps);
    assert!(!code.contains("actor_can_access_fil") && !code.contains("peut_lire_fil"));
    let vrai = "fn lire() {\n    self.actor_can_access_fil(a).await?; // contrôle\n}\n";
    assert!(sans_commentaires(vrai).contains("actor_can_access_fil"));
    // Un `//` dans une chaîne n'avale pas la suite de la ligne.
    let url = "let u = \"https://x\"; self.peut_lire_fil();";
    assert!(sans_commentaires(url).contains("peut_lire_fil"));
}
