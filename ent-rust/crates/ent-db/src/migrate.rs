use sqlx::PgPool;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum MigrateError {
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    /// Une migration déjà appliquée a changé : son empreinte ne correspond plus à celle du registre.
    #[error("migration « {nom} » modifiée depuis son application (empreinte en base {en_base}, dans le fichier {fichier}) : une migration appliquée ne se modifie plus, ajouter une nouvelle migration")]
    FichierModifie { nom: String, en_base: String, fichier: String },
}

// Registre des migrations : `MIGRATIONS` (nom du fichier sans extension, texte) et `MIGRATION_TAG`.
//
// **Généré par `build.rs`** (18-12, fin des conflits chroniques entre PR) : plus aucune ligne à ajouter ici.
// Ordre = `migrations_versees.txt` (ordre figé, règle 38), puis les autres fichiers de `migrations/` triés par
// (numéro, nom). Ajouter une migration = déposer le fichier `.sql` dans `ent-rust/migrations/`, rien d'autre.
// `MIGRATION_TAG` est le fichier de plus haut numéro du répertoire.
include!(concat!(env!("OUT_DIR"), "/migrations_gen.rs"));

/// Clé advisory dédiée au chantier ENT (évite les courses CREATE TABLE en tests parallèles).
const ENT_MIGRATE_LOCK: i64 = 0x454E_545F_4D49_4752; // "ENT_MIGR"

pub async fn apply_socle_migrations(pool: &PgPool) -> Result<(), MigrateError> {
    // Le verrou advisory est lié à la *session* Postgres : lock + unlock
    // doivent passer sur la même connexion (sinon le pool laisse un ExclusiveLock
    // orphelin et bloque le prochain migrate — lab / ent-api concurrent).
    let mut lock_conn = pool.acquire().await?;
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(ENT_MIGRATE_LOCK)
        .execute(&mut *lock_conn)
        .await?;

    let result = apply_all(pool).await;
    if result.is_ok() {
        // Un signal visible, pas un simple avertissement de migration : une contrainte que la reprise n'a pas pu
        // valider reste NOT VALID tant que les données ne sont pas corrigées.
        let _ = contraintes_non_validees(pool).await;
        // Idem pour la sentinelle des verrous d'offre (I5) : une restauration `pg_restore --disable-triggers` la remet à
        // l'état « origine » et lui fait perdre `ENABLE ALWAYS`.
        let _ = sentinelles_non_toujours_actives(pool).await;
    }

    let unlock = sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(ENT_MIGRATE_LOCK)
        .execute(&mut *lock_conn)
        .await;
    drop(lock_conn);
    result?;
    unlock?;
    Ok(())
}

/// Contraintes dont la validation est attendue (posées NOT VALID par une migration, validées après reprise).
pub const CONTRAINTES_A_VALIDER: [&str; 9] = [
    "ent_eleve_confidentialite_regles_chk",
    "ent_eleve_statut_chk",
    // 478 : posée NOT VALID, validée dans la même migration après dépublication des lignes publiées hors « moyenne ».
    "eva_moyenne_externe_publication_statut_chk",
    // 722 (socle 35, IN0) : clés composées des tables d'accompagnement, validées si aucune ligne ne les contredit.
    "ent_aesh_affectation_dispositif_etab_fkey",
    "ent_aesh_affectation_eleve_etab_fkey",
    "ent_amenagement_dispositif_etab_fkey",
    "ent_amenagement_eleve_etab_fkey",
    "ent_equipe_reunion_dispositif_etab_fkey",
    "ent_equipe_reunion_eleve_etab_fkey",
];

/// Noms des contraintes de `CONTRAINTES_A_VALIDER` qui sont encore NOT VALID ; chacune est **journalisée en
/// erreur** (au démarrage) avec son nom : les écritures futures sont contrôlées, mais des lignes existantes
/// restent hors règle et demandent une correction.
pub async fn contraintes_non_validees(pool: &PgPool) -> Result<Vec<String>, MigrateError> {
    let noms: Vec<(String,)> = sqlx::query_as(
        "SELECT conname::text FROM pg_constraint WHERE NOT convalidated AND conname = ANY($1) ORDER BY conname",
    )
    .bind(&CONTRAINTES_A_VALIDER[..])
    .fetch_all(pool)
    .await?;
    let noms: Vec<String> = noms.into_iter().map(|(n,)| n).collect();
    for n in &noms {
        tracing::error!(contrainte = %n, "contrainte NOT VALID : des lignes existantes sont hors règle, à corriger puis à valider");
    }
    Ok(noms)
}

/// Déclencheurs de la sentinelle des verrous d'offre (317, fonctions de 318) attendus en `ENABLE ALWAYS`.
pub const SENTINELLES_ATTENDUES: [&str; 7] = [
    "ent_inscription_sentinelle_decision_del_trg",
    "ent_inscription_sentinelle_decision_ins_trg",
    "ent_inscription_sentinelle_decision_upd_trg",
    "ent_inscription_sentinelle_offre_upd_trg",
    "ent_inscription_sentinelle_proposition_del_trg",
    "ent_inscription_sentinelle_proposition_ins_trg",
    "ent_inscription_sentinelle_proposition_upd_trg",
];

/// Vérification de santé au démarrage (I5, passe 7, moyen A) : déclencheurs `ent_inscription_sentinelle_*` dont l'état n'est pas
/// `ENABLE ALWAYS` (`tgenabled <> 'A'`) : suspendus (`DISABLE`) ou remis à « origine » par une restauration
/// (`pg_restore --disable-triggers` finit par `ENABLE TRIGGER ALL`). Chacun est **journalisé en erreur**, sans bloquer le démarrage
/// (la sentinelle est un filet, pas un contrôle de sécurité). Procédure : `docs/socles/03_INSCRIPTIONS_I5_LIVRAISON.md`.
pub async fn sentinelles_non_toujours_actives<'e, E: sqlx::PgExecutor<'e>>(ex: E) -> Result<Vec<String>, MigrateError> {
    // Contre-revue du pilote (passe 7) : la liste ATTENDUE est explicite, un déclencheur absent (supprimé, omis par une
    // restauration) est signalé (`absent`) comme un déclencheur non ALWAYS.
    let noms: Vec<(String, String)> = sqlx::query_as(
        "SELECT a.nom, COALESCE(t.tgenabled::text, 'absent')
           FROM unnest($1::text[]) AS a(nom)
           LEFT JOIN pg_catalog.pg_trigger t ON t.tgname = a.nom AND NOT t.tgisinternal
          WHERE t.tgenabled IS DISTINCT FROM 'A'
          ORDER BY 1",
    )
    .bind(&SENTINELLES_ATTENDUES[..])
    .fetch_all(ex)
    .await?;
    for (n, etat) in &noms {
        tracing::error!(
            declencheur = %n, etat = %etat,
            "sentinelle des verrous d'offre absente ou non ENABLE ALWAYS : la recréer ou rétablir `ALTER TABLE … ENABLE ALWAYS TRIGGER …` (voir la procédure de restauration)"
        );
    }
    Ok(noms.into_iter().map(|(n, _)| n).collect())
}

/// Registre des migrations appliquées : `(nom, empreinte SHA-256 du fichier, date)`. Créé par le lanceur
/// lui-même (il doit exister avant la première migration) ; classé « Technique » au registre des tables.
const CREER_REGISTRE: &str = "CREATE TABLE IF NOT EXISTS ent_migration_appliquee (
    nom TEXT PRIMARY KEY CHECK (nom ~ '^[0-9]{3,4}_[a-z0-9_]+$' AND length(nom) <= 120),
    empreinte TEXT NOT NULL CHECK (empreinte ~ '^[0-9a-f]{64}$'),
    appliquee_le TIMESTAMPTZ NOT NULL DEFAULT now())";

/// Empreinte SHA-256 (hexadécimal) du texte d'un fichier de migration.
pub fn empreinte(sql: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(sql.as_bytes()).iter().map(|o| format!("{o:02x}")).collect()
}

