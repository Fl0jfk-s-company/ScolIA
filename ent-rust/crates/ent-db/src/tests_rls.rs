//! Socle 1 / C4 — RLS pilote (migration 100) : tests avec un rôle applicatif
//! **non propriétaire**, sans BYPASSRLS, dans la base locale de test. Un
//! superutilisateur contourne toujours la RLS : c'est pourquoi la connexion de
//! test habituelle (propriétaire) sert uniquement à préparer les données.
//! Sans `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::tenant_tx::{RlsMode, TenantTx};
use sqlx::postgres::PgPoolOptions;
use sqlx::{PgPool, Row};
use uuid::Uuid;

const ROLE: &str = "ent_rls_app";
const ROLE_PERMISSIF: &str = "ent_rls_app_permissif";

struct Env {
    admin: PgPool,
    app: PgPool,
    /// Rôle non propriétaire sans `app.rls_strict` de rôle (mode par défaut).
    app_permissif: PgPool,
    etab_a: Uuid,
    etab_b: Uuid,
    eleve: Uuid,
    user: Uuid,
    fiche_a: Uuid,
    fiche_b: Uuid,
}

async fn preparer() -> Option<Env> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let mut ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    ent.install_brain_p0();
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    let admin = PgPoolOptions::new()
        .max_connections(2)
        .connect(&url)
        .await
        .unwrap();

    // Rôle applicatif : ni propriétaire, ni BYPASSRLS, ni superutilisateur.
    sqlx::query(&format!(
        "DO $$ BEGIN CREATE ROLE {ROLE} LOGIN PASSWORD 'rls' NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE; \
         EXCEPTION WHEN duplicate_object THEN NULL; END $$"
    ))
    .execute(&admin)
    .await
    .unwrap();
    for sql in [
        format!("GRANT USAGE ON SCHEMA public TO {ROLE}"),
        format!("GRANT SELECT, INSERT, UPDATE, DELETE ON ent_fiche_sante, ent_psy_dossier TO {ROLE}"),
        // Fail-closed au niveau du rôle : toute connexion qui oublie TenantTx ne voit rien.
        format!("ALTER ROLE {ROLE} SET app.rls_strict = 'on'"),
        // Rôle applicatif « permissif » (mode par défaut, sans réglage strict de rôle).
        format!(
            "DO $$ BEGIN CREATE ROLE {ROLE_PERMISSIF} LOGIN PASSWORD 'rls' NOSUPERUSER NOBYPASSRLS NOCREATEDB NOCREATEROLE; \
             EXCEPTION WHEN duplicate_object THEN NULL; END $$"
        ),
        format!("GRANT USAGE ON SCHEMA public TO {ROLE_PERMISSIF}"),
    ] {
        sqlx::query(&sql).execute(&admin).await.unwrap();
    }
    // Rechiffrement (D3) : les deux rôles accèdent à toutes les tables chiffrées.
    for (table, _) in crate::champs_chiffres::CHAMPS_CHIFFRES {
        let sql = format!("GRANT SELECT, UPDATE ON {table} TO {ROLE}, {ROLE_PERMISSIF}");
        sqlx::query(&sql).execute(&admin).await.unwrap();
    }
    // Le rechiffrement liste les établissements dans deux tables sans RLS (contexte système nommé).
    for table in ["ent_etablissement", "ent_membership"] {
        let sql = format!("GRANT SELECT ON {table} TO {ROLE}, {ROLE_PERMISSIF}");
        sqlx::query(&sql).execute(&admin).await.unwrap();
    }
    // Connexion applicative = même base, autre rôle.
    let mut u = url::Url::parse(&url).unwrap();
    u.set_username(ROLE).unwrap();
    u.set_password(Some("rls")).unwrap();
    let app = PgPoolOptions::new()
        .max_connections(2)
        .connect(u.as_str())
        .await
        .unwrap();
    u.set_username(ROLE_PERMISSIF).unwrap();
    let app_permissif = PgPoolOptions::new()
        .max_connections(2)
        .connect(u.as_str())
        .await
        .unwrap();

    let (etab_a, etab_b) = (cast.etablissement_id, Uuid::new_v4());
    let (eleve, user) = (cast.eleve_lea_id, cast.direction.user_id);
    let (fiche_a, fiche_b) = (Uuid::new_v4(), Uuid::new_v4());
    // Une fiche par établissement pour le même élève (l'unicité est par établissement).
    sqlx::query("DELETE FROM ent_fiche_sante WHERE eleve_id = $1")
        .bind(eleve)
        .execute(&admin)
        .await
        .unwrap();
    for (id, etab, note) in [(fiche_a, etab_a, "note A"), (fiche_b, etab_b, "note B")] {
        sqlx::query(
            "INSERT INTO ent_fiche_sante (id, etablissement_id, eleve_id, note_confidentielle, updated_by_user_id) \
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id).bind(etab).bind(eleve).bind(note).bind(user)
        .execute(&admin).await.unwrap();
    }
    Some(Env {
        admin,
        app,
        app_permissif,
        etab_a,
        etab_b,
        eleve,
        user,
        fiche_a,
        fiche_b,
    })
}

async fn nettoyer(e: &Env) {
    sqlx::query("DELETE FROM ent_fiche_sante WHERE eleve_id = $1")
        .bind(e.eleve)
        .execute(&e.admin)
        .await
        .unwrap();
}

async fn compter(c: &mut sqlx::PgConnection) -> i64 {
    sqlx::query("SELECT count(*) FROM ent_fiche_sante")
        .fetch_one(c)
        .await
        .unwrap()
        .get(0)
}

#[tokio::test]
async fn rls_strict_sans_etablissement_ne_voit_rien() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    // Connexion « oubli de TenantTx » : variable absente + rôle strict -> 0 ligne.
    let mut c = e.app.acquire().await.unwrap();
    assert_eq!(compter(&mut c).await, 0);
    assert_eq!(
        sqlx::query("SELECT count(*) FROM ent_psy_dossier")
            .fetch_one(&mut *c)
            .await
            .unwrap()
            .get::<i64, _>(0),
        0
    );
    // Une écriture sans établissement est refusée (WITH CHECK).
    let r = sqlx::query(
        "INSERT INTO ent_fiche_sante (id, etablissement_id, eleve_id, updated_by_user_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(Uuid::new_v4()).bind(e.etab_a).bind(Uuid::new_v4()).bind(e.user)
    .execute(&mut *c).await;
    assert!(
        r.is_err(),
        "insertion sans app.etablissement_id doit être refusée"
    );
    // Une variable vide équivaut à absente.
    drop(c);
    let mut tx = e.app.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.etablissement_id', '', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(compter(&mut tx).await, 0);
    drop(tx);
    nettoyer(&e).await;
}

