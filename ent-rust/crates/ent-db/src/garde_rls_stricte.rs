//! Garde statique de la RLS stricte (docs/securite/RLS_STRICTE.md §6) : sans base, sans feature `labo`.

// ---------------------------------------------------------------------------------------------
// Garde statique : aucun accès direct au pool hors contexte, sauf exception déclarée et motivée
// ---------------------------------------------------------------------------------------------

/// Fichiers dont **tous** les accès se font hors contexte d'établissement, car ils ne touchent que des
/// tables sans RLS (identité, sessions, passkeys, OIDC, limitation de débit, racine des établissements,
/// distributeur d'événements) ou la mécanique elle-même. Voir `docs/securite/RLS_STRICTE.md` §4.
const FICHIERS_SANS_CONTEXTE: &[(&str, &str)] = &[
    ("auth_repo", "identité, sessions, mots de passe (ent_user, ent_session, ent_membership, sans RLS) ; les lectures qui appellent des fonctions sur tables sous RLS (suspension, arrivée, casquette) ouvrent un TenantTx"),
    ("oidc_repo", "SSO : fournisseur et état OIDC résolus avant toute authentification"),
    ("passkey_repo", "passkeys et défis : par compte, avant le choix d'établissement"),
    ("recuperation_repo", "récupération de compte par passkey : par compte"),
    ("comptes_securite_repo", "codes de secours et appareils connus : par compte (D-013), avant le choix d'établissement"),
    ("email_change_repo", "changement d'adresse : par compte"),
    ("rate_limit", "limitation de débit : table sans établissement"),
    ("etablissement_repo", "racine des établissements et domaines (D-012) : lue avant de connaître l'établissement"),
    ("outbox", "distributeur d'événements : ent_outbox et ent_metier_event sans RLS ; contexte posé par événement dans `traiter_par`"),
    ("event_store", "journal d'événements ent_metier_event : sans RLS (lu par le distributeur transverse)"),
    ("reprise_zone", "zone de reprise `reprise.*` : tables de TRANSIT hors RLS et hors établissement, sans lien avec le métier, filtrées par `_execution_id` et `_etablissement_cible` (socle 28, R2) ; rôle de l'outil de reprise"),
    ("tenant_tx", "la mécanique de contexte elle-même"),
    ("registre_donnees", "catalogue statique + neutralisation à la restauration (opération propriétaire hors application)"),
    ("migrate", "migrations : rôle propriétaire"),
    ("pra", "sauvegarde / restauration : rôle propriétaire, hors chemin applicatif"),
    ("seed", "jeu de labo : passe par les services"),
    ("scenarios", "scénarios de labo"),
    ("lib", "déclarations"),
    ("pg_err", "traduction d'erreurs"),
    ("url_guard", "garde d'URL"),
    ("garde_rls_stricte", "ce fichier (motifs recherchés)"),
    ("garde_search_path", "garde du catalogue (module de test, chantier T1) : lit pg_proc / pg_class d'une base neuve créée pour le test, rôle propriétaire, aucune donnée métier"),
];