/// Applique, dans l'ordre, les migrations **pas encore** enregistrées : une transaction par fichier, un
/// fichier appliqué une seule fois. Avant toute écriture, l'empreinte de chaque fichier déjà appliqué est
/// vérifiée : un fichier modifié est refusé (`MigrateError::FichierModifie`). Une base sans registre
/// (neuve, ou antérieure au registre) applique tout dans l'ordre ; les fichiers sont idempotents.
async fn apply_all(pool: &PgPool) -> Result<(), MigrateError> {
    sqlx::query(CREER_REGISTRE).execute(pool).await?;
    let appliquees: Vec<(String, String)> =
        sqlx::query_as("SELECT nom, empreinte FROM ent_migration_appliquee").fetch_all(pool).await?;
    for (nom, sql) in MIGRATIONS {
        if let Some((_, en_base)) = appliquees.iter().find(|(n, _)| n == nom) {
            let fichier = empreinte(sql);
            if *en_base != fichier {
                return Err(MigrateError::FichierModifie { nom: (*nom).to_string(), en_base: en_base.clone(), fichier });
            }
        }
    }
    for (nom, sql) in MIGRATIONS {
        if appliquees.iter().any(|(n, _)| n == nom) {
            continue;
        }
        appliquer_dans_une_transaction(pool, nom, sql).await?;
        tracing::info!(migration = %nom, "migration appliquée");
    }
    Ok(())
}

/// Tous les ordres d'un fichier + l'inscription au registre, dans **une** transaction : un échec n'en
/// laisse aucune trace (ni demi-fichier, ni inscription).
pub async fn appliquer_dans_une_transaction(pool: &PgPool, nom: &str, sql: &str) -> Result<(), MigrateError> {
    let mut tx = pool.begin().await?;
    for stmt in ordres(sql) {
        sqlx::query(&stmt).execute(&mut *tx).await?;
    }
    sqlx::query("INSERT INTO ent_migration_appliquee (nom, empreinte) VALUES ($1, $2)")
        .bind(nom)
        .bind(empreinte(sql))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Tests : applique les migrations dans l'ordre **jusqu'à** `dernier` (inclus), **sans** registre ni
/// transaction — reproduit une base antérieure au registre, migrée jusqu'à une version donnée.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn appliquer_jusqu_a(pool: &PgPool, dernier: &str) -> Result<(), MigrateError> {
    let mut trouve = false;
    for (nom, sql) in MIGRATIONS {
        apply_sql_file(pool, sql).await?;
        if *nom == dernier {
            trouve = true;
            break;
        }
    }
    assert!(trouve, "migration {dernier} inconnue");
    Ok(())
}