#[tokio::test]
async fn rls_strict_etablissement_pose_isole_lecture_ecriture() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    // Sans filtre applicatif sur etablissement_id : c'est la base qui isole.
    let mut a = TenantTx::begin_mode(&e.app, e.etab_a, RlsMode::Strict)
        .await
        .unwrap();
    assert_eq!(compter(&mut a).await, 1);
    let ids: Vec<Uuid> = sqlx::query("SELECT id FROM ent_fiche_sante")
        .fetch_all(&mut *a)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert_eq!(ids, vec![e.fiche_a]);
    // Lecture ciblée de la ligne de B : invisible.
    let vu: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_fiche_sante WHERE id = $1")
        .bind(e.fiche_b)
        .fetch_optional(&mut *a)
        .await
        .unwrap();
    assert!(vu.is_none());
    // Mise à jour de B depuis A : 0 ligne touchée ; de A : 1.
    let n = sqlx::query("UPDATE ent_fiche_sante SET note_confidentielle = 'piratée' WHERE id = $1")
        .bind(e.fiche_b)
        .execute(&mut *a)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(n, 0);
    let n = sqlx::query("UPDATE ent_fiche_sante SET allergies = 'noix' WHERE id = $1")
        .bind(e.fiche_a)
        .execute(&mut *a)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(n, 1);
    // Suppression de B depuis A : 0 ligne.
    let n = sqlx::query("DELETE FROM ent_fiche_sante WHERE id = $1")
        .bind(e.fiche_b)
        .execute(&mut *a)
        .await
        .unwrap()
        .rows_affected();
    assert_eq!(n, 0);
    a.commit().await.unwrap();

    // Insertion d'une ligne de B depuis A : refusée (WITH CHECK, 42501).
    let mut a = TenantTx::begin_mode(&e.app, e.etab_a, RlsMode::Strict)
        .await
        .unwrap();
    let r = sqlx::query(
        "INSERT INTO ent_fiche_sante (id, etablissement_id, eleve_id, updated_by_user_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(Uuid::new_v4()).bind(e.etab_b).bind(e.eleve).bind(e.user)
    .execute(&mut *a).await;
    let err = r.expect_err("insertion inter-établissement refusée");
    assert_eq!(
        err.as_database_error().and_then(|d| d.code()).as_deref(),
        Some("42501")
    );
    drop(a);

    // Symétrique : B voit sa ligne, pas celle de A ; A n'a pas été modifiée par B.
    let mut b = TenantTx::begin_mode(&e.app, e.etab_b, RlsMode::Strict)
        .await
        .unwrap();
    let notes: Vec<String> = sqlx::query("SELECT note_confidentielle FROM ent_fiche_sante")
        .fetch_all(&mut *b)
        .await
        .unwrap()
        .iter()
        .map(|r| r.get(0))
        .collect();
    assert_eq!(notes, vec!["note B".to_string()]);
    drop(b);
    // Vérité terrain côté propriétaire (contourne la RLS) : B intacte, A mise à jour.
    let rows = sqlx::query(
        "SELECT id, note_confidentielle, allergies FROM ent_fiche_sante WHERE eleve_id = $1",
    )
    .bind(e.eleve)
    .fetch_all(&e.admin)
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    for r in rows {
        let (id, note, all): (Uuid, String, String) = (r.get(0), r.get(1), r.get(2));
        if id == e.fiche_b {
            assert_eq!((note.as_str(), all.as_str()), ("note B", ""));
        } else {
            assert_eq!(all, "noix");
        }
    }

    // La variable est locale à la transaction : la connexion rendue au pool est « propre ».
    let mut c = e.app.acquire().await.unwrap();
    assert_eq!(compter(&mut c).await, 0);
    drop(c);
    nettoyer(&e).await;
}

#[tokio::test]
async fn rls_non_strict_sans_variable_reste_permissive() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    // Mode « permissif » (comportement actuel tant que le mode strict n'est pas posé).
    let mut tx = e.app.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.rls_strict', 'off', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert!(
        compter(&mut tx).await >= 2,
        "permissif : les deux établissements visibles"
    );
    drop(tx);
    // Même en permissif, une variable posée filtre.
    let mut tx = TenantTx::begin_mode(&e.app, e.etab_b, RlsMode::Permissif)
        .await
        .unwrap();
    sqlx::query("SELECT set_config('app.rls_strict', 'off', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    assert_eq!(compter(&mut tx).await, 1);
    drop(tx);
    nettoyer(&e).await;
}

#[tokio::test]
async fn rls_mode_off_ne_pose_rien() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let mut tx = TenantTx::begin_mode(&e.app, e.etab_a, RlsMode::Off)
        .await
        .unwrap();
    let v: Option<String> = sqlx::query("SELECT current_setting('app.etablissement_id', true)")
        .fetch_one(&mut *tx)
        .await
        .unwrap()
        .get(0);
    assert!(v.unwrap_or_default().is_empty());
    drop(tx);
    nettoyer(&e).await;
}

