//! Socle 28, lot MS8 : demandes, accord de la direction, lecture bornée et tracée, coupure, urgence. Base locale (feature `labo`).

use super::*;
use crate::seed::LABO_PASSWORD;
use crate::support_editeur::{DemanderAcces, KIND_AUTORISATION, KIND_REPONSE, KIND_URGENCE};
use ent_types::support_editeur::*;
use uuid::Uuid;

fn interdit<T>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn demande(objet: &str) -> OuvrirDemande {
    OuvrirDemande {
        categorie: "panne".into(),
        gravite: "bloquant".into(),
        objet: objet.into(),
        texte: "L'appel ne s'enregistre plus depuis ce matin.".into(),
        ecran_code: format!("/web/eleves/{}/absences?q=1", Uuid::new_v4()),
    }
}

fn acces(domaines: &[&str]) -> DemanderAcces {
    DemanderAcces {
        motif: "Voir pourquoi l'appel manque".into(),
        domaines: domaines.iter().map(|d| (*d).into()).collect(),
        duree_minutes: 60,
        ..Default::default()
    }
}

fn accord(accorder: bool, mdp: Option<&str>) -> DeciderAutorisation {
    DeciderAutorisation {
        accorder,
        mot_de_passe: mdp.map(Into::into),
    }
}

async fn personne(ent: &PgEnt, role: &str, nom: Option<&str>) -> Uuid {
    let le = chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap();
    let email = format!("{}@exemple.invalid", Uuid::new_v4().simple());
    let id = ent
        .ajouter_operateur_plateforme(&email, role, le, true)
        .await
        .unwrap()
        .user_id;
    if let Some(n) = nom {
        ent.plateforme_operateur_nommer(id, n).await.unwrap();
    }
    id
}

async fn avis(ent: &PgEnt, etab: Uuid, qui: Uuid, kind: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = $3")
        .bind(etab)
        .bind(qui)
        .bind(kind)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn demande_ouverte_repondue_close_et_cloisonnee() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (_, autre) = crate::tests_d022_bis::labo().await.unwrap();
    let (etab, dir, sec) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    assert!(interdit(
        &ent.support_ouvrir(etab, cast.prof.user_id, "prof", &demande("Appel en panne"))
            .await
    ));
    assert!(ent
        .support_ouvrir(etab, sec, "administratif", &demande("abc"))
        .await
        .is_err());
    let n = ent
        .support_ouvrir(etab, sec, "administratif", &demande("Appel en panne"))
        .await
        .unwrap();
    let du_chef = ent
        .support_ouvrir(etab, dir, "direction", &demande("Question du chef"))
        .await
        .unwrap();
    assert_eq!((n, du_chef), (1, 2), "numérotées par établissement");

    // Le secrétariat suit les siennes, la direction toutes, un autre établissement aucune.
    let v = ent.support(etab, sec, "administratif").await.unwrap();
    assert_eq!(v.demandes.iter().map(|d| d.numero).collect::<Vec<_>>(), [1]);
    assert!(!v.peut_autoriser && v.autorisations.is_empty());
    let d = &v.demandes[0];
    assert_eq!(
        (d.etat.as_str(), d.messages.len(), d.en_retard),
        ("ouverte", 1, false)
    );
    assert_eq!(
        ent.support(etab, dir, "direction")
            .await
            .unwrap()
            .demandes
            .len(),
        2
    );
    let chef = ent
        .support(etab, dir, "direction")
        .await
        .unwrap()
        .demandes
        .into_iter()
        .find(|x| x.numero == 2)
        .unwrap();
    assert!(
        ent.support_ecrire(etab, sec, "administratif", chef.id, "je regarde")
            .await
            .is_err(),
        "pas la sienne"
    );
    let (e2, d2) = (autre.etablissement_id, autre.direction.user_id);
    assert!(ent
        .support(e2, d2, "direction")
        .await
        .unwrap()
        .demandes
        .is_empty());
    assert!(ent
        .support_ecrire(e2, d2, "direction", d.id, "bonjour")
        .await
        .is_err());
    assert!(ent
        .support_changer(e2, d2, "direction", d.id, "close")
        .await
        .is_err());
    let ecran: String = sqlx::query_scalar("SELECT ecran_code FROM sup_demande WHERE id = $1")
        .bind(d.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        !ecran.contains('-') && ecran.contains("absences"),
        "écran sans identifiant : {ecran}"
    );

    // L'équipe : rôle habilité, nom posé, actif.
    let (muet, equipe) = (
        personne(&ent, "support", None).await,
        personne(&ent, "equipe", Some("Équipe Interne")).await,
    );
    let sam = personne(&ent, "support", Some("Sam Support")).await;
    for qui in [muet, equipe, Uuid::new_v4()] {
        assert!(ent
            .plateforme_support_repondre(etab, n, qui, "Bonjour", "prise")
            .await
            .is_err());
        assert!(ent
            .plateforme_support_demander_acces(etab, n, qui, &acces(&["structure"]))
            .await
            .is_err());
    }
    assert!(ent
        .plateforme_support_repondre(etab, n, sam, "Bonjour", "close")
        .await
        .is_err());
    assert!(ent
        .plateforme_support_repondre(etab, 99, sam, "Bonjour", "prise")
        .await
        .is_err());
    ent.plateforme_support_repondre(etab, n, sam, "Quel navigateur ?", "attente")
        .await
        .unwrap();
    assert_eq!(avis(&ent, etab, sec, KIND_REPONSE).await, 1);
    ent.support_ecrire(etab, sec, "administratif", d.id, "Firefox.")
        .await
        .unwrap();
    let v = ent.support(etab, sec, "administratif").await.unwrap();
    let x = &v.demandes[0];
    assert_eq!(
        (x.etat.as_str(), x.prise_par.as_deref()),
        ("prise", Some("Sam Support"))
    );
    assert_eq!(
        x.messages.iter().map(|m| m.editeur).collect::<Vec<_>>(),
        [false, true, false]
    );
    assert!(
        v.intervenants.iter().any(|i| i.nom == "Sam Support")
            && !v.intervenants.iter().any(|i| i.nom == "Équipe Interne")
    );

    ent.support_changer(etab, sec, "administratif", d.id, "close")
        .await
        .unwrap();
    assert!(ent
        .support_ecrire(etab, sec, "administratif", d.id, "Encore")
        .await
        .is_err());
    assert!(
        ent.plateforme_support_repondre(etab, n, sam, "Bonjour", "prise")
            .await
            .is_err(),
        "close : à rouvrir par l'établissement"
    );
    ent.support_changer(etab, sec, "administratif", d.id, "ouverte")
        .await
        .unwrap();
    ent.support_ecrire(etab, sec, "administratif", d.id, "Encore")
        .await
        .unwrap();

    ent.desactiver_operateur_plateforme(sam).await.unwrap();
    assert!(
        ent.plateforme_support_repondre(etab, n, sam, "Bonjour", "prise")
            .await
            .is_err(),
        "inactif"
    );
}