/// Gardes de rejeu (test seulement) : ordres exécutés **juste avant** le rejeu d'un fichier, dans `rejouer_tout`.
///
/// Un rejeu rejoue 644 après 648. Or 644 recrée `ent_sortie_document_type_v0c_chk` (6 types) quand elle est
/// absente, et 648 l'a supprimée en posant `ent_sortie_document_type_v1_chk` : sur une base qui contient déjà un
/// document de type V1 (`ordre_mission`, `autorisation_adulte`, `liste_nominative`), l'ADD de 644 échouait. La garde
/// pose une contrainte factice du même nom, la garde de 644 saute alors son bloc, et 648 la supprime ensuite.
/// Les migrations ne sont pas modifiées (règle 25) ; la production n'exécute jamais ce tableau.
///
/// **Tout futur couple « migration qui recrée une contrainte qu'une migration plus récente remplace » doit être
/// ajouté ici** (fichier concerné, ordre SQL idempotent, cause).
/// Retire les déclencheurs de la sentinelle des verrous d'offre sur la table des décisions (gardes de 304, 313 et 314).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const RETIRER_SENTINELLE_DECISIONS: &str = "DO $$
    DECLARE
        t TEXT;
    BEGIN
        IF to_regclass('ent_inscription_decision') IS NOT NULL THEN
            FOR t IN SELECT tgname FROM pg_trigger
                      WHERE tgrelid = 'ent_inscription_decision'::regclass AND NOT tgisinternal
                        AND tgname LIKE 'ent\\_inscription\\_sentinelle\\_%'
            LOOP
                EXECUTE format('DROP TRIGGER %I ON ent_inscription_decision', t);
            END LOOP;
        END IF;
    END $$";

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const GARDES_DE_REJEU: &[(&str, &str)] = &[
    // 304 rejoue sa reprise des décisions (`INSERT INTO ent_inscription_decision … SELECT` pour chaque dossier admis sans
    // décision) ; au rejeu, la sentinelle de 316/317 (verrou de l'offre exigé pour toute écriture de décision) existe déjà et
    // refuserait cet INSERT de reprise, qui ne tient aucun verrou. Comme pour une restauration de données (procédure
    // documentée : suspendre explicitement les déclencheurs de la sentinelle le temps de la reprise), on retire ici les
    // déclencheurs de la sentinelle sur la table des décisions ; 316 puis 317, rejouées plus loin dans le même rejeu, les
    // recréent (316 par ligne, 317 par instruction, `ENABLE ALWAYS`). Une base qui contient un dossier admis sans décision
    // rejoue ainsi 304 sans erreur.
    (
        "304_inscription_demarche_dossier",
        RETIRER_SENTINELLE_DECISIONS,
    ),
    // 313 et 314 rejouent aussi des écritures sur les décisions (reprise de `publiee_le`, chaînage `remplace_decision_id` sur
    // un historique non chaîné) sans verrou d'offre : même garde (passe 7, faible 1). 316, 317 et 318 recréent la sentinelle.
    ("313_inscription_decision_i5", RETIRER_SENTINELLE_DECISIONS),
    ("314_inscription_decision_i5_passe3", RETIRER_SENTINELLE_DECISIONS),
    (
        "644_sortie_prestataires",
        "DO $$ BEGIN
        IF to_regclass('ent_sortie_document') IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v0c_chk') THEN
            ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v0c_chk CHECK (true);
        END IF;
    END $$",
    ),
    // 6937 remplace `ent_sortie_document_type_v1_chk` par `…_v2_chk` (ajout de `bon_pour_accord`) : au rejeu, 648 recréerait
    // la v1 (9 types) et refuserait un bon pour accord existant. Une v1 factice fait sauter le bloc de 648 ; 6937 la retire.
    (
        "648_sortie_exigences",
        "DO $$ BEGIN
        IF to_regclass('ent_sortie_document') IS NOT NULL
           AND NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v1_chk') THEN
            ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v1_chk CHECK (true);
        END IF;
    END $$",
    ),
    // 748 repose `ent_sortie_document_type_v3_chk` (sans `bon_pour_accord`) quand elle est absente, alors que 6937 l'a
    // remplacée par la v2 : au rejeu, un bon pour accord existant serait refusé. Une v3 factice fait sauter le bloc de
    // 748 ; 6937 la retire.
    (
        "748_sortie_cloture_liste",
        "DO $$ BEGIN
        IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname IN ('ent_sortie_document_type_v2_chk', 'ent_sortie_document_type_v4_chk'))
           AND NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v3_chk') THEN
            ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v3_chk CHECK (true);
        END IF;
    END $$",
    ),
    // 8696 remplace la v2 par la v4 (`dossier_comptable`) : au rejeu, 6937 recréerait la v2 et refuserait un dossier
    // existant. Une v2 factice fait sauter son bloc ; 8696 la retire.
    (
        "6937_sortie_bon_pour_accord",
        "DO $$ BEGIN
        IF EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v4_chk')
           AND NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conname = 'ent_sortie_document_type_v2_chk') THEN
            ALTER TABLE ent_sortie_document ADD CONSTRAINT ent_sortie_document_type_v2_chk CHECK (true);
        END IF;
    END $$",
    ),
    // 2824 recrée l'index unique d'appel sans complément que 2826 remplace (un second appel « soir » complémentaire,
    // M-1, est permis) : sur une base qui contient un tel appel, le rejeu de 2824 échouerait (doublon). Un index
    // provisoire de même nom, non unique, fait ignorer la création (`IF NOT EXISTS`) ; 2826 le supprime de nouveau.
    (
        "2824_internat_i2_la_nuit",
        "DO $$ BEGIN
        IF to_regclass('ent_internat_appel') IS NOT NULL
           AND to_regclass('ent_internat_appel_perimetre_uq') IS NULL THEN
            CREATE INDEX ent_internat_appel_perimetre_uq ON ent_internat_appel (etablissement_id, nuit);
        END IF;
    END $$",
    ),
    // 2279 retire la colonne `repris_de` des cas de commission éducative ; au rejeu, 2270 recrée son index partiel sur
    // cette colonne (`CREATE UNIQUE INDEX IF NOT EXISTS … (etablissement_id, repris_de)`) et sa garde la lit : on la
    // repose, vide, juste avant 2270 ; 2279, rejouée plus loin, la retire de nouveau.
    (
        "2270_dis_d8_suivi_commission",
        "DO $$ BEGIN
        IF to_regclass('public.ent_dis_commission_cas') IS NOT NULL THEN
            ALTER TABLE public.ent_dis_commission_cas ADD COLUMN IF NOT EXISTS repris_de UUID;
        END IF;
    END $$",
    ),
    // 6422 recrée le CHECK d'objet du journal des accès sans `reunion` que 6423 élargit : sur une base qui porte déjà des
    // lignes `reunion` (tests des lots d'inclusion), l'ADD de 6422 échouerait au rejeu. On retire ces lignes de test (le
    // journal est en ajout seul : le déclencheur est suspendu le temps du DELETE, 6417 le recrée plus loin dans le rejeu).
    (
        "6422_inclusion_in4a_accompagnement",
        "DO $$ BEGIN
        IF to_regclass('public.ent_inc_acces') IS NOT NULL THEN
            ALTER TABLE public.ent_inc_acces DISABLE TRIGGER ent_inc_acces_ajout_seul_trg;
            DELETE FROM public.ent_inc_acces WHERE objet NOT IN ('parametre', 'referent', 'invite', 'journal', 'dossier', 'mesure', 'accompagnement');
            ALTER TABLE public.ent_inc_acces ENABLE TRIGGER ent_inc_acces_ajout_seul_trg;
        END IF;
    END $$",
    ),
    // Socle 49 (paie) : 2982, 2984 et 2985 recréent chacune `ent_rh_journal_action_check` avec la liste des gestes de leur lot ;
    // au rejeu, le journal contient déjà des gestes plus récents (tests des lots suivants) et l'ADD échouerait. On retire ces lignes
    // de test (journal en ajout seul : le déclencheur est suspendu le temps du DELETE, puis rétabli). **Tout lot qui élargit la
    // liste des gestes du journal RH ajoute ici sa garde et met à jour celle de ses prédécesseurs.**
    // 2982 : gestes du dossier (RH1b).
    (
        "2982_paie_rh1b_dossier",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2984 : gestes des contrats (RH2a).
    (
        "2984_paie_rh2a_contrats",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu', 'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee', 'remuneration_lue');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2985 : gestes de l'essai et des fins de contrat (RH2b).
    (
        "2985_paie_rh2b_essai_ruptures",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu', 'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee', 'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2986 : gestes des compteurs et du régime de temps (RH3a).
    (
        "2986_paie_rh3a_compteurs_regime",
        "DO $$ BEGIN
        IF to_regclass('public.ent_rh_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_rh_journal DROP CONSTRAINT IF EXISTS ent_rh_journal_action_check;
            ALTER TABLE public.ent_rh_journal DISABLE TRIGGER ent_rh_journal_ajout_seul;
            DELETE FROM public.ent_rh_journal WHERE action NOT IN ('employeur_declare', 'salarie_enrole', 'nir_lu', 'iban_lu', 'iban_demande', 'iban_valide', 'iban_refuse', 'pieces_parametrees', 'piece_deposee', 'piece_retiree', 'dossier_lu', 'contrat_prepare', 'contrat_signe', 'contrat_annule', 'avenant_prepare', 'avenant_signe', 'remuneration_fixee', 'remuneration_lue', 'essai_renouvele', 'contrat_termine', 'contrat_rompu', 'terme_modifie', 'fin_annoncee', 'compteur_declare', 'compteur_mouvement', 'regime_defini');
            ALTER TABLE public.ent_rh_journal ENABLE TRIGGER ent_rh_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2343 repose `ent_pub_journal_acte_chk` sans les gestes ajoutés ensuite (2344, 7560, 7561, 7568) : une base d'essai qui
    // en a déjà journalisé un refuserait l'ADD. On retire ces lignes de test ; les fichiers suivants élargissent la liste.
    (
        "2343_publications_an2a_cycle",
        "DO $$ BEGIN
        IF to_regclass('public.ent_pub_journal') IS NOT NULL THEN
            ALTER TABLE public.ent_pub_journal DISABLE TRIGGER ent_pub_journal_ajout_seul;
            DELETE FROM public.ent_pub_journal WHERE acte NOT IN ('creee', 'modifiee', 'apercu', 'publiee', 'retiree', 'lue',
                'soumise', 'validee', 'renvoyee', 'programmee', 'programmation_annulee', 'reconfirmation_requise',
                'expiree', 'epinglee', 'desepinglee', 'affichage_regle', 'corrigee');
            ALTER TABLE public.ent_pub_journal ENABLE TRIGGER ent_pub_journal_ajout_seul;
        END IF;
    END $$",
    ),
    // 2412 rejoue la reprise de l'ancien cahier (`SELECT … FROM ent_cdt_reprise(NULL)`) ; en installation elle passe
    // avant 2407, mais au rejeu le gel des années closes (2407) existe déjà et refuserait, à raison, ses INSERT dans une
    // année figée : le gel n'a AUCUNE exception (une exception par pile d'appel ou par drapeau est contournable). On
    // retire donc ses déclencheurs juste avant 2412 ; 2407, rejouée plus loin dans le même rejeu, les recrée.
    (
        "2412_cdt_reprise",
        "DO $$
    DECLARE
        t TEXT;
    BEGIN
        FOREACH t IN ARRAY ARRAY['ent_cdt_entree', 'ent_cdt_entree_version', 'ent_cdt_entree_notion', 'ent_cdt_travail',
                                 'ent_cdt_travail_version', 'ent_cdt_travail_cible', 'ent_cdt_travail_format', 'ent_cdt_variante',
                                 'ent_cdt_variante_eleve', 'ent_cdt_contribution', 'ent_cdt_contribution_version', 'ent_cdt_lien',
                                 'ent_cdt_piece_jointe', 'ent_cdt_report']
        LOOP
            IF to_regclass(t) IS NOT NULL THEN
                EXECUTE format('DROP TRIGGER IF EXISTS %I ON %I', t || '_annee_figee', t);
            END IF;
        END LOOP;
    END $$",
    ),
];

/// Listes fermées qu'une migration plus récente élargit : au rejeu, le fichier d'origine est rejoué **sans** reposer la
/// sienne (sinon 23514 dès qu'un essai voisin a écrit une valeur récente) ; le reste du fichier est rejoué, et la
/// contrainte complète déjà en place reste (la migration la plus récente la repose ensuite).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))]
const CONTRAINTES_REMPLACEES: &[(&str, &str)] = &[
    ("4402_materiel_m4", "ent_materiel_journal_action_check"),
    ("7496_materiel_sortie", "ent_materiel_journal_action_check"),
    ("3031_postbac_pba9_suivi_livret", "ent_apprentissage_lien_acces_objet_consulte_check"),
    ("7410_voyages_conservation_purge_auto", "ent_sortie_purge_categorie_check"),
    // 7416 remplace la liste de codes des rappels de sortie (v9) : 748 ne repose plus la v3, plus courte
    // (instruction indentée dans un bloc DO).
    ("748_sortie_cloture_liste", "ent_sortie_rappel_code_v3_chk"),
    ("7651_echanges_exports_sds", "ent_ech_export_type_export_check"),
    // 8572 ajoute « effectifs », « registre_eleves » et « transfert » aux listes de 7656 et 8570.
    ("7656_echanges_exports_apple", "ent_ech_export_type_export_check"),
    ("8570_echanges_traces_personne", "ent_ech_export_type_export_check"),
    ("6811_lot_prelevement_automatique", "ent_pay_lot_ecarte_code_check"),
    ("8502_pay_lot_retrait_manuel", "ent_pay_lot_ecarte_code_check"),
    ("333_structure_calendrier", "ent_structure_journal_objet_check"),
    ("338_structure_offre", "ent_structure_journal_objet_check"),
    ("339_structure_groupes", "ent_structure_journal_objet_check"),
    ("341_cours", "ent_structure_journal_objet_check"),
    // 8694 ajoute « demande_structure » à la liste : 8133 ne repose plus la sienne, plus courte.
    ("8133_structure_scenarios", "ent_structure_journal_objet_check"),
    ("481_msg_m0b_securite_fiabilite", "ent_notif_envoi_statut_chk"),
    ("2242_assiduite_as2_appel_v2", "ent_appel_ligne_lieu_chk"),
    // 8789 ajoute « excusee » : 2253 ne repose plus sa liste, plus courte.
    ("2253_assiduite_as6_prevenir_maintenant", "ent_asd_avis_demi_journee_cause_code_check"),
    ("2264_dis_d2_punitions_retenues", "ent_dis_journal_objet_type_chk"),
    ("2265_dis_d3_procedures_sanctions", "ent_dis_journal_objet_type_chk"),
    ("2266_dis_d4_execution", "ent_dis_journal_objet_type_chk"),
    ("2267_dis_d5_conseil_discipline", "ent_dis_journal_objet_type_chk"),
    ("2269_dis_d7_effacement_gel_droits", "ent_dis_journal_objet_type_chk"),
    ("2270_dis_d8_suivi_commission", "ent_dis_journal_objet_type_chk"),
    ("2271_dis_d9_harcelement", "ent_dis_journal_objet_type_chk"),
    ("2272_dis_d10_vigilance_pilotage", "ent_dis_journal_objet_type_chk"),
    ("2267_dis_d5_conseil_discipline", "ent_dis_procedure_instance_check"),
    ("2267_dis_d5_conseil_discipline", "ent_dis_sanction_prononcee_par_instance_check"),
    ("2343_publications_an2a_cycle", "ent_pub_journal_acte_chk"),
    ("2344_publications_an3_suivi", "ent_pub_journal_acte_chk"),
    ("7560_publications_personnels", "ent_pub_journal_acte_chk"),
    ("7561_publications_an2b", "ent_pub_journal_acte_chk"),
    ("6410_sante_s2a_mouvements", "ent_san_acces_categorie_check"),
    ("6412_sante_s2c_consignes_trousses", "ent_san_acces_categorie_check"),
    ("6440_sante_s8_crises", "ent_san_acces_categorie_check"),
    ("6441_sante_s6_vaccination_admission", "ent_san_acces_categorie_check"),
    ("6422_inclusion_in4a_accompagnement", "ent_inc_acces_objet_check"),
    ("6423_inclusion_in5a_reunions", "ent_inc_acces_objet_check"),
    ("6427_inclusion_in8a_collectifs", "ent_inc_acces_objet_check"),
    ("6429_inclusion_in6_examens", "ent_inc_acces_objet_check"),
    ("7560_publications_personnels", "ent_pub_critere_type_chk"),
    ("7560_publications_personnels", "ent_pub_critere_colonne_chk"),
    ("7830_accueil_main_courante", "ent_accueil_lecture_objet_check"),
    // 8572 ajoute « effectifs », « registre_eleves » et « transfert » aux listes de 7656 et 8570.
    ("7656_echanges_exports_apple", "ent_ech_export_type_export_check"),
    ("8570_echanges_traces_personne", "ent_ech_export_type_export_check"),
];

/// Retire du fichier les `ALTER TABLE … CONSTRAINT <nom>` listés ci-dessus (ordre lu jusqu'à son `;` de fin de ligne).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))]
fn sans_contraintes_remplacees<'a>(nom: &str, sql: &'a str) -> std::borrow::Cow<'a, str> {
    let contraintes: Vec<&str> = CONTRAINTES_REMPLACEES.iter().filter(|(f, _)| *f == nom).map(|(_, c)| *c).collect();
    if contraintes.is_empty() {
        return sql.into();
    }
    let mut garde = String::with_capacity(sql.len());
    let mut saute = false;
    for ligne in sql.lines() {
        saute = saute || (ligne.trim_start().starts_with("ALTER TABLE") && contraintes.iter().any(|c| ligne.contains(c)));
        if saute {
            saute = !ligne.trim_end().ends_with(';');
            continue;
        }
        garde.push_str(ligne);
        garde.push('\n');
    }
    garde.into()
}

/// Tests : rejoue **tous** les fichiers (sans passer par le registre) — simule une reprise d'anciennes
/// données (« legacy » insérées après coup) que les fichiers de reprise savent absorber.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn rejouer_tout(pool: &PgPool) -> Result<(), MigrateError> {
    rejouer_liste(pool, MIGRATIONS).await
}

/// Tests : `rejouer_tout` sur une liste donnée (le test d'échec de rejeu y ajoute un fichier qui échoue).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn rejouer_liste(pool: &PgPool, liste: &[(&str, &str)]) -> Result<(), MigrateError> {
    // Ces fichiers (reprises du lot D-036) lisent des colonnes retirées par 668 et 669 : on ne les rejoue
    // pas (il n'y a plus de ligne « héritée » à reprendre, les colonnes n'existent plus).
    const LISENT_UNE_COLONNE_RETIREE: &[&str] = &[
        "560_delegation_droits_normalises",
        "561_inscription_resolution",
        "562_inscription_scolarite_actuelle",
        "563_signalement_assiduite_detail",
        "662_d036_profil_jours_ouvres",
        "663_d036_parametre_type",
        "664_d036_import_ligne_typee",
        "665_d036_personne_plage_joignable",
        "666_d036_eleve_fusion_normalisee",
        "667_d036_personne_fusion_normalisee",
        // 469 appelle `eva_reprendre_tout()` : le rejeu de 467 vient de le REDÉFINIR dans sa version d'origine, qui lit
        // `ent_devoir`/`ent_note` (des vues sur `eva_*` depuis 472) et laisse un curseur ouvert sur `eva_resultat`
        // pendant la reprise (PostgreSQL refuse alors l'`ALTER TABLE` : « being used by active queries »). La reprise
        // est rejouée par le bloc final de 472, avec les fonctions de 472 (qui lisent les archives).
        "469_eva_v1_reprise_executee",
        // 030 crée l'index « un mandat SEPA actif par foyer », remplacé par 5504 (« un par payeur »). Rejoué après un test qui a
        // posé deux mandats actifs pour deux payeurs d'un même foyer (permis depuis 5504), l'index d'origine est refusé (23505).
        // 030 reste couverte par `apply_all` sur base neuve.
        "030_sepa",
        // 2965 pose la liste fermée du journal comptable (`ent_cg_geste_action_check`) SANS les gestes budgétaires que 2966 y
        // ajoute. Rejoué après un test du budget (CG2), son `ADD CONSTRAINT` est refusé (23514) par les lignes du journal
        // qui portent déjà une action budgétaire (le journal est en ajout seul). 2966, rejoué juste après, repose la liste
        // définitive et complète ; la première pose de 2965 reste couverte par `apply_all` sur base neuve.
        "2965_cg1_analytique",
        // Même cause pour 2966 (CG2) : sa liste fermée ne porte pas les gestes d'achats que 2967 (CG5) y ajoute ; 2967, qui
        // relit la contrainte courante avant d'y ajouter les siens, reste rejouée.
        "2966_cg2_budget",
    ];
    // Connexion détachée : fermée en fin de fonction, ce qui libère le verrou de session même en cas d'erreur.
    let mut verrou = pool.acquire().await?.detach();
    attendre_les_rejeux(&mut verrou).await?;
    // 7770042 : verrou des préparations de rôles (GRANT sur le catalogue), cf. `tests_rls_stricte`.
    sqlx::query("SELECT pg_advisory_lock(7770042)").execute(&mut verrou).await?;
    sqlx::query("SELECT pg_advisory_lock($1)").bind(CLE_REJEU).execute(&mut verrou).await?;
    let resultat: Result<(), MigrateError> = async {
        for (nom, sql) in liste {
            if LISENT_UNE_COLONNE_RETIREE.contains(nom) {
                continue;
            }
            // Palier des faibles, lot 4 (moyen 2 de la contre-revue cahier suites 2, en file) : un groupe de fichiers qui
            // recréent la même fonction se rejoue d'un bloc, dans une transaction, à la place de son premier membre ;
            // les membres suivants sont alors sautés.
            if let Some(groupe) = REJEUX_GROUPES.iter().find(|g| g.contains(nom)) {
                if groupe[0] != *nom {
                    continue;
                }
                let sqls: Vec<&str> = groupe
                    .iter()
                    .filter_map(|m| liste.iter().find(|(n, _)| n == m).map(|(_, q)| *q))
                    .collect();
                let mut tentative = 0u64;
                loop {
                    match apply_sql_files_rejeu_tx(pool, &sqls).await {
                        Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                            if e.code().is_some_and(|c| a_reprendre(&c, tentative)) =>
                        {
                            tentative += 1;
                            tokio::time::sleep(std::time::Duration::from_millis(200 * tentative.min(10))).await;
                        }
                        r => break r?,
                    }
                }
                continue;
            }
            for (fichier, garde) in GARDES_DE_REJEU {
                if fichier == nom {
                    sqlx::query(garde).execute(&mut verrou).await?;
                }
            }
            // Un test voisin qui travaille sur les mêmes tables pendant le rejeu peut faire de lui la victime d'un
            // verrou mortel (40P01) ou d'un conflit de sérialisation (40001) : les fichiers sont idempotents, on
            // rejoue le fichier (cinq tentatives au plus, attente croissante).
            let sql = sans_contraintes_remplacees(nom, sql);
            let mut tentative = 0u64;
            loop {
                match apply_sql_file_rejeu(pool, &sql).await {
                    Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                        if e.code().is_some_and(|c| a_reprendre(&c, tentative)) =>
                    {
                        tentative += 1;
                        tokio::time::sleep(std::time::Duration::from_millis(200 * tentative.min(10))).await;
                    }
                    r => break r?,
                }
            }
        }
        Ok(())
    }
    .await;
    // Moyen C (passe 7) : un rejeu qui échoue après une garde (304, 313, 314 retirent la sentinelle) ne laisse **jamais** la
    // sentinelle absente pour les tests suivants : 316, 317 et 318 sont rejouées (elles la recréent), l'erreur d'origine est rendue.
    if resultat.is_err() {
        restaurer_sentinelle(pool).await;
    }
    resultat
}