#[tokio::test]
async fn rls_politiques_presentes_et_forcees() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let n: i64 = sqlx::query(
        "SELECT count(*) FROM pg_class c JOIN pg_policies p ON p.tablename = c.relname \
         WHERE c.relrowsecurity AND c.relforcerowsecurity AND NOT c.relispartition AND p.policyname = 'ent_rls_etablissement'",
    )
    .fetch_one(&e.admin).await.unwrap().get(0);
    // 22 tables pilotes (migration 100) + 17 finances (S2-9, 206) + 6 santé/accompagnement (S2-11, 215)
    // + 2 identité versionnée (E2) + 15 des lots E3 et E4 + 2 du socle 5 (S0 archive, S1 membres de cours)
    // + 5 du lot E5 (paramétrage par champ et propositions) + 6 du lot E6 (confidentialité,
    // doublons, fusions) + 9 du socle 6 (P1 : agents, engagements, suspensions, fonctions et
    // catalogue, disciplines, qualifications, contacts d'urgence, identifiants) + 7 du lot S2 du
    // socle 5 (profil, paramètres, journal de structure, bâtiments, lieux, disponibilités,
    // indisponibilités) + 11 du lot S5 (offre, cibles, groupes, règles, incompatibilités,
    // prérequis ; enseignements suivis, historique, reprise, à traiter) + 5 du lot S3 (événements
    // du calendrier, cibles, règle de semaines, semaines, historique des fermetures) + 2 du lot S4
    // (cours, services à traiter à la reprise) + 5 du lot S7 (périodisations et cibles, grilles, cibles
    // et créneaux de grille) + 2 du lot P2
    // (casquettes, invitations) + 18 du socle 21 (V0 : évaluations, conseil, bulletins,
    // compétences, journal des périodes, archive des doublons) + 17 de la messagerie et de la
    // communication (M0a, migration 480 : fils, messages, accusés, pièces, modèles, carnet,
    // annonces, notifications, campagnes, rencontres, formulaires) + 1 du lot P3 (interventions
    // de service) + 1 du registre des objets stockés (migration 500, PRA E5) + 4 du lot D-036
    // (droits de délégation et leurs cibles, résolutions d'inscription, détail des signalements d'assiduité)
    // + 4 du lot P4 (missions, périmètres, types, cibles d'attribution) + 150 des lots RLS 580–587 (élèves et responsables, santé et assiduité, finances, communication,
    // vie scolaire, évaluations, inscriptions, structure et accès : tests_rls_lots.rs) + 2 de la
    // messagerie (M0b, migration 481 : réglage de la plage calme, décisions sur les liens à vérifier)
    // + 9 du socle 42 (lot V0a, migrations 640–642 : sortie, série et exclusions, public, étapes, journal,
    // participants et leur fil, encadrants) + 5 du lot V0b (migration 643 : versions de budget, lignes,
    // prix annoncé figé, rappels, documents émis) + 10 du lot D-036 2 (migrations 662, 665, 666, 667 : semaine type, plages de joignabilité, tables de fusion)
    // + 11 du lot V0c (migration 644 : prestataires, catégories, adresses, réglage, courrier entrant et pièces,
    // devis, signatures, commandes, envois, avenants).
    // + 4 de la messagerie (M1, migration 482 : versions de message, élèves d'un fil, participants,
    // rapport de reprise) + 1 de M2 (migration 484 : historique des réglages)
    // + 11 de M3 (migrations 485 et 486 : boîtes, missions, horaires, désignations, astreintes, traitements,
    // étiquettes, notes internes, transferts, messages téléphoniques) + 3 de M4 (migration 487 : lots, brouillons).
    // + 9 du socle 10 (migration 452 : versions, périmètre, besoins, pièces, placements, lieux de placement, lieux, intervenants et fusions de séance).
    // + 7 du socle 29 (lot P2, migrations 2580–2582 : index des tâches, destinataires, clés d'idempotence, journal, prises en charge, états personnels, réglages).
    // + 9 du socle 41 (internat, migrations 2820–2823 : faits de présence, paramètres, types d'appel,
    // zones, lits, séjours, rythmes, dérogations, interdictions de contact).
    // + 10 du socle 19 (AG0 : fil des faits de rendez-vous ; AG1 : types, séries, jours, événements, audience,
    // participants, coupon et réponses, journal).
    // + 3 du socle 19 (AG3, migration 2386 : règles par salle, réservations, faits de réservation).
    // + 6 du socle 39 (lots ST1 a, migrations 2781-2782 : paramètres, dispositifs activés, sites, contacts, périodes et leurs publics).
    // + 9 du socle 12 (AS1 et AS2, migrations 2241–2243 : motifs et leurs versions, règle datée, activités
    // appelées, historique des lignes d'appel, délégations, situations, textes et versions de situation).
    // + 13 du socle 15 (A0 : archives de levée d'exception et de déplacement ; A1 : natures, activation,
    // paramètres, règles de circuit, absences, plages, circuit figé, décisions, journal, arrêts, décisions externes).
    // + 41 du socle 20 (lot C1, migrations 2401–2412 : tables `ent_cdt_*` du modèle du cahier de textes et quarantaine de reprise)
    // + 2 du lot C3 (migration 2414 : abonnement au calendrier, envoi unique du résumé hebdomadaire).
    // + 2 du lot C5 (migration 2416 : pannes déclarées, relances des non-rendus).
    // + 1 du lot C7 (migration 2418 : réglages d'affichage de l'élève).
    // + 5 du lot C8 (migration 2407 : accès d'inspection, cours ouverts, historique, exports figés, journal de clôture)
    // + 3 du lot C9 (migration 2408 : progressions, étapes, partages).
    // + 2 du lot C6 (migration 2417 : décisions sur les copies en attente d'une suppléance, simulation du port d'aménagements du socle 35).
    // + 7 du socle 29 (lot P2, migrations 2580–2582 : index des tâches, journal des prises, réglages).
    // + 4 du socle 15 (A2, migration 2303 : pièces, lectures de pièces, fil de messages, gels de conservation).
    // + 2 du socle 15 (A3, migration 2304 : impacts et réponses).
    // + 5 du socle N1 (lot N1-0, migration 3040 : demandes, valeurs typées, faits, échéances, numérotation).
    // + 1 du socle 15 (A4, migration 2305 : sollicitations).
    // + 4 du socle 12 (AS3, migration 2244 : épisodes, séances, états, rapprochement des déclarations).
    // + 4 du socle 12 (AS3, migration 2245 : justificatifs, lectures de pièces, propositions, demandes).
    // + 7 du socle 8 (N1, migrations 3800–3802 : paramètres, réglage par nature, avis, paramètres d'avis, destinataires, remises, résumés).
    // + 3 du socle 8 (N2, migration 3808 : gels, liens nominatifs, tâches « à prévenir autrement »).
    // + 2 du socle 8 (N3, migration 3803 : préférences par catégorie, réglage de la personne).
    // + 9 du socle N1 (lot N1-1, migrations 3042–3043 : files, membres calculés, paliers, réponses types, natures, publics, routage, repli RH, journal des réglages).
    // + 7 du socle N1 (lot N1-2 : migration 3044 = messages, pièces, abonnés ; migration 3045 = consultations, partages, liens, personnes visées).
    // + 16 du socle N1 (lot N1-3 : migration 3046 = 8 tables HSE ; migration 3047 = 8 tables de reprographie).
    // + 6 du socle N1 (lot N1-5 : migration 3048 = lot, correspondances, demandeurs, propositions de la reprise ; migration 3049 = guichet et son journal).
    // + 4 du socle 12 (AS4, migration 2246 : demi-journées matérialisées, arrêt du mois, décompte figé, rectifications).
    // + 16 du socle 32 (ET0 : migration 2640 = quotas, occupations, réservations ; ET1 : 2641 = espaces, ancrages, membres ajoutés,
    //   membres exclus, rôles calculés ; 2642 = dossiers, éléments, versions, figeages, dérivés, envois ; 2643 = partages, journal).
    // + 4 du socle 12 (AS5, migrations 2247 à 2249 : relances, contacts, avis par demi-journée, courriers).
    // + 2 du socle 12 (AS14b-bis, migrations 2254 et 2255 : réglage de bascule, disposition du tableau de bord).
    // + 4 du socle 12 (AS6, migrations 2250 à 2253 : alertes, drapeau de vigilance, substitutions à l'appel, décisions « prévenir maintenant »).
    // + 2 du socle 15 (A5, migration 2306 : demandes de suppléance, état du remplacement).
    // + 5 du socle 15 (A6, migration 2307 : plan RCD, comptes rendus, engagements, remontées et leurs lignes).
    // + 6 du socle 15 (A7, migrations 2308 et 2310 : heures, faits sur une heure, états mensuels, lignes, éléments de paie, suivi DSN).
    // + 2 du socle 15 (A8, migration 2309 : rattrapages dus, créneaux de rattrapage).
    // + 1 du socle 29 (lot P5, migration 2585 : compteur journalier de recherches, volatile).
    // + 3 du socle 6 (P5, migration 358 : types, équipes et membres) ; + 1 du socle 6 (P6, migration 359 : habilitations de signature).
    // + 1 du socle 5 (S6, migration 339 : classes d'origine des groupes).
    // + 14 du socle 7 (lot D2, migrations 3700–3703 : entités, identifiants, familles, identité, paramétrage et textes des natures ;
    // documents, versions, données figées, exemplaires ; compteurs ; mises à disposition, consultations, journal).
    // + 3 du socle 7 (lot D5, migration 3704 : demandes de pièces, pièces déposées, décisions).
    // + 9 du socle 7 (lot D6, migration 3705 : menu des modes, horodatage par nature, service d'horodatage, circuits, signataires, modes des
    // signataires, défis, signatures chaînées, relevé d'horodatage).
    // + 3 du socle 27 (G1, migration 2541 : gouvernance et DPO, règles de conservation, journal des règles).
    // + 8 du socle 27 (G2, migrations 2542–2543 : fiches, versions, écarts, destinataires externes, mentions, documents,
    // objections et sous-traitants locaux ; les 4 tables de plateforme n'ont pas d'établissement donc pas de RLS).
    // + 4 du socle 10 (T3, migration 445 : lots, cibles de lot, modifications, motifs internes ; RLS en 453).
    // + 1 du socle 10 (T4, migration 447 : journal de localisation ; RLS en 454).
    // + 7 du socle 18 (lot FO1, migrations 2361–2363 : objets d'accord, usages, versions, usages couverts, décisions, usages
    // décidés, journal ; le catalogue de référence et ses usages sont globaux, sans établissement donc sans RLS).
    // + 15 du socle 42 (lot V0d : migration 645 = commande de restauration, lignes, attributions, convives externes, avis, clés de réponse ;
    // migration 646 = journal de voyage, délégués, publications, photos, marquage des élèves, liens nominatifs ; migration 647 = séjours repris,
    // participants de la reprise, écarts) + 6 du lot V1 (migration 648 = campagne, exigences, faits de signature, relances ; migration 649 = transmissions, champs).
    // + 3 du socle 10 (T5, migration 449 : journal des versions, versions individuelles et leurs lignes ; RLS en 455).
    // + 5 du socle 28 (lot R2, migrations 2564–2565 : exécutions de reprise, comptes, refus, lignes à décider, correspondance).
    // + 6 du socle 28 (lot R3, migration 2567 : propositions, candidats, raisons, décisions, raisons de décision, synonymes).
    // + 18 du socle 18 (lots FO2 et FO3, migrations 2364–2367 : 11 tables du moteur de formulaires (formulaire, co-auteurs, version,
    // section, question, option, ligne, condition, critère d'audience, correction, journal), 3 de réponse (cible, soumission, valeur),
    // 2 d'accord (désaccord, objet par source) et 2 de preuve (lien de document, preuve)).
    // + 14 du socle 42 (lot V2a, migrations 650–651 : réglages, parts, plans, versements, frais réels, avoirs proposés ; bordereaux, lignes,
    // remises, réceptions de lignes, acomptes fournisseurs, exports, ouvertures nominatives, accès nominatifs).
    // + 8 du socle 24 (lots F1 et F2, migrations 521–522 : journal financier ; entité de facturation, compte débiteur, désignation,
    // prise en charge, tâche, conséquence, rapport de reprise).
    // + 3 de la messagerie (lots M5 et M6, migrations 488–489 : journal des téléchargements de pièces, cartes
    // « document », « lu jusqu'à » par participant).
    // + 2 du socle 21 (lot V3, migration 471 : journal des publications et journal des imports) ;
    // + 31 du socle 21 (lot V1 et correctifs de revue, migrations 461–467 ; la 31e : journal des modifications d'une évaluation : règles et historique, coefficients de matière et de sous-matière, natures ;
    // évaluations, communes, restrictions, barème détaillé ; états de période, transitions, rattrapages autorisés, instantanés et
    // leurs lignes ; résultats, historique, détail par exercice, moyennes statuées ; appréciations, historique, banque de phrases ;
    // demandes de correction et de révision, consultations, résultats externes, enseignements externes, moyennes externes ;
    // exécutions, comptes et lignes du rapport de reprise).
    // + 13 du socle 41, lot I2 (migration 2824 : nuits exceptionnelles, retraits, listes de chambres, appels et leur liste figée,
    // procédures, cas et leurs étapes, transmission, rappels, journal des lectures sensibles).
    // + 6 du socle 42 (lot V3, migrations 653–654 : demandes d'argent et leurs issues, aides, reports de versement,
    // retraits d'internat posés pour un séjour et leur fin).
    // + 5 du socle 41, lot I3 (migration 2826 : types de sortie, correspondants, absences annoncées, sorties individuelles,
    // journal des faits de l'absence, de la sortie et du correspondant).
    // + 2 du socle 21 (lot V3, migration 471 : journal des publications et journal des imports).
    // + 4 du socle 21 (lot V4, migration 475 : dispenses (port 34 simulé), indisponibilités d'AESH (simulées), convocations de
    // rattrapage, historique des convocations).
    // + 8 du socle 24 (lot F3, migration 523 : versions de grille, tranches de quotient, familles types et leurs enfants,
    // simulations, règles de hausse, effectifs prévus, historique des calculs d'une simulation).
    // + 6 du socle 42 (lot V3, migrations 653-654 : aides, reports, annulations, retraits d'internat).
    // + 1 du socle 21 (lot V5, migration 477 : journal des moyennes externes).
    // + 8 du socle 3, lot I5 (migration 313 : avis, déports, commissions et leurs dossiers, propositions de place, conditions
    // par campagne et par dossier, journal des levées de condition).
    // + 8 du socle 20 (lots C8 et C9, migrations 2407-2408 : visa, inspection, exports, clôtures, progressions).
    // + 6 du socle 41, lot I4 (migration 2828 : réglages de vie quotidienne, sorties de groupe, accompagnateurs, participants,
    // accords hors ligne, journal des faits) + 10 (migration 2829 : catalogue et faits de liaison, journal de liaison,
    // événements, participants, compléments, temps du soir, inscriptions, préoccupations, vigilances).
    // + 1 du socle 16 (passe 2 de la contre-revue E1, migration 492 : jetons de la garde d'annulation).
    // + 1 du socle 42 (V3 suites, migration 655 : refus de la règle « jamais pour son propre enfant »).
    // + 2 du socle 42 (V3b suites, migration 656 : contournement tracé de la règle « sortie entière » et ses faits).
    // + 1 du socle 11 (MB1, migration 2227 : registre d'idempotence des écritures).
    // + 5 du socle 27, lot G3a (migration 2544 : demandes, droits demandés, identité, journal, compteur de numéros).
    // + 6 du socle 21, lot V14 (migration 701 : dépôts et bulletins du logiciel tiers, destinataires, journal, exports
    // d'assiduité, bandeau « où sont les notes »).
    // + 3 du socle 21, lot V6 (migration 702 : mots interdits, remarques de relecture, corrections après la fenêtre).
    // + 3 du socle 21, lot V8 (migration 704 : appréciations de l'instantané, réouvertures, relances).
    // + 1 du socle 21, lot V10 (migration 705 : journal des consultations de statistiques).
    // + 2 du socle 21, lot V11 (migration 706 : suites humaines des alertes, journal des consultations des alertes).
    // + 5 du socle 21, lot V4b (migration 708 : séances de rattrapage, inscriptions, sujets, destinataires, partages).
    // + 2 du socle 21, lot V16 (migration 709 : relances des organismes externes, journal des enseignements externes).
    // + 2 du socle 14, lot AC0 (migration 2280 : visites, journal des lectures).
    // + 2 du socle 41, palier I5 (migration 710 : exercices de nuit, rappels émis).
    // + 6 du socle 27, palier G9 (migration 715 : questionnaire, AIPD, critères, fiches liées, revue annuelle, points).
    // + 7 du socle 41, palier I8 (migrations 711 : campagne, jours, créneaux fermés, réservations ; 712 : vœux, séparations, clôture).
    // + 11 du socle 21, lot V15 (migration 717 : contrôles, programmations, destinataires figés, lots, duplicata,
    // recherches d'archives, registres, dossiers de transfert).
    // + 1 de l'ENT (rétabli : le compte du lot G3b l'avait absorbé) ; + 5 du socle 27, lot G3b (migration 2545 : réglages et leur journal, sujets, extraits, sections d'extrait) ; +1 au lot G3b-2 (marquages d'extrait) ; +9 au lot G3b-3 (fichiers, remises, défis, téléchargements, clôtures et leurs éléments, sections et refus, redirections).
    // + 4 du socle 27, lot G4-1 (migration 2546 : traces d'accès — le parent partitionné seul, ses partitions mensuelles ne sont
    // pas comptées : le test `chaque_partition_est_couverte_par_son_parent` les vérifie une à une —, motifs, contrôles, alertes).
    // + 1 des suites du palier G3b + G4 (migration 2546 : reprise du balayage des alertes d'accès, `acc_balayage`).
    // + 8 du socle 27, palier G5 (migration 2547 : compteur, violations, catégories, mesures, notifications CNIL,
    // personnes concernées, chronologie, rattachements aux violations de la plateforme).
    // + 3 du transverse « individu » (migration 279 : liens d'individu, déclarations, propositions écartées).
    // + 1 du socle 13 (lot D0, migration 719 : registre sans texte des effacements R511-13 IV).
    // + 9 du socle 20, lot C10 (migration 713 : exercices, questions, choix, réponses attendues, liens aux travaux,
    //   tentatives, réponses, éléments, journal des corrections).
    // + 2 du socle 34, lot S0 (migration 720 : corrections des passages, versions figées du PAI).
    // + 12 du socle 13, lot D1 (migrations 2262 : profil, catégories, compteurs, journal, observations ; 2263 : incidents,
    //   catégories d'incident, impliqués, suites, pièces, rapports demandés, textes famille).
    // + 8 du socle 13, lot D2 (migration 2264 : types de punition, punitions, gabarits, séances et affectations de retenue,
    //   exclusions de cours, confiscations, contestations).
    // + 13 du socle 13, lot D3 (migrations 2265 : procédures, incidents visés, destinataires, pièces, exemplaires,
    //   défense, mesures conservatoires, sanctions, demandes ; 2275 : bordereaux, pièces occultées, choix des parents
    //   d'un majeur, demandes de saisine).
    // + 10 du socle 13, lot D4 (migrations 2266 : structures, alternatives, responsabilisations et leurs heures,
    //   révocations de sursis, états attendus ; 2276 : jours d'exclusion, suspensions d'accès, accueils, remises).
    // + 5 du socle 13, lot D7 (migration 2269 : gels, demandes d'effacement, termes de scolarité, archive chiffrée,
    //   contestations des faits).
    // + 7 du socle 13, lot D5 (migration 2267 : membres de l'instance, séances, procédures inscrites, sièges,
    //   auditions, votes, recours).
    // + 9 du socle 13, lot D8 (migration 2270 : compteur éducatif, types de mesure, suivis, équipes, entrées, mesures, membres,
    //   séances et cas de commission éducative).
    // + 9 du socle 13, lot D9 (migration 2271 : signalements, situations, personnes, référents, étapes, mesures de
    //   protection, éloignements, liens vers les suites, transmissions).
    // + 5 du socle 13, lot D10 (migration 2272 : règles de vigilance, alertes et leurs faits, suivi d'un élève par un
    //   adulte, signalements externes).
    // + 1 du socle 13, lot D13 (migration 2273 : correspondance de reprise).
    // − 14 du socle 13, lot D14 (migration 2279 : anciennes tables de la discipline et correspondance de reprise retirées).
    // + 6 du socle 34, lot S1 (migration 721 : niveaux, attestations, journal de configuration, cercle, accès, majorité).
    // + 4 du socle 34, lot S2a (migration 6410 : fermetures, mouvements, corrections, mesures).
    // + 3 du socle 34, lot S2b (migration 6411 : appels à la famille, remises, présentations refusées).
    // + 8 du socle 34, lot S2c (migration 6412 : consignes et audiences, trousses, journal, inventaires et manques,
    // protocoles et versions).
    // + 6 du socle 34, lot S3a (migration 6413 : PAI, versions, consignes de version, signatures, oppositions,
    // ordonnances).
    // + 2 du socle 34, lot S3b (migration 6414 : reconductions provisoires, adultes formés).
    // + 1 du socle 34, lot S4 (migration 6415 : inaptitudes à l'EPS).
    // + 3 du socle 34, lot S7-min (migration 6416 : trousses emportées, fiches hors ligne, clôture du volet).
    // + 5 du socle 35, lot IN1 (migration 6417 : réglages, référents, invités, élèves invités, journal des accès).
    // + 4 du socle 35, lot IN2a (migration 6418 : dossiers, étapes, besoins signalés, avis).
    // + 3 du socle 35, lot IN2b (migration 6419 : versions, mesures de version, signatures).
    // + 3 du socle 35, lot IN3b (migration 6421 : lectures, applications, signalements de mesures).
    // + 3 du socle 35, lot IN4a (migration 6422 : accompagnements, plages, notes d'accompagnement).
    // + 4 du socle 35, lot IN5a (migration 6423 : réunions, convoqués, décisions, comptes rendus).
    // + 2 du socle 35, lot IN5b (migration 6424 : demandes de bilans, bilans de réunion).
    // + 1 du socle 35, lot IN7a (migration 6425 : objectifs de PPRE).
    // + 2 du socle 35, lot IN7b (migration 6426 : tutorats, rencontres).
    // + 5 du socle 35, lot IN8a (migration 6427 : dispositifs collectifs, appartenances, inclusions, bilans, positionnements).
    // + 1 du socle 35, lot IN11b (migration 6428 : retours de l'élève sur ses mesures).
    // + 3 du socle 35, lot IN6 (migration 6429 : campagnes d'examens, demandes, mesures demandées).
    // + 3 du socle 35, lot IN9 (migration 6430 : dossiers de liaison, mesures, réponses).
    // + 3 du socle 6, lot P10 (migration 6432 : revues des accès, lignes, constats).
    // + 1 du socle 6, lot P7 (migration 6433 : départs d'agents).
    // + 1 du socle 35, lot IN8b suite (migration 6434 : modèles de documents traduits).
    // + 1 du socle 42, lot V7a (migration 730 : répercussions du cœur sur les séjours).
    // + 1 du socle 22, lot C0 (migration 2440 : journal des positionnements remplacés).
    // + 1 du socle 40, lot R0 (migration 2802 : journal des lectures de consignes alimentaires).
    // + 7 du socle 22, lot C1 (migrations 2442 et 2443 : paramètres de l'année et leur journal ; référentiels, versions, éléments,
    // niveaux concernés, journal des gestes).
    // + 2 du socle 22, lot C2a (migration 2444 : positionnements, historique des valeurs remplacées).
    // + 2 du socle 22, lot C3a (migration 2446 : synthèses de période et leur historique).
    // + 4 du socle 40, lot R5 (migration 2809 : menus, versions, options, lignes).
    // + 3 du socle 40, lot R5 (migration 2808 : plats, déclarations d'allergènes, labels).
    // + 3 du socle 40, lot R1 (migrations 2803 et 2804 : points de service, formules, non-repas).
    // + 2 du socle 14, lot AC0 (migration 2280 : visites, journal des lectures).
    // + 3 du socle 7, lot D10 (migration 3708 : compteurs, courriers, suivi du registre du courrier).
    // + 6 du socle 33, lot VI1a (migration 2660 : réglages, salles, sessions, invités, participations, journal de la visio).
    // + 6 du socle 23, lot B1 (migration 2461 : mentions, séries, conseils, transitions, délégations, participants).
    // + 5 du socle 23, lot B3 (migration 2463 : examens, mentions d'examen, historique, historique des mentions, délégués sortis).
    // + 2 du socle 23, lot B2 (migration 2462 : avis des professeurs et notes au président, élèves à discuter).
    // + 1 du socle 14, lot AC2 (migration 2281 : remises d'élèves).
    // + 2 du socle 49, lot RH1b (migration 2982 : pièces attendues, pièces déposées au dossier).
    // + 2 du socle 51, lot PBA1 (migration 3020 : périodes de statut d'apprenant, journal en ajout seul).
    // + 2 du socle 48, lot CG0 (migration 2960 : compteur d'export persisté, tiers lisibles).
    // + 5 du socle 51, lot PBA5 (migration 3026 : boursiers, dispenses, demandes de justificatif, liste CROUS et ses lignes).
    // + 1 du socle 47, lot PI0 (migration 2940 : journal des lectures du copilote).
    // + 3 du socle 47, lot PI1 (migration 2942 : paramètres d'indicateur, périodes, modalités ; le catalogue 2941 est global, sans RLS).
    // + 1 du socle 47, lot PI1 (migration 2945 : journal des changements de paramètre d'indicateur).
    // + 3 du socle 51, lot PBA6 (migration 3027 : calendriers d'alternance, jours, exceptions individuelles).
    // + 6 du socle 51 : PBA6 (3029 : trace des exceptions) et PBA7 (3030 : contrats, faits, maîtres, liens, accès).
    // + 5 du socle 47, lot PI3 (migrations 2943 et 2944 : calculs, valeurs, file à recalculer, instantanés figés).
    // + 12 du socle 48, lot CG1 (migrations 2961 à 2964 : entité, exercices, périodes, plan, journaux, tiers, compteurs, gestes, schémas, écritures).
    // + 3 du socle 48, lot CG1 (suite) (migration 2965 : axes, sections, répartition analytique des lignes).
    // + 2 du socle 48, lot CG2 (migration 2966 : budgets en versions, lignes budgétaires).
    // + 5 du socle 30, lot CH1 (migration 2600 : réglage, fournisseurs autorisés, tâches ouvertes, ouverture, langues de l'IA).
    // + 3 du socle 30, lot CH2 (migration 2601 : journal de l'IA et ses lignes filles).
    assert_eq!(
        n,
        3 + 3 + 22
            + 17
            + 6
            + 2
            + 15
            + 2
            + 5
            + 6
            + 9
            + 7
            + 11
            + 5
            + 5
            + 2
            + 2
            + 18
            + 17
            + 1
            + 1
            + 4
            + 4
            + 150
            + 2
            + 9
            + 5
            + 10
            + 11
            + 4
            + 1
            + 9
            + 9
            + 6
            + 10
            + 9
            + 3
            + 13
            + 41
            + 7
            + 4
            + 2
            + 5
            + 1
            + 4
            + 4
            + 9
            + 4
            + 2
            + 7
            + 5
            + 8
            + 8
            + 6
            + 1
            + 6
            + 3
            + 1
            + 14
            + 3
            + 8
            + 4
            + 1
            + 1
            + 2
            + 7
            + 3
            + 2
            + 14
            + 3
            + 2
            + 2
            + 2
            + 1
            + 7
            + 15
            + 6
            + 4
            + 3
            + 4
            + 2
            + 5
            + 6
            + 9
            + 5
            + 16
            + 18
            + 5
            + 1
            + 1
            + 7
            + 14
            + 3
            + 31
            + 13
            + 5
            + 2
            + 2
            + 4
            + 8
            + 1
            + 6
            + 8
            + 6
            + 10
            + 5
            + 3
            + 1
            + 1
            + 2
            + 5
            + 1
            + 6
            + 3
            + 3
            + 1
            + 2
            + 5
            + 2
            + 2
            + 6
            + 7
            + 11
            + 5
            + 1
            + 9
            + 6
            + 1
            + 8
            + 3
            + 1
            + 9
            + 2
            + 12
            + 8
            + 13
            + 10
            + 5
            + 7
            + 9
            + 9
            + 5
            + 1
            - 14
            + 6
            + 4
            + 3
            + 8
            + 6
            + 2
            + 1
            + 3
            + 5
            + 4
            + 3
            + 3
            + 3
            + 4
            + 2
            + 1
            + 2
            + 5
            + 1
            + 3
            + 3
            + 3
            + 1
            + 1
            + 1
            + 1
            + 1
            + 7
            + 2
            + 2
            + 3
            + 2
            + 3
            + 4
            + 6
            + 3
            + 6
            + 1
            + 2
            + 5
            + 4
            + 2
            + 3
            + 3
            + 2
            + 5
            + 1
            + 4
            + 3
            + 6
            + 5
            + 1
            + 2
            + 5
            + 2
            + 12
            + 1
            + 3
            + 2
            + 9
            + 5,
        "tables avec RLS activée et forcée"
    );
    // + 3 du socle 26, lot B0 (migration 2610 : campagnes, dossiers de bourse, historique en ajout seul).
    // + 2 du socle 44, lot M4 (migration 4402 : inventaires, pointages).
    // + 1 du socle 44, lot M3 (migration 4401 : réservations de matériel mobile).
    // + 5 du socle 44, lot M1 (migration 4400 : biens, prêts, journal, demandes d'intervention et leur suivi).
    // + 9 du socle 9, lot X1b (migrations 3900–3902 : profil, degrés, connecteurs, canaux ; réceptions, lots, étapes ; enregistrements, rejets).
    // Le rôle de test n'est ni propriétaire ni contournement.
    let (bypass, sup): (bool, bool) =
        sqlx::query_as("SELECT rolbypassrls, rolsuper FROM pg_roles WHERE rolname = $1")
            .bind(ROLE)
            .fetch_one(&e.admin)
            .await
            .unwrap();
    assert!(!bypass && !sup);
    nettoyer(&e).await;
}