/// (fichier, extrait de la ligne, justification) : accès directs au pool **autorisés**. Une exception inutilisée
/// fait échouer le test (la liste ne doit jamais mentir).
const EXCEPTIONS_ACCES_DIRECTS: &[(&str, &str, &str)] = &[
    ("acces", ".fetch_optional(self.pool())", "ent_membership : table sans RLS (lue à l'authentification)"),
    ("inscriptions", ".fetch_optional(self.pool())", "ent_preinscription_verification / ent_inscription_invitation : tables sans RLS (jetons)"),
    ("inscriptions_accords", ".fetch_optional(self.pool())", "etablissement_de_accord : ne lit que etablissement_id de la demande (lien reçu par e-mail) avant de connaître le tenant ; sous RLS stricte la requête sans tenant ne rend rien et le tenant vient de l'adresse"),
    ("orientation_liens", ".fetch_optional(self.pool())", "etablissement_du_lien_orientation : ne lit que etablissement_id du lien (reçu par e-mail) avant de connaître le tenant ; sous RLS stricte la requête sans tenant ne rend rien et le tenant vient de l'adresse"),
    ("orientation_externes", ".fetch_optional(self.pool())", "etablissement_du_lien_ori : ne lit que etablissement_id du lien (reçu par e-mail) avant de connaître le tenant ; sous RLS stricte la requête sans tenant ne rend rien et le tenant vient de l'adresse"),
    ("orientation_commission", ".fetch_optional(self.pool())", "etablissement_du_membre_commission : ne lit que etablissement_id du membre (lien reçu par e-mail) avant de connaître le tenant ; sous RLS stricte la requête sans tenant ne rend rien et le tenant vient de l'adresse"),
    ("examens_ex15_liens", ".fetch_optional(self.pool())", "etablissement_du_lien_ceremonie : ne lit que etablissement_id du lien (reçu par e-mail) avant de connaître le tenant ; sous RLS stricte la requête sans tenant ne rend rien et le tenant vient de l'adresse"),
    ("inscriptions_modele", "fermeture_en_cours(self.pool(), etab)", "l'assistant ouvre son propre contexte d'établissement"),
    ("rencontres", "enseignants_de(self.pool()", "l'assistant ouvre son propre contexte d'établissement"),
    ("rencontres", "enseignants_de_eleve(self.pool()", "l'assistant ouvre son propre contexte d'établissement"),
    ("inscriptions_reactions", "pool.begin()", "worker d'envoi des e-mails d'inscription : ent_inscription_envoi et ent_inscription_invitation, tables sans RLS (relève les envois de tous les établissements)"),
    ("champs_chiffres", "Conn::Pool(pool.acquire()", "tables sans établissement (branche `None`, aucune aujourd'hui) ; les tables par établissement passent par TenantTx"),
    ("delegation", "charger_droits(self.pool(), etab", "l'assistant ouvre son propre contexte d'établissement"),
    ("notifications", "expedier_avis_dus(&self.pool", "socle 8 : la fonction ouvre son propre TenantTx par établissement"),
    ("notifications", ".fetch_one(&self.pool)", "heure de la base (`SELECT now()`) pour la boucle de l'expéditeur : aucune table, aucun établissement"),
    ("notifications", "&self.pool,", "socle 8 : reserver_remises_sans_compte et finaliser_remise_directe ouvrent leur propre TenantTx par établissement"),
    ("service", "SELECT 1", "sonde de vie de la base"),
    ("service", ".fetch_one(&self.pool)", "sondes : ent_session, ent_passkey_credential, ent_membership (tables sans RLS)"),
    ("service", "&self.pool", "accesseur `pool()` de la façade"),
    ("core", "(*self.pool.connect_options())", "migrations sans statement_timeout : copie des options de connexion, aucune requête (R-05)"),
    ("portail_perso", ".fetch_optional(self.pool())", "ent_etablissement et ent_etablissement_domaine : racine des établissements, sans RLS (nom et adresse des établissements où la personne a un accès ouvert)"),
    ("sante_acc", ".fetch_optional(self.pool())", "ent_user : table d'identité sans RLS"),
    ("securite_repo", ".execute(self.pool())", "ent_session / ent_membership : tables sans RLS"),
    ("assiduite_as1", ".fetch_all(self.pool())", "ref_asd_nature_motif, ref_asd_profil_academique, ref_asd_profil_niveau : référentiels globaux sans établissement ni RLS (socle 12, AS1)"),
    ("acces_controle", "self.pool().acquire()", "purge par partition : fonctions SECURITY DEFINER de plateforme (catalogue des partitions, DROP), aucune table lue ; les lignes sont lues par établissement sous TenantTx (socle 27, G4)"),
    ("acces_traces", "self.pool().acquire()", "acc_trace_assurer_partitions : fonction SECURITY DEFINER de plateforme, aucune table lue (socle 27, G4)"),
    ("gouvernance_rgpd", "self.pool().begin()", "rgp_soustraitant, rgp_soustraitant_donnee : tables de plateforme sans établissement ni RLS (socle 27, G2) ; appel système réservé à la console plateforme"),
    ("gouvernance_rgpd", ".execute(self.pool())", "rgp_soustraitant_annonce : table de plateforme sans établissement ni RLS (socle 27, G2) ; appel système"),
    ("controle_demarrage", ".fetch_one(pool)", "contrôle au démarrage (T2) : lit le catalogue (to_regprocedure, has_function_privilege) pour le rôle courant ; aucune table métier, aucune donnée d'établissement (T3 : exception ciblée sur la ligne, plus sur le fichier)"),
    ("controle_demarrage", "droit_annulation(self.pool())", "même contrôle : passe le pool à la requête de catalogue ci-dessus, rien d'autre"),
    ("controle_demarrage", "droit_execution(pool,", "même contrôle : délègue au catalogue (signature SQL en paramètre), aucune table"),
    ("violations_plateforme", "self.pool().begin()", "rgp_violation_plateforme : table de plateforme sans établissement ni RLS (socle 27, G5) ; appel système réservé à la console plateforme"),
    ("violations_plateforme", ".execute(self.pool())", "rgp_violation_plateforme : clôture par l'éditeur, table de plateforme sans RLS (socle 27, G5) ; appel système"),
    ("paie_rh11", "self.pool().begin()", "ent_paie_parametre : référentiel de plateforme sans établissement ni RLS (socle 49, RH11) ; appel système ou lecture ouverte à `rh.parametrer`"),
    ("paie_rh11", ".execute(self.pool())", "ent_paie_parametre : référentiel de plateforme sans établissement ni RLS (socle 49, RH11) ; appel système ou lecture ouverte à `rh.parametrer`"),
    ("paie_rh11", ".fetch_optional(self.pool())", "ent_paie_parametre : référentiel de plateforme sans établissement ni RLS (socle 49, RH11) ; appel système ou lecture ouverte à `rh.parametrer`"),
    ("paie_rh11", ".fetch_all(self.pool())", "ent_paie_parametre : référentiel de plateforme sans établissement ni RLS (socle 49, RH11) ; appel système ou lecture ouverte à `rh.parametrer`"),
    ("paie_rh21", ".fetch_all(self.pool())", "ent_paie_parametre : lecture des codes validés du référentiel de plateforme sans établissement ni RLS (socle 49, RH21), après contrôle du droit `rh.parametrer`"),
    ("paie_taux", ".fetch_one(self.pool())", "plt_operateur, ent_etablissement, ent_membership : tables de plateforme ou d'identité sans RLS (socle 49, RH19c) ; qui peut modifier un taux national"),
    ("paie_taux", ".fetch_all(self.pool())", "ent_paie_parametre : référentiel de plateforme sans établissement ni RLS (socle 49, RH19c), après contrôle du droit `rh.parametrer`"),
    ("paie_taux", ".fetch_optional(self.pool())", "ent_paie_parametre : référentiel de plateforme sans établissement ni RLS (socle 49, RH19c), après contrôle du droit `rh.parametrer`"),
    ("structure_calendrier", "self.pool().begin()", "ref_calendrier_officiel : référentiel global sans établissement (fonction de plateforme)"),
    ("mise_en_service", ".fetch_optional(self.pool())", "registres de plateforme sans établissement ni RLS (socle 28, MS1) : ent_etablissement, ent_etablissement_domaine, plt_operateur ; contrôle d'unicité avant création et droit de l'opérateur"),
    ("mise_en_service", "self.pool().begin()", "compte de plateforme (socle 28) : ent_user et plt_operateur, sans établissement ni RLS"),
    ("mise_en_service", ".execute(self.pool())", "plt_operateur : registre de plateforme sans établissement ni RLS ; désactivation d'un opérateur"),
    ("mise_en_service", ".fetch_all(self.pool())", "ent_etablissement : registre des établissements, sans RLS ; liste des identifiants avant une lecture contexte par contexte"),
    ("support_editeur", ".execute(self.pool())", "plt_operateur : registre de plateforme sans établissement ni RLS (socle 28, MS8) ; nom montré, posé par la console"),
    ("support_editeur", ".fetch_all(self.pool())", "plt_operateur : registre de plateforme sans établissement ni RLS (socle 28, MS8) ; équipe habilitée, lue par la console"),
    ("etat_service", "self.pool().begin()", "plt_incident, plt_incident_point, plt_incident_etab, plt_maintenance : registre de plateforme sans établissement ni RLS (socle 28, MS9) ; écrits par la seule console"),
    ("etat_service", ".fetch_optional(self.pool())", "plt_incident : registre de plateforme sans établissement ni RLS (socle 28, MS9)"),
    ("etat_service", ".fetch_all(self.pool())", "plt_incident_point : registre de plateforme sans établissement ni RLS (socle 28, MS9)"),
    ("etat_service", ".execute(self.pool())", "plt_maintenance, plt_exercice_pra : registre de plateforme sans établissement ni RLS (socle 28, MS9) ; console"),
    ("automatismes", ".fetch_optional(self.pool())", "ent_plateforme_tache_passage : journal de plateforme sans établissement ni RLS (socle 31, AU0) ; dernier passage d'une tâche"),
    ("automatismes", ".fetch_one(self.pool())", "ent_plateforme_tache_passage : journal de plateforme sans établissement ni RLS (socle 31, AU0) ; échecs sur 30 jours"),
    ("auto_taches", "self.pool().acquire()", "verrou consultatif d'une tâche de fond, tenu sur la connexion qui écrit son passage ; ent_plateforme_tache_passage : journal de plateforme sans établissement ni RLS (socle 31, AU0)"),
    ("auto_taches", ".execute(self.pool())", "ent_plateforme_tache_passage : journal de plateforme sans établissement ni RLS (socle 31, AU0) ; purge"),
    ("auto_taches", ".fetch_all(self.pool())", "ent_plateforme_tache_passage : journal de plateforme sans établissement ni RLS (socle 31, AU0) ; derniers passages"),
    (
        "referentiels_globaux",
        "self.pool().begin()",
        "tables `ref_*` globales, sans établissement : chargement par l'opérateur de la plateforme seulement",
    ),
    (
        "referentiels_globaux",
        ".fetch_all(self.pool())",
        "lecture des tables `ref_*` globales (communes, pays, adresses, versions), aucune donnée d'établissement",
    ),
    ("journal_effacements", "self.pool().acquire()", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("conservation_rejeu", "self.pool().acquire()", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("journal_effacements", "self.pool().begin()", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("journal_effacements", ".execute(self.pool())", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("journal_effacements", ".fetch_one(self.pool())", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("conservation_rejeu", ".fetch_one(self.pool())", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("conservation_rejeu", ".execute(self.pool())", "cons_rejeu_etat, cons_journal_effacement : tables techniques sans établissement ni RLS (socle 27, L26) ; restauration"),
    ("conservation_rejeu", ".fetch_all(self.pool())", "ent_etablissement et ent_membership : sans RLS ; liste des établissements à vérifier"),
    ("comptes_inactifs", ".execute(self.pool())", "ent_user, ent_membership, ent_compte_inactivite, ent_session et tables de connexion : par compte, sans RLS (socle 27, L26) ; les appareils, sous RLS, passent par TenantTx"),
    ("comptes_inactifs", ".fetch_one(self.pool())", "ent_user, ent_membership, ent_compte_inactivite, ent_session et tables de connexion : par compte, sans RLS (socle 27, L26) ; les appareils, sous RLS, passent par TenantTx"),
    ("comptes_inactifs", ".fetch_all(self.pool())", "ent_user, ent_membership, ent_compte_inactivite, ent_session et tables de connexion : par compte, sans RLS (socle 27, L26) ; les appareils, sous RLS, passent par TenantTx"),
    ("comptes_inactifs", "self.pool().begin()", "ent_user, ent_membership, ent_compte_inactivite, ent_session et tables de connexion : par compte, sans RLS (socle 27, L26) ; les appareils, sous RLS, passent par TenantTx"),
    ("conservation_fin_lecture", ".fetch_all(self.pool())", "ent_membership et ent_etablissement : sans RLS ; l'accès ouvert est vérifié ensuite dans le contexte de chaque établissement"),
];

/// Lignes de code où le pool est employé comme exécuteur sans passer par `TenantTx`, `lire_par_etablissement`
/// ou `etablissements_systeme`. Les commentaires, signatures, constructeurs et clones sont ignorés.
fn acces_directs_au_pool(src: &str) -> Vec<(usize, String)> {
    let motifs = ["&self.pool", "self.pool()", "self.pool.", "&pool", "(pool)", "(pool,", "(&*pool", "pool.begin(", "pool.acquire("];
    let ok = [
        "TenantTx::begin(", "TenantTx::begin_lecture_coherente(", "tenant(", "lire_par_etablissement(", "etablissements_systeme(", "::new(",
        "pool.clone()", "pool().clone()", "pool: ", "{ pool }", "fn ", "from_pool(", "pool_verif", "pool.size()", "pool.num_idle()", "pool.options()",
    ];
    let appelants = ["lire_par_etablissement(", "appeler_par_etablissement(", "etablissements_systeme(", "TenantTx::begin(", "tenant("];
    // Le code de test commence au premier `#[cfg(test)]` suivi d'un `mod` (d'autres attributs `cfg(test)`
    // isolés, comme un champ réservé aux tests, ne doivent pas tronquer l'analyse du fichier).
    let fin = src
        .match_indices("#[cfg(test)]")
        .find(|(i, m)| src[i + m.len()..].trim_start().starts_with("mod "))
        .map(|(i, _)| i)
        .unwrap_or(src.len());
    let lignes: Vec<&str> = src[..fin].lines().collect();
    let mut out = Vec::new();
    for (i, l) in lignes.iter().enumerate() {
        let code = l.split("//").next().unwrap_or("");
        let t = code.trim();
        let prec = if i > 0 { lignes[i - 1].trim_end() } else { "" };
        let drapeau = if t == "pool," || t == "pool);" || t == "pool)" || t == "self.pool()," {
            // argument nu d'un appel : valide si l'appel ouvre un contexte (ligne précédente).
            prec.ends_with('(') && !appelants.iter().any(|m| prec.ends_with(&m.to_string()) )
        } else {
            motifs.iter().any(|m| code.contains(m)) && !ok.iter().any(|m| code.contains(m))
        };
        if drapeau {
            out.push((i + 1, t.to_string()));
        }
    }
    out
}

/// Palier des faibles, lot 3 (faible de la contre-revue T3) : exceptions ciblées sur **une ligne** et qui doivent
/// le rester. Un extrait de ligne (`contains`) couvrirait sinon en silence une seconde requête ajoutée plus tard dans
/// le même fichier ; le nombre d'occurrences est exigé exactement.
const OCCURRENCES_EXACTES: &[(&str, &str, usize)] = &[
    ("controle_demarrage", ".fetch_one(pool)", 1),
    ("controle_demarrage", "droit_annulation(self.pool())", 1),
    ("controle_demarrage", "droit_execution(pool,", 1),
    ("mise_en_service", ".fetch_optional(self.pool())", 3),
    ("mise_en_service", ".fetch_all(self.pool())", 1),
    ("mise_en_service", "self.pool().begin()", 1),
    ("mise_en_service", ".execute(self.pool())", 1),
    ("support_editeur", ".execute(self.pool())", 1),
    ("support_editeur", ".fetch_all(self.pool())", 1),
    ("etat_service", "self.pool().begin()", 4),
    ("etat_service", ".fetch_optional(self.pool())", 1),
    ("etat_service", ".fetch_all(self.pool())", 1),
    ("etat_service", ".execute(self.pool())", 2),
    ("automatismes", ".fetch_optional(self.pool())", 1),
    ("automatismes", ".fetch_one(self.pool())", 1),
    ("auto_taches", "self.pool().acquire()", 2),
    ("auto_taches", ".execute(self.pool())", 1),
    ("auto_taches", ".fetch_all(self.pool())", 1),
    ("orientation_liens", ".fetch_optional(self.pool())", 1),
    ("orientation_commission", ".fetch_optional(self.pool())", 1),
    ("examens_ex15_liens", ".fetch_optional(self.pool())", 1),
    ("referentiels_globaux", "self.pool().begin()", 3),
    ("referentiels_globaux", ".fetch_all(self.pool())", 4),
];

/// **Aucun accès direct au pool** dans le code d'`ent-db` hors exceptions motivées : tout accès à une table
/// « par établissement » passe par `TenantTx` (ou le contexte système nommé). Garde contre la
/// régression : un nouveau dépôt qui oublie le contexte échoue ici, avant la CI strict de domaine.
#[test]
fn aucun_acces_direct_au_pool_hors_exception() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut utilisees = std::collections::BTreeSet::new();
    let mut occurrences: std::collections::BTreeMap<usize, usize> = std::collections::BTreeMap::new();
    let mut violations = Vec::new();
    // Les fichiers propres au noyau (`ent-db-noyau/src`) sont scannés comme ceux d'`ent-db/src` : les autres modules du
    // noyau sont déclarés par `#[path]` et restent dans `ent-db/src`.
    let noyau = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ent-db-noyau/src");
    let mut chemins: Vec<std::path::PathBuf> =
        std::fs::read_dir(&dir).unwrap().map(|e| e.unwrap().path()).collect();
    chemins.extend(["core.rs", "erreurs.rs"].iter().map(|f| noyau.join(f)));
    for chemin in chemins {
        let Some(nom) = chemin.file_stem().and_then(|n| n.to_str()).map(str::to_string) else { continue };
        if chemin.extension().and_then(|e| e.to_str()) != Some("rs")
            || nom.starts_with("tests_")
            || FICHIERS_SANS_CONTEXTE.iter().any(|(f, _)| *f == nom)
        {
            continue;
        }
        let src = std::fs::read_to_string(&chemin).unwrap();
        for (ligne, texte) in acces_directs_au_pool(&src) {
            match EXCEPTIONS_ACCES_DIRECTS
                .iter()
                .position(|(f, extrait, _)| *f == nom && texte.contains(extrait))
            {
                Some(k) => {
                    utilisees.insert(k);
                    *occurrences.entry(k).or_default() += 1;
                }
                None => violations.push(format!("{nom}.rs:{ligne} : {texte}")),
            }
        }
    }
    assert!(
        violations.is_empty(),
        "accès direct au pool hors contexte d'établissement (utiliser TenantTx, ou déclarer l'exception) :\n{}",
        violations.join("\n")
    );
    let inutiles: Vec<_> = EXCEPTIONS_ACCES_DIRECTS
        .iter()
        .enumerate()
        .filter(|(k, _)| !utilisees.contains(k))
        .map(|(_, (f, e, _))| format!("{f} : {e}"))
        .collect();
    assert!(inutiles.is_empty(), "exceptions devenues inutiles (à retirer) :\n{}", inutiles.join("\n"));
    for (f, extrait, attendu) in OCCURRENCES_EXACTES {
        let k = EXCEPTIONS_ACCES_DIRECTS
            .iter()
            .position(|(g, e, _)| g == f && e == extrait)
            .unwrap_or_else(|| panic!("exception ciblée inconnue : {f} : {extrait}"));
        let vu = occurrences.get(&k).copied().unwrap_or(0);
        assert_eq!(
            vu, *attendu,
            "{f} : « {extrait} » couvre {vu} ligne(s), {attendu} attendue(s) : déclarer la nouvelle requête à part"
        );
    }
}