/// Tests : un fichier du rejeu est repris après un verrou mortel ou un conflit (40…, cinq essais), ou tant qu'un
/// voisin tient un verrou attendu (55P03, soixante essais).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
fn a_reprendre(code: &str, tentative: u64) -> bool {
    (code.starts_with("40") && tentative < 4) || (code == "55P03" && tentative < 60)
}

/// Tests : recrée la sentinelle des verrous d'offre (316, 317, 318 dans l'ordre), appelée quand un rejeu échoue. Un échec ici est
/// journalisé et ne masque pas l'erreur d'origine.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn restaurer_sentinelle(pool: &PgPool) {
    for fichier in ["316_inscription_i5_suites_sentinelle", "317_inscription_i5_suites_passe6", "318_inscription_i5_suites_passe7"] {
        let (_, sql) = MIGRATIONS.iter().find(|(n, _)| *n == fichier).expect("migration de la sentinelle");
        // Contre-revue du pilote (passe 7) : mêmes nouvelles tentatives que le rejeu (40P01, 40001) ; un échec définitif est
        // écrit sur la sortie d'erreur (les tests n'ont pas d'abonné `tracing`).
        let mut tentative = 0u64;
        loop {
            match apply_sql_file_rejeu(pool, sql).await {
                Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                    if tentative < 4 && e.code().is_some_and(|c| c.starts_with("40")) =>
                {
                    tentative += 1;
                    tokio::time::sleep(std::time::Duration::from_millis(200 * tentative)).await;
                }
                Err(e) => {
                    eprintln!("RESTAURATION DE LA SENTINELLE EN ÉCHEC ({fichier}) : {e}");
                    tracing::error!(migration = fichier, erreur = %e, "restauration de la sentinelle : échec");
                    break;
                }
                Ok(()) => break,
            }
        }
    }
}