#[tokio::test]
async fn role_applicatif_ne_peut_pas_desactiver_le_trigger_du_journal() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    // Non propriétaire : ni DDL, ni désactivation du trigger d'ajout seul.
    for sql in [
        "ALTER TABLE ent_journal_modif DISABLE TRIGGER ent_journal_modif_ajout_seul_trg",
        "ALTER TABLE ent_fiche_sante DISABLE ROW LEVEL SECURITY",
        "DROP POLICY ent_rls_etablissement ON ent_fiche_sante",
    ] {
        let err = sqlx::query(sql).execute(&e.app).await.expect_err(sql);
        assert_eq!(
            err.as_database_error().and_then(|d| d.code()).as_deref(),
            Some("42501"),
            "{sql}"
        );
    }
    nettoyer(&e).await;
}

#[tokio::test]
async fn migrations_via_url_proprietaire_dediee() {
    let Some(url) = std::env::var("ENT_DATABASE_URL").ok() else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let ent = PgEnt::connect(&url).await.expect("connect");
    // Variable absente / vide : comportement historique.
    std::env::remove_var("ENT_DATABASE_MIGRATION_URL");
    ent.migrate().await.expect("migrate sans URL dédiée");
    std::env::set_var("ENT_DATABASE_MIGRATION_URL", "  ");
    ent.migrate().await.expect("migrate URL vide");
    // URL propriétaire locale : utilisée.
    std::env::set_var("ENT_DATABASE_MIGRATION_URL", &url);
    let ok = ent.migrate().await;
    // Hôte distant refusé (garde-fou), jamais de connexion.
    std::env::set_var(
        "ENT_DATABASE_MIGRATION_URL",
        "postgres://u:p@51.158.57.80:5432/db",
    );
    let ko = ent.migrate().await;
    std::env::remove_var("ENT_DATABASE_MIGRATION_URL");
    ok.expect("migrate via URL propriétaire");
    assert!(matches!(ko, Err(EntDbError::Url(_))));
}