#[tokio::test]
async fn acces_accorde_par_la_direction_borne_trace_et_coupe() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (_, autre) = crate::tests_d022_bis::labo().await.unwrap();
    let (etab, dir, sec, lea) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.eleve_lea_id,
    );
    let n = ent
        .support_ouvrir(etab, sec, "administratif", &demande("Appel en panne"))
        .await
        .unwrap();
    let (sam, lou) = (
        personne(&ent, "support", Some("Sam Support")).await,
        personne(&ent, "support", Some("Lou Support")).await,
    );
    let exploitant = personne(&ent, "operateur", Some("Alex Exploit")).await;

    // Ce qui ne se demande pas : santé, suivi, durée hors bornes, dossier d'un autre établissement, accès par l'exploitation.
    for d in [&["sante"][..], &["suivi"], &["structure", "psy"], &[]] {
        assert!(
            ent.plateforme_support_demander_acces(etab, n, sam, &acces(d))
                .await
                .is_err(),
            "{d:?}"
        );
    }
    for minutes in [10, 241] {
        let b = DemanderAcces {
            duree_minutes: minutes,
            ..acces(&["structure"])
        };
        assert!(ent
            .plateforme_support_demander_acces(etab, n, sam, &b)
            .await
            .is_err());
    }
    let b = DemanderAcces {
        eleve: Some(autre.eleve_lea_id),
        ..acces(&["structure"])
    };
    assert!(matches!(
        ent.plateforme_support_demander_acces(etab, n, sam, &b)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(ent
        .plateforme_support_demander_acces(etab, n, exploitant, &acces(&["structure"]))
        .await
        .is_err());

    // Une seule fiche, sans nom.
    let b = DemanderAcces {
        eleve: Some(lea),
        ..acces(&["structure", "absences"])
    };
    let id = ent
        .plateforme_support_demander_acces(etab, n, sam, &b)
        .await
        .unwrap();
    assert_eq!(avis(&ent, etab, dir, KIND_AUTORISATION).await, 1);
    assert_eq!(avis(&ent, etab, sec, KIND_AUTORISATION).await, 0);
    assert!(
        interdit(
            &ent.plateforme_support_lire(etab, id, sam, "structure")
                .await
        ),
        "rien avant l'accord"
    );
    assert!(interdit(
        &ent.support_decider(
            etab,
            sec,
            "administratif",
            id,
            &accord(true, Some(LABO_PASSWORD))
        )
        .await
    ));
    assert!(ent
        .support_decider(
            autre.etablissement_id,
            autre.direction.user_id,
            "direction",
            id,
            &accord(false, None)
        )
        .await
        .is_err());
    for mdp in [None, Some("mauvais")] {
        assert!(
            ent.support_decider(etab, dir, "direction", id, &accord(true, mdp))
                .await
                .is_err(),
            "mot de passe exigé"
        );
    }
    ent.support_decider(
        etab,
        dir,
        "direction",
        id,
        &accord(true, Some(LABO_PASSWORD)),
    )
    .await
    .unwrap();
    assert!(
        ent.support_decider(etab, dir, "direction", id, &accord(false, None))
            .await
            .is_err(),
        "déjà décidée"
    );

    let lu = ent
        .plateforme_support_lire(etab, id, sam, "structure")
        .await
        .unwrap();
    assert!(
        !lu.lignes.is_empty() && lu.lignes.iter().all(|l| l[0] == lu.lignes[0][0]),
        "une seule fiche"
    );
    assert!(
        !lu.lignes.iter().flatten().any(|c| c.contains("Potter")),
        "sans nom : {lu:?}"
    );
    assert!(
        interdit(
            &ent.plateforme_support_lire(etab, id, sam, "facturation")
                .await
        ),
        "domaine non accordé"
    );
    assert!(interdit(
        &ent.plateforme_support_lire(etab, id, sam, "sante").await
    ));
    assert!(
        interdit(
            &ent.plateforme_support_lire(etab, id, lou, "structure")
                .await
        ),
        "accord nominatif"
    );
    assert!(interdit(
        &ent.plateforme_support_lire(autre.etablissement_id, id, sam, "structure")
            .await
    ));

    // Trace : au rapport de l'intervention, et dans les consultations du dossier que la famille voit.
    let v = ent.support(etab, dir, "direction").await.unwrap();
    let a = v.autorisations.iter().find(|a| a.id == id).unwrap();
    assert_eq!(
        (
            a.etat.as_str(),
            a.intervenant.as_str(),
            a.consultations.len()
        ),
        ("accordee", "Sam Support", 1)
    );
    assert!(a.sujet.as_deref().is_some_and(|s| s.contains("Potter")));
    assert_eq!((v.mois[0].autorisations, v.mois[0].consultations), (1, 1));
    let traces: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT sujet_eleve_id, acteur_role FROM acc_trace WHERE etablissement_id = $1 AND support_editeur AND affichable AND support_intervention_le IS NOT NULL",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(traces, [(lea, "support".to_string())]);

    // Couper vaut tout de suite, une seule fois, et seulement par la direction d'ici.
    assert!(interdit(
        &ent.support_revoquer(etab, sec, "administratif", id).await
    ));
    assert!(ent
        .support_revoquer(
            autre.etablissement_id,
            autre.direction.user_id,
            "direction",
            id
        )
        .await
        .is_err());
    ent.support_revoquer(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(interdit(
        &ent.plateforme_support_lire(etab, id, sam, "structure")
            .await
    ));
    assert!(ent
        .support_revoquer(etab, dir, "direction", id)
        .await
        .is_err());

    // Avec les noms, sur tout l'établissement ; l'accès expiré se ferme seul et n'est plus à couper.
    let tous = ["comptes", "structure", "absences", "notes", "facturation"];
    let b = DemanderAcces {
        noms_visibles: true,
        ..acces(&tous)
    };
    let id = ent
        .plateforme_support_demander_acces(etab, n, sam, &b)
        .await
        .unwrap();
    ent.support_decider(
        etab,
        dir,
        "direction",
        id,
        &accord(true, Some(LABO_PASSWORD)),
    )
    .await
    .unwrap();
    for d in tous {
        let l = ent
            .plateforme_support_lire(etab, id, sam, d)
            .await
            .unwrap_or_else(|e| panic!("{d} : {e:?}"));
        assert!(l.lignes.iter().all(|x| x.len() == l.titres.len()), "{d}");
        if d == "structure" {
            assert!(l.lignes.iter().flatten().any(|c| c.contains("Potter")));
        }
    }
    // Identité restreinte : jamais nommée au support, même quand la direction montre les noms.
    let (nom, prenom): (String, String) =
        sqlx::query_as("SELECT nom, prenom FROM ent_eleve WHERE id = $1")
            .bind(lea)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let complet = format!("{nom} {prenom}");
    let avant = ent
        .plateforme_support_lire(etab, id, sam, "structure")
        .await
        .unwrap();
    assert!(avant.lignes.iter().any(|l| l[0] == complet), "{avant:?}");
    sqlx::query("INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du, decide_par) VALUES ($1,$2,$3,'enc:v1:test', ent_aujourdhui_etab($2) - 1, $4)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lea)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let apres = ent
        .plateforme_support_lire(etab, id, sam, "structure")
        .await
        .unwrap();
    assert!(
        apres.lignes.len() == avant.lignes.len() && apres.lignes.iter().all(|l| l[0] != complet),
        "{apres:?}"
    );
    sqlx::query("UPDATE sup_autorisation SET decidee_le = now() - interval '2 hours', fin_le = now() - interval '1 minute' WHERE id = $1")
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        interdit(&ent.plateforme_support_lire(etab, id, sam, "comptes").await),
        "expiré"
    );
    assert!(ent
        .support_revoquer(etab, dir, "direction", id)
        .await
        .is_err());
    let v = ent.support(etab, dir, "direction").await.unwrap();
    assert_eq!(
        v.autorisations.iter().find(|a| a.id == id).unwrap().etat,
        "terminee"
    );

    // Bornée à une classe ; refusée sans mot de passe ; une demande de plus de sept jours ne s'accorde plus.
    let classe: Uuid = sqlx::query_scalar("SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL ORDER BY date_debut DESC LIMIT 1")
        .bind(etab)
        .bind(lea)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let b = DemanderAcces {
        classe: Some(classe),
        noms_visibles: true,
        ..acces(&tous)
    };
    let id = ent
        .plateforme_support_demander_acces(etab, n, sam, &b)
        .await
        .unwrap();
    ent.support_decider(
        etab,
        dir,
        "direction",
        id,
        &accord(true, Some(LABO_PASSWORD)),
    )
    .await
    .unwrap();
    for d in tous {
        let l = ent
            .plateforme_support_lire(etab, id, sam, d)
            .await
            .unwrap_or_else(|e| panic!("classe, {d} : {e:?}"));
        assert!(
            !l.lignes.iter().flatten().any(|c| c.contains("Malefoy")),
            "autre classe : {d}"
        );
    }
    let id = ent
        .plateforme_support_demander_acces(etab, n, sam, &acces(&["structure"]))
        .await
        .unwrap();
    ent.support_decider(etab, dir, "direction", id, &accord(false, None))
        .await
        .unwrap();
    assert!(interdit(
        &ent.plateforme_support_lire(etab, id, sam, "structure")
            .await
    ));
    let id = ent
        .plateforme_support_demander_acces(etab, n, sam, &acces(&["structure"]))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE sup_autorisation SET demandee_le = now() - interval '8 days' WHERE id = $1",
    )
    .bind(id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent
        .support_decider(
            etab,
            dir,
            "direction",
            id,
            &accord(true, Some(LABO_PASSWORD))
        )
        .await
        .is_err());

    // Facturation bornée à un élève : le dossier est tracé même sans ligne à montrer. Clore la demande coupe l'accès.
    let traces = |action: &'static str| {
        let pool = ent.pool_verif();
        async move {
            sqlx::query_scalar::<_, i64>("SELECT count(*) FROM acc_trace WHERE etablissement_id = $1 AND sujet_eleve_id = $2 AND action = $3")
                .bind(etab)
                .bind(lea)
                .bind(action)
                .fetch_one(pool)
                .await
                .unwrap()
        }
    };
    let avant = traces("support_facturation").await;
    let b = DemanderAcces {
        eleve: Some(lea),
        ..acces(&["facturation", "comptes"])
    };
    let coupe = ent
        .plateforme_support_demander_acces(etab, n, sam, &b)
        .await
        .unwrap();
    ent.support_decider(
        etab,
        dir,
        "direction",
        coupe,
        &accord(true, Some(LABO_PASSWORD)),
    )
    .await
    .unwrap();
    ent.plateforme_support_lire(etab, coupe, sam, "facturation")
        .await
        .unwrap();
    assert_eq!(traces("support_facturation").await, avant + 1);
    let demande_id = ent.support(etab, dir, "direction").await.unwrap().demandes[0].id;
    ent.support_changer(etab, sec, "administratif", demande_id, "close")
        .await
        .unwrap();
    assert!(
        interdit(
            &ent.plateforme_support_lire(etab, coupe, sam, "comptes")
                .await
        ),
        "demande close, accès coupé"
    );

    // La base elle-même refuse un domaine de santé et plus de quatre heures.
    for sql in [
        "INSERT INTO sup_autorisation_domaine (etablissement_id, autorisation_id, domaine) VALUES ($2, $1, 'sante')",
        "UPDATE sup_autorisation SET etat = 'accordee', decidee_le = now(), fin_le = now() + interval '5 hours' WHERE id = $1 AND etablissement_id = $2",
    ] {
        assert!(sqlx::query(sql).bind(id).bind(etab).execute(ent.pool_verif()).await.is_err(), "{sql}");
    }
}