/// Tests (chantier T1) : remet les clauses `search_path` en rejouant **690 seule**, sous les verrous des rejeux. D'autres
/// tests rejouent des fichiers de migration isolés dans la base commune, et chaque `CREATE OR REPLACE FUNCTION` efface la
/// clause ; les preuves de T1 (table temporaire homonyme sous le rôle applicatif) veulent l'état d'une installation.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn remettre_search_path(pool: &PgPool) -> Result<(), MigrateError> {
    let (_, sql) = MIGRATIONS
        .iter()
        .find(|(nom, _)| *nom == "690_t1_search_path_fonctions")
        .expect("690 est dans le tableau des migrations");
    let mut verrou = pool.acquire().await?.detach();
    attendre_les_rejeux(&mut verrou).await?;
    sqlx::query("SELECT pg_advisory_lock(7770042)").execute(&mut verrou).await?;
    sqlx::query("SELECT pg_advisory_lock($1)").bind(CLE_REJEU).execute(&mut verrou).await?;
    let mut tentative = 0u64;
    loop {
        match apply_sql_file_rejeu(pool, sql).await {
            Err(MigrateError::Sqlx(sqlx::Error::Database(e)))
                if tentative < 4 && e.code().is_some_and(|c| c.starts_with("40")) =>
            {
                tentative += 1;
                tokio::time::sleep(std::time::Duration::from_millis(200 * tentative)).await;
            }
            r => break r,
        }
    }
}

/// Tests : une attente de verrou de rejeu n'est pas l'objet du test. Sous charge, un rejeu complet dépasse le délai
/// d'instruction du pool et les voisins en attente échouaient (57014). Borne large, sur une connexion détachée.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn attendre_les_rejeux(c: &mut sqlx::PgConnection) -> Result<(), sqlx::Error> {
    sqlx::query("SET statement_timeout = '10min'").execute(&mut *c).await?;
    sqlx::query("SET lock_timeout = 0").execute(c).await?;
    Ok(())
}

/// Verrou consultatif entre les rejeux de migrations (exclusif) et les tests qui vérifient un déclencheur ou une
/// politique recréés par ces rejeux (partagé). Le rejeu est fait instruction par instruction : un `DROP TRIGGER`
/// suivi de son `CREATE` laisse un instant la table sans garde, et un test voisin qui vérifie cette garde
/// (ex. immuabilité de `ent_objet`, migration 500) voyait alors l'écriture acceptée. Deux rejeux en parallèle sont
/// aussi sérialisés.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const CLE_REJEU: i64 = 7770043;

#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub struct GardeRejeu(sqlx::PgConnection);

/// Prend le verrou **partagé** : aucun rejeu ne tourne tant que la garde est tenue. À libérer avec `liberer()`.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
pub async fn garde_rejeu_partagee(pool: &PgPool) -> GardeRejeu {
    let mut c = pool.acquire().await.expect("connexion").detach();
    attendre_les_rejeux(&mut c).await.expect("délais");
    sqlx::query("SELECT pg_advisory_lock_shared($1)").bind(CLE_REJEU).execute(&mut c).await.expect("verrou");
    GardeRejeu(c)
}

#[cfg(any(test, feature = "test-support"))]
impl GardeRejeu {
    #[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
    pub async fn liberer(mut self) {
        let _ = sqlx::query("SELECT pg_advisory_unlock_shared($1)").bind(CLE_REJEU).execute(&mut self.0).await;
    }
}