/// Valeur brute stockée (vérité terrain côté propriétaire, contourne la RLS).
async fn brut_fiche(e: &Env, id: Uuid) -> (String, String) {
    let r = sqlx::query("SELECT note_confidentielle, allergies FROM ent_fiche_sante WHERE id = $1")
        .bind(id)
        .fetch_one(&e.admin)
        .await
        .unwrap();
    (r.get(0), r.get(1))
}

/// Fusion C4 + D3 : les dépôts santé et psy, sous rôle non propriétaire en mode
/// strict, lisent l'id existant, scellent et écrivent dans la même `TenantTx`.
#[tokio::test]
async fn rls_strict_depots_sante_psy_chiffrent_avec_l_id_stocke() {
    use crate::infirmerie_repo::PgInfirmerieRepo;
    use crate::psy_repo::PgPsyRepo;
    use domain_eleve::{DossierPsy, FicheSante};
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    crate::tenant_tx::forcer_mode_test(Some(RlsMode::Strict));
    let sante = PgInfirmerieRepo::new(e.app.clone());
    let maintenant = chrono::Utc::now();
    let fiche = |etab: Uuid, note: &str| FicheSante {
        id: Uuid::new_v4(), // différent de l'id stocké : le dépôt doit reprendre ce dernier
        etablissement_id: etab,
        eleve_id: e.eleve,
        allergies: "arachides".into(),
        traitements: String::new(),
        contre_indications: String::new(),
        pai_actif: false,
        medecin_nom: Some("Dr Martin".into()),
        urgence_tel: None,
        note_confidentielle: note.into(),
        updated_by_user_id: e.user,
        updated_at: maintenant,
    };
    // Mise à jour de la fiche existante de A (pré-lecture sous RLS -> id stocké).
    let f = sante
        .upsert_fiche(&fiche(e.etab_a, "secret A"))
        .await
        .expect("upsert A");
    assert_eq!(f.id, e.fiche_a);
    let (note, all) = brut_fiche(&e, e.fiche_a).await;
    assert!(
        note.starts_with("enc:v1:") && all.starts_with("enc:v1:"),
        "scellé en base"
    );
    let relu = sante
        .get_fiche(e.etab_a, e.eleve)
        .await
        .unwrap()
        .expect("relue");
    assert_eq!(
        (relu.id, relu.note_confidentielle.as_str()),
        (e.fiche_a, "secret A")
    );
    // La fiche de B est restée intacte (en clair hérité) ; B la relit avec son id.
    assert_eq!(brut_fiche(&e, e.fiche_b).await.0, "note B");
    let f = sante
        .upsert_fiche(&fiche(e.etab_b, "secret B"))
        .await
        .expect("upsert B");
    assert_eq!(f.id, e.fiche_b);
    let relu = sante
        .get_fiche(e.etab_b, e.eleve)
        .await
        .unwrap()
        .expect("relue B");
    assert_eq!(relu.note_confidentielle, "secret B");

    // Dossier psy : création puis mise à jour avec un autre id proposé.
    let psy = PgPsyRepo::new(e.app.clone());
    sqlx::query("DELETE FROM ent_psy_dossier WHERE eleve_id = $1")
        .bind(e.eleve)
        .execute(&e.admin)
        .await
        .unwrap();
    let dossier = |note: &str| DossierPsy {
        id: Uuid::new_v4(),
        etablissement_id: e.etab_a,
        eleve_id: e.eleve,
        axes_suivi: "axes".into(),
        contacts_externes: "CMP".into(),
        note_confidentielle: note.into(),
        suivi_actif: true,
        signale_famille: false,
        updated_by_user_id: e.user,
        updated_at: maintenant,
    };
    let d1 = psy.upsert_dossier(&dossier("n1")).await.expect("création");
    let d2 = psy
        .upsert_dossier(&dossier("n2"))
        .await
        .expect("mise à jour");
    assert_eq!(d1.id, d2.id, "id de ligne conservé");
    let relu = psy
        .get_dossier(e.etab_a, e.eleve)
        .await
        .unwrap()
        .expect("dossier");
    assert_eq!(relu.note_confidentielle, "n2");
    // Vu de B : rien.
    assert!(psy.get_dossier(e.etab_b, e.eleve).await.unwrap().is_none());
    crate::tenant_tx::forcer_mode_test(None);
    sqlx::query("DELETE FROM ent_psy_dossier WHERE eleve_id = $1")
        .bind(e.eleve)
        .execute(&e.admin)
        .await
        .unwrap();
    nettoyer(&e).await;
}