#[tokio::test]
async fn urgence_sans_donnee_de_personne_et_nettoyage() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (_, autre) = crate::tests_d022_bis::labo().await.unwrap();
    let (etab, dir, sec) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let (sam, alex) = (
        personne(&ent, "support", Some("Sam Support")).await,
        personne(&ent, "operateur", Some("Alex Exploit")).await,
    );
    assert!(
        ent.plateforme_support_urgence(etab, sam, "Envois bloqués")
            .await
            .is_err(),
        "réservé à l'exploitation"
    );
    assert!(ent
        .plateforme_support_urgence(etab, alex, "abc")
        .await
        .is_err());
    let v = ent
        .plateforme_support_urgence(etab, alex, "Envois bloqués, personne ne répond")
        .await
        .unwrap();
    assert!(
        v.lignes
            .iter()
            .all(|l| l.len() == 2 && l[1].parse::<i64>().is_ok()),
        "des nombres seulement : {v:?}"
    );
    assert_eq!(avis(&ent, etab, dir, KIND_URGENCE).await, 1);
    let vue = ent.support(etab, dir, "direction").await.unwrap();
    assert_eq!(
        (vue.urgences.len(), vue.urgences[0].intervenant.as_str()),
        (1, "Alex Exploit")
    );
    assert!(
        ent.support(etab, sec, "administratif")
            .await
            .unwrap()
            .urgences
            .is_empty(),
        "la direction seule"
    );
    assert!(ent
        .support(autre.etablissement_id, autre.direction.user_id, "direction")
        .await
        .unwrap()
        .urgences
        .is_empty());

    // Trois ans après la clôture, la demande part avec ses messages et ses autorisations ; l'ouverte reste.
    let vieille = ent
        .support_ouvrir(etab, sec, "administratif", &demande("Ancienne panne"))
        .await
        .unwrap();
    ent.support_ouvrir(etab, sec, "administratif", &demande("Panne actuelle"))
        .await
        .unwrap();
    ent.plateforme_support_demander_acces(etab, vieille, sam, &acces(&["structure"]))
        .await
        .unwrap();
    for sql in [
        "UPDATE sup_demande SET etat = 'close', resolue_le = now() - interval '1200 days', modifie_le = now() - interval '1200 days' WHERE etablissement_id = $1 AND numero = 1",
        "UPDATE sup_demande SET modifie_le = now() - interval '1200 days' WHERE etablissement_id = $1 AND numero = 2",
        "UPDATE sup_urgence SET le = now() - interval '1200 days' WHERE etablissement_id = $1",
    ] {
        sqlx::query(sql).bind(etab).execute(ent.pool_verif()).await.unwrap();
    }
    let jour = ent.jour_etablissement(etab).await.unwrap();
    assert_eq!(
        ent.support_nettoyer(autre.etablissement_id, jour)
            .await
            .unwrap(),
        0
    );
    assert_eq!(ent.support_nettoyer(etab, jour).await.unwrap(), 2);
    let (d, m, a): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM sup_demande WHERE etablissement_id = $1), (SELECT count(*) FROM sup_message WHERE etablissement_id = $1),
                (SELECT count(*) FROM sup_autorisation WHERE etablissement_id = $1)",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((d, m, a), (1, 1, 0));
}