/// Ordres d'un fichier : commentaires retirés **avant** le découpage sur `;` (sinon un `;` dans un
/// commentaire deviendrait une « requête »), blocs `$$ … $$` préservés.
pub fn ordres(sql: &str) -> Vec<String> {
    let sans_commentaires: String = sql
        .lines()
        .filter(|l| !l.trim_start().starts_with("--"))
        .collect::<Vec<_>>()
        .join("\n");
    split_statements(&sans_commentaires)
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Applique un fichier ordre par ordre, sans transaction ni registre (tests seulement).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn apply_sql_file(pool: &PgPool, sql: &str) -> Result<(), MigrateError> {
    for stmt in ordres(sql) {
        sqlx::query(&stmt).execute(pool).await?;
    }
    Ok(())
}

/// Groupes de fichiers rejoués **d'un bloc** par `rejouer_liste` (tests seulement). 2420 recrée
/// `ent_cdt_ecriture_gardee_fille()`, déjà recréée par 2419 : rejouées une à une sur une base partagée, la version de 2419
/// servait un instant les déclencheurs des tables posées par 2420 (`record "r" has no field "cours_id"`, rouges locaux de la
/// contre-revue cahier suites 2, moyen 2). Rejouées dans **une** transaction, les autres sessions ne voient que l'état
/// d'avant ou l'état d'après. Le groupe est rejoué à la place de son premier membre (2420 ne dépend d'aucun fichier placé
/// entre les deux dans le tableau).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const REJEUX_GROUPES: &[&[&str]] = &[
    &["2419_cdt_suites_gel_filles", "2420_cdt_suites2_gel_echeances"],
    // 2316 recrée les fonctions des gardes R-AP10 posées par 2300 et 2302, qui retirent puis reposent aussi leurs
    // déclencheurs : rejoués un à un, un test voisin décidait sans garde, ou avec celle d'avant l'individu
    // (`r_ap10_un_second_compte_de_l_absent_ne_decide_pas`).
    &["2300_absp_a0_correctifs", "2302_absp_absence", "2316_absp_individu"],
    // 2546 repose la garde « ajout seul » stricte de `acc_trace` et sa purge ; 6871 et 6872 les remplacent.
    &[
        "2546_rgpd_g4_traces_acces",
        "6871_acc_trace_duree_par_etablissement",
        "6872_acc_trace_purge_horloge_base",
    ],
    // 281, 283, 285 et 286 posent les gardes élève strictes que 293 remplace pour laisser la fusion repointer `eleve_id` :
    // rejouées une à une, une fusion ou une défusion voisine était refusée (« identifiant : ... immuables », course entre
    // `defusion_refusee_si_une_ligne_deplacee_a_change` et `m4_le_rejeu_de_la_migration_...`). Toute la plage, pour garder
    // l'ordre des reprises.
    &[
        "281_eleve_identifiants",
        "282_eleve_numero",
        "283_eleve_scolarisation",
        "284_eleve_inscription",
        "285_eleve_capacite_majorite",
        "286_eleve_options",
        "287_eleve_param_champ",
        "288_eleve_proposition",
        "289_eleve_proposition_garde",
        "290_eleve_recherche",
        "291_eleve_doublon",
        "292_eleve_fusion",
        "293_eleve_fusion_gardes",
    ],
];

/// Rejeu d'un groupe de fichiers dans une seule transaction ; un échec toléré (liste fermée de [`rejeu_tolere`]) est
/// annulé par un point de reprise, sans interrompre la transaction.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn apply_sql_files_rejeu_tx(pool: &PgPool, sqls: &[&str]) -> Result<(), MigrateError> {
    let mut tx = pool.begin().await?;
    sqlx::query("SET LOCAL lock_timeout = '2s'").execute(&mut *tx).await?;
    sqlx::query("SET LOCAL statement_timeout = '10min'").execute(&mut *tx).await?;
    for sql in sqls {
        for stmt in ordres(sql) {
            sqlx::query("SAVEPOINT ent_rejeu_groupe").execute(&mut *tx).await?;
            match sqlx::query(&stmt).execute(&mut *tx).await {
                Ok(_) => {
                    sqlx::query("RELEASE SAVEPOINT ent_rejeu_groupe").execute(&mut *tx).await?;
                }
                Err(e) => {
                    let code = match &e {
                        sqlx::Error::Database(d) => d.code().map(|c| c.to_string()).unwrap_or_default(),
                        _ => String::new(),
                    };
                    if !rejeu_tolere(&code, &stmt) {
                        return Err(e.into());
                    }
                    sqlx::query("ROLLBACK TO SAVEPOINT ent_rejeu_groupe").execute(&mut *tx).await?;
                }
            }
        }
    }
    tx.commit().await?;
    Ok(())
}

/// Rejeu : comme `apply_sql_file`, mais un ordre qui vise `ent_note` ou `ent_devoir` comme **table** (colonne, index,
/// contrainte, suppression) est ignoré s'il échoue parce que ce sont désormais des **vues** de compatibilité en
/// lecture seule sur `eva_*` (472 : les anciennes tables sont des archives). Ces ordres appartiennent à des fichiers
/// anciens (008, 022, 111, 180, 460, 2402) dont la reprise ne porte plus sur ces objets ; tout autre échec reste fatal.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
async fn apply_sql_file_rejeu(pool: &PgPool, sql: &str) -> Result<(), MigrateError> {
    // Un ordre du rejeu qui attend un verrou exclusif fait la queue devant tous les tests voisins, qui échouent alors sur
    // leur délai d'instruction (57014). Il n'attend donc que 2 s, rend la place, et le fichier est repris (55P03).
    let mut c = pool.acquire().await?.detach();
    sqlx::query("SET lock_timeout = '2s'").execute(&mut c).await?;
    sqlx::query("SET statement_timeout = '10min'").execute(&mut c).await?;
    for stmt in ordres(sql) {
        if let Err(e) = sqlx::query(&stmt).execute(&mut c).await {
            let code = match &e {
                sqlx::Error::Database(d) => d.code().map(|c| c.to_string()).unwrap_or_default(),
                _ => String::new(),
            };
            if rejeu_tolere(&code, &stmt) {
                continue;
            }
            return Err(e.into());
        }
    }
    Ok(())
}

/// L'unique ordre de 460 qui échoue au rejeu en `42601` : l'archivage des doublons de notes (`SELECT n.*` face à
/// `ent_note_doublon_archive`, dont la forme ne suit plus celle de la vue). Texte **exact**, espaces normalisés.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
const ORDRE_460_DOUBLONS: &str = "WITH classees AS ( SELECT n.id, first_value(n.id) OVER w AS garde FROM ent_note n LEFT JOIN (SELECT DISTINCT note_id FROM ent_note_correction) c ON c.note_id = n.id WHERE n.devoir_id IS NOT NULL WINDOW w AS (PARTITION BY n.etablissement_id, n.devoir_id, n.eleve_id ORDER BY (c.note_id IS NOT NULL) DESC, n.created_at DESC, n.id DESC) ), en_trop AS ( SELECT id, garde FROM classees WHERE id <> garde ), archivees AS ( INSERT INTO ent_note_doublon_archive SELECT n.*, e.garde, now() FROM ent_note n JOIN en_trop e ON e.id = n.id RETURNING id ) DELETE FROM ent_note WHERE id IN (SELECT id FROM archivees)";

/// Le rejeu tolère-t-il cet échec ? **Liste fermée** (V3c, M5) : avant, trois SQLSTATE (42809, 55000, 42601) étaient tolérés
/// pour tout ordre citant `ent_note` ou `ent_devoir`, ce qui aurait masqué une vraie faute de syntaxe dans une migration
/// future qui cite ces noms. Désormais :
/// * `42809` (« n'est pas une table ») : seulement une instruction qui cite `ent_note` ou `ent_devoir` comme identifiant
///   entier (colonne, index, contrainte, déclencheur sur ce qui est devenu une vue) ;
/// * `55000` : seulement l'appel exact `SELECT count(*) FROM ent_rattacher_classes()` (fonction de 112 redéfinie par le rejeu) ;
/// * `42601` : seulement l'ordre exact de 460 (`ORDRE_460_DOUBLONS`) ;
/// * tout autre code, ou tout autre ordre : fatal.
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
fn rejeu_tolere(code: &str, stmt: &str) -> bool {
    let normalise = stmt.split_whitespace().collect::<Vec<_>>().join(" ");
    match code {
        "42809" => vise_ent_note_ou_devoir(stmt),
        "55000" => normalise == "SELECT count(*) FROM ent_rattacher_classes()",
        "42601" => normalise == ORDRE_460_DOUBLONS,
        _ => false,
    }
}