/// Rechiffrement au démarrage (D3) sous rôle non propriétaire : tâche transverse nommée
/// (`ContexteSysteme::Rechiffrement`) qui traite **un établissement à la fois**. Il fonctionne
/// donc aussi bien sous un rôle en mode strict qu'en mode permissif (docs/securite/RLS_STRICTE.md §4).
#[tokio::test]
async fn rechiffrement_par_etablissement_sous_rls_strict_et_permissif() {
    use crate::champs_chiffres::{rechiffrer_champs_sensibles, ChampsSensibles};
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let champs = ChampsSensibles::depuis_env();
    // Rôle en strict de rôle : `TenantTx` doit poser le contexte (ENT_RLS_MODE=strict ou permissif en production).
    crate::tenant_tx::forcer_mode_test(Some(RlsMode::Strict));
    // Les établissements de la tâche : la racine `ent_etablissement` (A existe déjà via le jeu de labo).
    for (id, slug) in [(e.etab_a, "rls-a"), (e.etab_b, "rls-b")] {
        sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2 || '-' || substr($1::text, 1, 8), 'RLS') ON CONFLICT (id) DO NOTHING")
            .bind(id).bind(slug).execute(&e.admin).await.unwrap();
    }
    // Rôle en strict : chaque établissement est traité dans son contexte, rien n'est ignoré.
    let rapport = rechiffrer_champs_sensibles(&e.app, &champs)
        .await
        .expect("strict");
    assert!(
        rapport.champs_rechiffres >= 2,
        "le rôle strict rechiffre les deux établissements : {rapport:?}"
    );
    for (id, etab, clair) in [
        (e.fiche_a, e.etab_a, "note A"),
        (e.fiche_b, e.etab_b, "note B"),
    ] {
        assert!(brut_fiche(&e, id).await.0.starts_with("enc:v1:"));
        let mut tx = TenantTx::begin_mode(&e.app, etab, RlsMode::Strict)
            .await
            .unwrap();
        let (stocke,): (String,) =
            sqlx::query_as("SELECT note_confidentielle FROM ent_fiche_sante WHERE id = $1")
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        drop(tx);
        assert_eq!(
            champs
                .ouvrir("ent_fiche_sante", "note_confidentielle", id, &stocke)
                .unwrap(),
            clair
        );
    }
    // Idempotent, y compris sous le rôle permissif.
    let rapport = rechiffrer_champs_sensibles(&e.app_permissif, &champs)
        .await
        .expect("permissif");
    assert_eq!(
        rapport
            .detail
            .iter()
            .filter(|(t, _)| t.starts_with("ent_fiche_sante"))
            .count(),
        0
    );
    crate::tenant_tx::forcer_mode_test(None);
    nettoyer(&e).await;
}

/// Socle 27, lot G4-1 : la RLS d'une **partition** de `acc_trace` s'applique quand on l'interroge directement (une
/// partition n'hérite pas de la politique de son parent). Rôle non propriétaire, mode strict.
#[tokio::test]
async fn rls_partition_de_traces_interrogee_directement() {
    let Some(e) = preparer().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    sqlx::query("SELECT public.acc_trace_assurer_partition('2031-01-15'::date)")
        .execute(&e.admin)
        .await
        .unwrap();
    sqlx::query(&format!(
        "GRANT SELECT, INSERT, UPDATE, DELETE ON acc_trace, acc_trace_203101 TO {ROLE}"
    ))
    .execute(&e.admin)
    .await
    .unwrap();
    for etab in [e.etab_a, e.etab_b] {
        sqlx::query(
            "INSERT INTO acc_trace_203101 (id, etablissement_id, le, acteur_compte_id, acteur_role, fonction_code, fonction_libelle,
                                           service_code, service_libelle, nature, section, action)
             VALUES ($1, $2, '2031-01-15T09:00:00Z', $1, 'prof', 'x', 'x', 'x', 'x', 'consultation', 'dossier', 'x')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .execute(&e.admin)
        .await
        .unwrap();
    }
    for etab in [e.etab_a, e.etab_b] {
        let mut tx = TenantTx::begin_mode(&e.app, etab, RlsMode::Strict)
            .await
            .unwrap();
        let (n, autre): (i64, i64) = (
            sqlx::query("SELECT count(*) FROM acc_trace_203101")
                .fetch_one(&mut *tx)
                .await
                .unwrap()
                .get(0),
            sqlx::query("SELECT count(*) FROM acc_trace_203101 WHERE etablissement_id <> $1")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .unwrap()
                .get(0),
        );
        assert_eq!(
            (n, autre),
            (1, 0),
            "la partition interrogée directement ne montre que son établissement"
        );
        // Écrire pour un autre établissement est refusé (WITH CHECK), sur la partition comme sur le parent.
        let intrus = if etab == e.etab_a { e.etab_b } else { e.etab_a };
        for table in ["acc_trace_203101", "acc_trace"] {
            let r = sqlx::query(&format!(
                "INSERT INTO {table} (id, etablissement_id, le, acteur_compte_id, acteur_role, fonction_code, fonction_libelle,
                                       service_code, service_libelle, nature, section, action)
                 VALUES ($1, $2, '2031-01-20T09:00:00Z', $1, 'prof', 'x', 'x', 'x', 'x', 'consultation', 'dossier', 'x')"
            ))
            .bind(Uuid::new_v4())
            .bind(intrus)
            .execute(&mut *tx)
            .await;
            assert!(r.is_err(), "{table} : écriture pour un autre établissement");
            // Une instruction refusée abandonne la transaction : on repart d'une nouvelle.
            tx = TenantTx::begin_mode(&e.app, etab, RlsMode::Strict)
                .await
                .unwrap();
        }
    }
    // Sans contexte d'établissement, rien n'est visible (fail-closed).
    let n: i64 = sqlx::query("SELECT count(*) FROM acc_trace_203101")
        .fetch_one(&e.app)
        .await
        .unwrap()
        .get(0);
    assert_eq!(n, 0);
    nettoyer(&e).await;
}