/// Vrai si l'ordre cite `ent_note` ou `ent_devoir` comme identifiant entier (pas `ent_note_periode`, `ent_devoir_archive`…).
#[cfg(any(test, feature = "test-support"))]
#[cfg_attr(not(all(test, feature = "labo")), allow(dead_code))] // utilisé seulement par des tests réservés à la feature labo
fn vise_ent_note_ou_devoir(stmt: &str) -> bool {
    let est_id = |c: char| c.is_ascii_alphanumeric() || c == '_';
    ["ent_note", "ent_devoir"].iter().any(|nom| {
        stmt.match_indices(nom).any(|(i, _)| {
            let avant = stmt[..i].chars().next_back();
            let apres = stmt[i + nom.len()..].chars().next();
            !avant.is_some_and(est_id) && !apres.is_some_and(est_id)
        })
    })
}

/// Découpe sur `;` **hors** blocs `$$ … $$` (corps de fonction plpgsql).
pub fn split_statements(sql: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut dans_dollar = false;
    let mut rest = sql;
    while let Some(c) = rest.chars().next() {
        if rest.starts_with("$$") {
            dans_dollar = !dans_dollar;
            cur.push_str("$$");
            rest = &rest[2..];
            continue;
        }
        if c == ';' && !dans_dollar {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(c);
        }
        rest = &rest[c.len_utf8()..];
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    /// `split_statements` coupe sur chaque `;` hors `$$ … $$` : un `;` dans une chaîne `'…'` couperait l'instruction en
    /// deux (« unterminated quoted string », migration 3023 le 19-12 : toutes les tranches de la file en échec).
    /// Ce garde échoue sur la PR, pas en file.
    #[test]
    fn aucune_migration_n_a_de_point_virgule_dans_une_chaine() {
        let dossier = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../migrations");
        let mut fautes = Vec::new();
        for entree in std::fs::read_dir(&dossier).expect("dossier des migrations") {
            let chemin = entree.expect("entrée").path();
            if chemin.extension().and_then(|e| e.to_str()) != Some("sql") {
                continue;
            }
            let sql = std::fs::read_to_string(&chemin).expect("lecture");
            let (mut dans_chaine, mut dans_dollar, mut ligne) = (false, false, 1usize);
            let mut rest = sql.as_str();
            while let Some(c) = rest.chars().next() {
                if c == '\n' {
                    ligne += 1;
                }
                if !dans_chaine && rest.starts_with("$$") {
                    dans_dollar = !dans_dollar;
                    rest = &rest[2..];
                    continue;
                }
                if !dans_dollar {
                    if !dans_chaine && rest.starts_with("--") {
                        let fin = rest.find('\n').unwrap_or(rest.len());
                        rest = &rest[fin..];
                        continue;
                    }
                    if c == '\'' {
                        dans_chaine = !dans_chaine;
                    } else if c == ';' && dans_chaine {
                        fautes.push(format!("{}:{ligne}", chemin.file_name().and_then(|n| n.to_str()).unwrap_or("?")));
                    }
                }
                rest = &rest[c.len_utf8()..];
            }
        }
        assert!(fautes.is_empty(), "point-virgule dans une chaîne SQL (le découpeur de migrations couperait l'instruction) : {fautes:?}");
    }

    #[test]
    fn le_rejeu_ne_tolere_que_les_ordres_exacts_attendus() {
        use super::{rejeu_tolere, ORDRE_460_DOUBLONS};
        // L'ordre exact de 460 est toléré en 42601 (espaces et retours à la ligne indifférents)…
        assert!(rejeu_tolere("42601", ORDRE_460_DOUBLONS));
        assert!(rejeu_tolere("42601", &ORDRE_460_DOUBLONS.replace(' ', "\n  ")));
        // …mais pas une autre faute de syntaxe qui cite `ent_note` (c'était toléré avant V3c).
        assert!(!rejeu_tolere("42601", "SELECT n.* FROM ent_note n WHERE n.etablissement_id = $1 AND"));
        assert!(!rejeu_tolere("42601", &format!("{ORDRE_460_DOUBLONS} -- modifié")));
        assert!(!rejeu_tolere("42601", "INSERT INTO ent_note_doublon_archive SELECT n.* FROM ent_note n WHERE n.etablissement_id = $1"));
        // 55000 : l'appel exact, pas un autre appel ni un ordre qui cite la vue.
        assert!(rejeu_tolere("55000", "SELECT count(*) FROM ent_rattacher_classes()"));
        assert!(!rejeu_tolere("55000", "UPDATE ent_note SET valeur = 1 WHERE etablissement_id = $1"));
        assert!(!rejeu_tolere("55000", "SELECT count(*) FROM ent_autre_fonction()"));
        // 42809 : DDL qui cite la vue comme identifiant entier ; pas `ent_note_periode`, ni un ordre qui ne la cite pas.
        assert!(rejeu_tolere("42809", "CREATE INDEX IF NOT EXISTS ent_note_eleve_idx ON ent_note (etablissement_id)"));
        assert!(rejeu_tolere("42809", "ALTER TABLE ent_devoir ADD COLUMN IF NOT EXISTS x INT"));
        assert!(!rejeu_tolere("42809", "ALTER TABLE ent_note_periode ADD COLUMN x INT"));
        // Tout autre code reste fatal, même pour un ordre qui cite ent_note.
        for code in ["42P01", "23505", "42703", "22P02", ""] {
            assert!(!rejeu_tolere(code, "ALTER TABLE ent_note ADD COLUMN IF NOT EXISTS statut TEXT"));
        }
    }

    use super::*;

    /// Garde anti-dérive : le tag annoncé par `/health` suit le dernier fichier
    /// de `migrations/`. Ajouter `092_xxx.sql` sans bumper `MIGRATION_TAG` fait
    /// échouer ce test (le tag est une preuve de schéma, il ne doit pas mentir).
    #[test]
    fn migration_tag_suit_la_derniere_migration() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/../../../migrations");
        let mut noms: Vec<String> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("lecture {}: {e}", dir.display()))
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".sql"))
            .collect();
        // Tri NUMÉRIQUE sur le préfixe : les plages à quatre chiffres (2820–2839, socle 41)
        // dépassent celles à trois chiffres, ce que le tri alphabétique ne voit pas.
        noms.sort_by_key(|n| {
            (
                n.split('_').next().and_then(|p| p.parse::<u32>().ok()).unwrap_or(0),
                n.clone(),
            )
        });
        let dernier = noms.last().expect("au moins une migration");
        let dernier = dernier.trim_end_matches(".sql");
        assert_eq!(
            dernier, MIGRATION_TAG,
            "MIGRATION_TAG doit pointer la dernière migration ({dernier})"
        );

        // Tous les fichiers sont compilés (aucune migration oubliée dans MIGRATIONS).
        assert_eq!(
            MIGRATIONS.len(),
            noms.len(),
            "chaque fichier de migrations/ doit être dans MIGRATIONS"
        );
    }

    /// Règle 38 (T1) : l'ordre des migrations **versées sur `ENT`** est figé. Une base déjà migrée n'applique une migration
    /// nouvelle qu'à la suite de celles qu'elle a déjà : insérée au milieu du tableau, elle passerait après 690 sur une base
    /// migrée mais avant sur une base neuve (fonctions sans `search_path`, ordre de rejeu faux). Toute migration nouvelle
    /// s'ajoute donc À LA FIN du tableau `MIGRATIONS`. La référence est `migrations_versees.txt`, **préfixe obligatoire** du
    /// tableau ; le pilote y ajoute, au versement, les migrations du lot versé (dans l'ordre du tableau).
    #[test]
    fn l_ordre_des_migrations_versees_est_fige_regle_38() {
        let figees: Vec<&str> = include_str!("migrations_versees.txt").lines().filter(|l| !l.trim().is_empty()).collect();
        let tableau: Vec<&str> = MIGRATIONS.iter().map(|(n, _)| *n).collect();
        let regle = "Règle 38 (docs/securite/T1_SEARCH_PATH.md, PILOTAGE) : une migration nouvelle s'ajoute À LA FIN du tableau \
                     MIGRATIONS, après toutes les migrations versées (migrations_versees.txt), jamais au milieu. Une base déjà \
                     migrée l'appliquerait dans un autre ordre qu'une base neuve (et après 690 : fonctions sans `search_path`). ";
        assert!(figees.contains(&"690_t1_search_path_fonctions"), "{regle}la liste de référence doit contenir 690");
        assert!(tableau.len() >= figees.len(), "{regle}des migrations versées ont disparu du tableau");
        for (i, attendue) in figees.iter().enumerate() {
            assert_eq!(
                tableau[i], *attendue,
                "{regle}position {i} : `{}` trouvée là où la migration versée `{attendue}` est attendue (insertion, déplacement ou retrait)",
                tableau[i]
            );
        }
    }

    /// D-036 : colonnes JSON/JSONB déclarées. `(table, colonne, catégorie, justification)`.
    /// Catégories : `exception` (permise par D-036) et `dette` (à normaliser, lot suivant ; voir
    /// `docs/D036_INVENTAIRE_JSON.md`). Les 13 colonnes normalisées (lots 1 et 2) ont été retirées par
    /// les migrations 668 et 669 : le test retranche les `DROP COLUMN` du schéma net, elles ne figurent
    /// donc plus ici. Toute nouvelle colonne JSONB hors de cette liste fait échouer
    /// `aucune_colonne_json_hors_liste_d036`.
    const COLONNES_JSON_D036: &[(&str, &str, &str, &str)] = &[
        ("ent_metier_event", "payload", "exception", "charge utile d'événement (file d'envoi / journal figé)"),
        ("ent_edt_import", "report_json", "exception", "rapport d'import figé, jamais relu comme source"),
        ("ent_etat_service", "contenu", "exception", "instantané figé de l'état de service signé (PRS-130) : seulement comparé et rendu"),
        ("ent_journal_modif", "payload", "exception", "journal d'audit en ajout seul"),
        ("ent_passkey_credential", "passkey", "exception", "état opaque webauthn-rs"),
        ("ent_passkey_challenge", "state", "exception", "état opaque webauthn-rs (transitoire)"),
                ("ent_cdt_historique", "instantane", "exception", "instantané d'historique du cahier de textes"),
        ("ent_bulletin", "contenu", "exception", "copie figée d'un bulletin publié"),
        ("ent_dossier_proposition", "champs", "exception", "valeurs proposées, figées jusqu'à la décision du secrétariat"),
        ("orn_defi", "assertion", "exception", "assertion webauthn-rs vérifiée, conservée comme preuve"),
        ("ent_eleve_orphelin", "ligne", "exception", "ligne mise en quarantaine, instantané figé"),
        ("ent_inscription_campagne_version", "instantane", "exception", "instantané d'historique de campagne"),
        ("ent_inscription_prevision_instantane", "lignes", "exception", "photo figée d'une prévision d'effectifs, seulement comparée à la prévision du jour"),
        ("ent_structure_journal", "avant", "exception", "journal de structure en ajout seul (valeur avant)"),
        ("ent_structure_journal", "apres", "exception", "journal de structure en ajout seul (valeur après)"),
        ("ent_eleve_fusion", "resume", "exception", "registre de fusion en ajout seul (résumé figé)"),
        ("ent_dossier_proposition", "champs", "exception", "proposition de la famille en attente de décision (valeurs saisies, jamais relues comme source)"),
        ("orn_defi", "assertion", "exception", "assertion WebAuthn vérifiée, conservée comme preuve (état opaque webauthn-rs)"),
        ("ent_inscription_campagne", "regle_relance", "dette", "laissée : refonte prévue au socle finances 24-25 (lot F0 en cours)"),
    ];

    /// Colonnes JSON/JSONB déclarées dans les migrations (`CREATE TABLE` / `ADD COLUMN`).
    fn colonnes_json_des_migrations() -> Vec<(String, String)> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/../../../migrations");
        let mut fichiers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("lecture {}: {e}", dir.display()))
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "sql"))
            .collect();
        fichiers.sort();
        let mut trouvees = Vec::new();
        // Colonnes retirées par `ALTER TABLE … DROP COLUMN` (migrations de retrait D-036) : le schéma net
        // ne les contient plus, elles ne doivent donc plus figurer dans la liste déclarée.
        let mut retirees: Vec<(String, String)> = Vec::new();
        for f in fichiers {
            let texte = std::fs::read_to_string(&f).unwrap();
            let mut table: Option<String> = None;
            let mut dans_corps = false;
            for ligne in texte.lines() {
                let l = ligne.split("--").next().unwrap_or("").trim_end().to_lowercase();
                if l.trim().is_empty() {
                    continue;
                }
                // Corps de fonction ou bloc DO (`$$ … $$`) : pas de déclaration de colonne.
                let n = l.matches("$$").count();
                if dans_corps {
                    if n % 2 == 1 {
                        dans_corps = false;
                    }
                    continue;
                }
                if n % 2 == 1 {
                    dans_corps = true;
                    continue;
                }
                let mots: Vec<&str> = l
                    .split(|c: char| c.is_whitespace() || c == '(' || c == ',')
                    .filter(|m| !m.is_empty())
                    .collect();
                if mots.len() >= 3 && (mots[0] == "create" || mots[0] == "alter") && mots[1] == "table" {
                    let mut i = 2;
                    if mots.get(i) == Some(&"if") {
                        i += 3; // if not exists
                    }
                    if mots.get(i) == Some(&"only") {
                        i += 1;
                    }
                    table = mots
                        .get(i)
                        .map(|t| t.trim_start_matches("public.").trim_matches('"').to_string());
                }
                if let Some(t) = &table {
                    if let Some(p) = mots.iter().position(|m| *m == "drop") {
                        if mots.get(p + 1) == Some(&"column") {
                            let mut i = p + 2;
                            if mots.get(i) == Some(&"if") {
                                i += 2; // if exists
                            }
                            if let Some(c) = mots.get(i) {
                                retirees.push((t.clone(), c.trim_end_matches(';').trim_matches('"').to_string()));
                            }
                            if l.trim_end().ends_with(';') {
                                table = None;
                            }
                            continue;
                        }
                    }
                    let type_json = |m: &str| matches!(m.trim_end_matches(';'), "json" | "jsonb");
                    // `col jsonb …` en tête de ligne, ou `add column [if not exists] col jsonb`.
                    let mut candidat: Option<&str> = None;
                    if mots.len() >= 2 && type_json(mots[1]) {
                        candidat = Some(mots[0]);
                    }
                    if let Some(p) = mots.iter().position(|m| *m == "column") {
                        let mut i = p + 1;
                        if mots.get(i) == Some(&"if") {
                            i += 3;
                        }
                        if mots.get(i + 1).is_some_and(|m| type_json(m)) {
                            candidat = Some(mots[i]);
                        }
                    }
                    if let Some(c) = candidat {
                        if !matches!(c, "alter" | "add" | "column" | "returns" | "return") {
                            trouvees.push((t.clone(), c.trim_matches('"').to_string()));
                        }
                    }
                }
                if l.trim_end().ends_with(';') {
                    table = None;
                }
            }
        }
        trouvees.retain(|c| !retirees.contains(c));
        trouvees.sort();
        trouvees.dedup();
        trouvees
    }

    /// D-036 : aucune colonne JSON/JSONB ne peut apparaître sans être déclarée (et justifiée)
    /// dans `COLONNES_JSON_D036` ; la liste ne garde pas non plus d'entrée disparue.
    #[test]
    fn aucune_colonne_json_hors_liste_d036() {
        let trouvees = colonnes_json_des_migrations();
        let declarees: Vec<(String, String)> = COLONNES_JSON_D036
            .iter()
            .map(|(t, c, _, _)| (t.to_string(), c.to_string()))
            .collect();
        let inconnues: Vec<_> = trouvees.iter().filter(|c| !declarees.contains(c)).collect();
        assert!(
            inconnues.is_empty(),
            "colonne(s) JSON/JSONB non déclarée(s) (D-036 : normaliser en tables typées, ou déclarer \
             l'exception dans COLONNES_JSON_D036 et docs/socles/MIGRATIONS.md) : {inconnues:?}"
        );
        let disparues: Vec<_> = declarees.iter().filter(|c| !trouvees.contains(c)).collect();
        assert!(disparues.is_empty(), "entrée(s) obsolète(s) dans COLONNES_JSON_D036 : {disparues:?}");
        for (t, c, cat, just) in COLONNES_JSON_D036 {
            assert!(["exception", "dette"].contains(cat), "{t}.{c} : catégorie {cat}");
            assert!(!just.is_empty(), "{t}.{c} : justification manquante");
        }
    }
}
