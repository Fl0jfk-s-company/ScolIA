//! Socle 8, lot N9 : diffusions (aperçu, confirmation par empreinte, quatre yeux, délai d'annulation, exécution simulée,
//! lecture, relance des non-lecteurs). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Aucun envoi externe.

use crate::ntf::diffusion::{AudienceType, ENVELOPPE};
use crate::ntf::diffusion_db::{executer_dues, DemandeDiffusion};
use crate::tests_notifications_n1::labo;
use chrono::{Duration, Utc};
use uuid::Uuid;

fn demande(audience: &str, reference: Option<Uuid>, cible: &str, texte: &str) -> DemandeDiffusion {
    DemandeDiffusion {
        titre: "Réunion de rentrée".into(),
        texte: texte.into(),
        audience_type: audience.into(),
        audience_ref: reference,
        cible: cible.into(),
        canal_push: true,
        canal_email: true,
        canal_sms: false,
        texte_c0: false,
    }
}

#[tokio::test]
async fn l6c2_etablissement_quatre_yeux_execution_lecture_et_relance() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, cpe_role) = (cast.cpe.user_id, cast.cpe.role.as_str());
    let (dir, dir_role) = (cast.direction.user_id, cast.direction.role.as_str());
    let (prof, prof_role) = (cast.prof.user_id, cast.prof.role.as_str());

    let d = demande("etablissement", None, "personnels", "Réunion de rentrée mardi à 18 h, salle des fêtes.");
    // Le professeur ne diffuse pas ; une famille non plus.
    assert!(ent.ntf_diffusion_apercu_for_actor(etab, prof, prof_role, d.clone()).await.is_err());
    assert!(ent.ntf_diffusion_liste_for_actor(etab, prof, prof_role).await.is_err());
    // Saisies refusées : classe sans référence, titre trop court.
    assert!(ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande("classe", None, "familles", "Bonjour à tous")).await.is_err());
    let mut court = d.clone();
    court.titre = "ab".into();
    assert!(ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, court).await.is_err());

    // Aperçu : établissement entier → quatre yeux ; le texte externe est l'enveloppe (C2 par défaut).
    let a = ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, d.clone()).await.unwrap();
    assert!(a.quatre_yeux && a.nb_personnes >= 1 && a.statut == "apercu");
    assert_eq!(a.texte_externe, ENVELOPPE);
    assert!(a.bloquants.is_empty() && a.remise_simulee);

    // Un texte déclaré sans donnée sensible mais portant un numéro : bloquant sur SMS, jamais confirmable.
    let mut c0 = d.clone();
    c0.texte = "Appelez le 06 12 34 56 78 avant mardi".into();
    c0.texte_c0 = true;
    c0.canal_sms = true;
    let mauvais = ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, c0).await.unwrap();
    assert!(mauvais.bloquants.contains(&"numero_de_telephone"));
    assert!(ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, mauvais.id, &mauvais.empreinte, None).await.is_err());

    // Le même aperçu demandé deux fois : confirmer l'un retire l'autre, qui ne peut plus partir.
    let doublon = ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, d.clone()).await.unwrap();

    // Confirmation : mauvaise empreinte, autre personne → refus ; l'auteur avec la bonne empreinte → attente de validation.
    assert!(ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &"0".repeat(64), None).await.is_err());
    assert!(ent.ntf_diffusion_confirmer_for_actor(etab, dir, dir_role, a.id, &a.empreinte, None).await.is_err());
    let c = ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &a.empreinte, None).await.unwrap();
    assert_eq!(c.statut, "en_attente_validation");
    // Confirmer abandonne l'autre aperçu du même message : il ne peut plus partir en double.
    let autres = ent.ntf_diffusion_liste_for_actor(etab, cpe, cpe_role).await.unwrap();
    assert!(autres.iter().any(|v| v.id == mauvais.id && v.statut == "annulee"));
    assert!(ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, doublon.id, &doublon.empreinte, None).await.is_err());
    assert!(ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &a.empreinte, None).await.is_err());

    // Le bouton « Valider » n'est proposé qu'au second responsable, jamais à l'auteur.
    for (qui, role, attendu) in [(cpe, cpe_role, false), (dir, dir_role, true)] {
        let liste = ent.ntf_diffusion_liste_for_actor(etab, qui, role).await.unwrap();
        assert_eq!(liste.iter().find(|x| x.id == a.id).unwrap().peut_valider, attendu);
    }

    // Quatre yeux : ni l'auteur (même s'il valide ailleurs), ni qui n'a pas le droit ; la direction valide une fois.
    assert!(ent.ntf_diffusion_valider_for_actor(etab, cpe, cpe_role, a.id).await.is_err());
    assert!(ent.ntf_diffusion_valider_for_actor(etab, prof, prof_role, a.id).await.is_err());
    let v = ent.ntf_diffusion_valider_for_actor(etab, dir, dir_role, a.id).await.unwrap();
    assert!(v.statut == "en_delai" && v.valide_par == Some(dir) && v.annulable_jusqua.is_some());
    assert!(ent.ntf_diffusion_valider_for_actor(etab, dir, dir_role, a.id).await.is_err());

    // Pendant le délai : rien ne part, aucune ligne de destinataire.
    let b = executer_dues(ent.pool(), etab, Utc::now()).await.unwrap();
    assert_eq!(b.executees, 0);
    let t = ent.ntf_diffusion_suivi_for_actor(etab, cpe, cpe_role, a.id).await.unwrap().unwrap();
    assert_eq!(t.transmis, 0);
    assert!(ent.ntf_diffusions_recues(etab, prof).await.unwrap().iter().all(|r| r.diffusion_id != a.id));

    // Délai écoulé : exécution simulée, une ligne par personne, tout est « transmis », rien n'est lu.
    let b = executer_dues(ent.pool(), etab, Utc::now() + Duration::minutes(11)).await.unwrap();
    assert!(b.executees >= 1);
    let t = ent.ntf_diffusion_suivi_for_actor(etab, cpe, cpe_role, a.id).await.unwrap().unwrap();
    assert_eq!(t.diffusion.as_ref().unwrap().statut, "terminee");
    assert!(t.transmis >= 1 && t.lus == 0 && t.non_lus == t.transmis && t.relancable);
    // Un suivi inconnu répond « introuvable ».
    assert!(ent.ntf_diffusion_suivi_for_actor(etab, dir, dir_role, Uuid::new_v4()).await.unwrap().is_none());

    // Le professeur a reçu le message dans l'ENT, le lit une fois ; un inconnu répond « introuvable ».
    let recues = ent.ntf_diffusions_recues(etab, prof).await.unwrap();
    let r = recues.iter().find(|r| r.diffusion_id == a.id).expect("diffusion reçue");
    assert!(r.lu_le.is_none() && r.texte.contains("Réunion de rentrée"));
    assert_eq!(ent.ntf_diffusion_lire(etab, prof, a.id).await.unwrap(), Some(true));
    assert_eq!(ent.ntf_diffusion_lire(etab, prof, a.id).await.unwrap(), Some(false));
    assert_eq!(ent.ntf_diffusion_lire(etab, prof, Uuid::new_v4()).await.unwrap(), None);
    let t2 = ent.ntf_diffusion_suivi_for_actor(etab, cpe, cpe_role, a.id).await.unwrap().unwrap();
    assert_eq!(t2.lus, 1);

    // Relance des non-lecteurs : nouvelle diffusion liée, sans le professeur ; une seule en préparation à la fois.
    assert!(ent.ntf_diffusion_relancer_for_actor(etab, prof, prof_role, a.id).await.is_err());
    let rel = ent.ntf_diffusion_relancer_for_actor(etab, cpe, cpe_role, a.id).await.unwrap();
    assert_eq!(rel.audience_type, AudienceType::NonLecteurs.code());
    assert_eq!(rel.relance_de, Some(a.id));
    assert_eq!(i64::from(rel.nb_personnes), t2.non_lus);
    assert!(ent.ntf_diffusion_relancer_for_actor(etab, cpe, cpe_role, a.id).await.is_err());
    // Une relance est annulable avant le départ, par son auteur ; plus après.
    let c = ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, rel.id, &rel.empreinte, None).await.unwrap();
    assert_eq!(c.statut, "en_delai");
    assert!(ent.ntf_diffusion_annuler_for_actor(etab, prof, prof_role, rel.id).await.is_err());
    assert_eq!(ent.ntf_diffusion_annuler_for_actor(etab, cpe, cpe_role, rel.id).await.unwrap().statut, "annulee");
    assert!(ent.ntf_diffusion_annuler_for_actor(etab, cpe, cpe_role, rel.id).await.is_err());
    let b = executer_dues(ent.pool(), etab, Utc::now() + Duration::minutes(30)).await.unwrap();
    assert_eq!(b.executees, 0);

    // Un aperçu de relance oublié (périmé) ne bloque pas une nouvelle relance.
    let oubliee = ent.ntf_diffusion_relancer_for_actor(etab, cpe, cpe_role, a.id).await.unwrap();
    sqlx::query("UPDATE ent_ntf_diffusion SET apercu_le = now() - interval '2 hours' WHERE id = $1")
        .bind(oubliee.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let rel = ent.ntf_diffusion_relancer_for_actor(etab, cpe, cpe_role, a.id).await.unwrap();
    // La direction lit entre l'aperçu et la confirmation : la relance se réduit, elle reste confirmable et part aux autres.
    assert_eq!(ent.ntf_diffusion_lire(etab, dir, a.id).await.unwrap(), Some(true));
    let c = ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, rel.id, &rel.empreinte, None).await.unwrap();
    assert_eq!(c.nb_personnes, rel.nb_personnes - 1);
    let b = executer_dues(ent.pool(), etab, Utc::now() + Duration::minutes(11)).await.unwrap();
    assert_eq!((b.executees, b.a_reconfirmer), (1, 0));
    assert!(ent.ntf_diffusions_recues(etab, dir).await.unwrap().iter().all(|r| r.diffusion_id != rel.id));
    // Lire la relance vaut lecture de l'original : le CPE n'est plus « non lu » nulle part.
    assert_eq!(ent.ntf_diffusion_lire(etab, cpe, rel.id).await.unwrap(), Some(true));
    let recues = ent.ntf_diffusions_recues(etab, cpe).await.unwrap();
    assert!(recues.iter().filter(|r| r.diffusion_id == a.id || r.diffusion_id == rel.id).all(|r| r.lu_le.is_some()));
    // Celle du professeur, qui n'a pas reçu la relance, ne lui est pas ouverte par ce biais.
    assert_eq!(ent.ntf_diffusion_lire(etab, prof, rel.id).await.unwrap(), None);

    // Liste : l'auteur voit les siennes, la direction voit tout.
    assert!(ent.ntf_diffusion_liste_for_actor(etab, dir, dir_role).await.unwrap().len() >= 3);
}

#[tokio::test]
async fn l6c2_classe_sans_quatre_yeux_annulee_sans_trace_et_audience_a_la_famille() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, cpe_role) = (cast.cpe.user_id, cast.cpe.role.as_str());
    let classe: Uuid = sqlx::query_scalar(
        "SELECT classe_id FROM ent_affectation
          WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
            AND date_debut <= ent_aujourdhui_etab($1, now())
            AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1, now())) LIMIT 1",
    )
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();

    // Une classe n'a que des familles : « personnels » est refusé, « tous » est ramené à « familles ».
    assert!(ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande("classe", Some(classe), "personnels", "Sortie au musée jeudi")).await.is_err());
    assert!(ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande("classe", Some(Uuid::new_v4()), "familles", "Sortie au musée jeudi")).await.is_err());
    let a = ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande("classe", Some(classe), "tous", "Sortie au musée jeudi")).await.unwrap();
    assert_eq!(a.cible, "familles");
    assert!(!a.quatre_yeux && a.nb_personnes >= 1);

    // Confirmée puis annulée pendant le délai : aucune ligne côté destinataires, rien ne part.
    let c = ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &a.empreinte, None).await.unwrap();
    assert_eq!(c.statut, "en_delai");
    ent.ntf_diffusion_annuler_for_actor(etab, cpe, cpe_role, a.id).await.unwrap();
    executer_dues(ent.pool(), etab, Utc::now() + Duration::minutes(30)).await.unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_ntf_diffusion_cible WHERE diffusion_id = $1")
        .bind(a.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);

    // Planificateur en retard : le délai est passé mais rien n'est parti, on annule encore.
    let a = ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande("classe", Some(classe), "familles", "Sortie au musée jeudi")).await.unwrap();
    ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &a.empreinte, None).await.unwrap();
    sqlx::query("UPDATE ent_ntf_diffusion SET annulable_jusqua = now() - interval '5 minutes' WHERE id = $1")
        .bind(a.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(ent.ntf_diffusion_annuler_for_actor(etab, cpe, cpe_role, a.id).await.unwrap().statut, "annulee");

    // Autre aperçu, parti : la famille de l'élève de la classe le reçoit dans l'ENT.
    let a = ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande("classe", Some(classe), "familles", "Sortie au musée jeudi")).await.unwrap();
    ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &a.empreinte, None).await.unwrap();
    executer_dues(ent.pool(), etab, Utc::now() + Duration::minutes(11)).await.unwrap();
    let t = ent.ntf_diffusion_suivi_for_actor(etab, cpe, cpe_role, a.id).await.unwrap().unwrap();
    assert!(t.transmis >= 1);
    // Une diffusion terminée ne s'arrête plus ni ne s'annule.
    assert!(ent.ntf_diffusion_arreter_for_actor(etab, cpe, cpe_role, a.id).await.is_err());
    assert!(ent.ntf_diffusion_annuler_for_actor(etab, cpe, cpe_role, a.id).await.is_err());
}

/// N9 : niveau et groupe se joignent par leurs familles, l'envoi se programme, le correctif vise ceux qui ont reçu.
#[tokio::test]
async fn l6c2_niveau_groupe_programmation_et_correctif() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, cpe_role) = (cast.cpe.user_id, cast.cpe.role.as_str());
    let (classe, annee): (Uuid, Uuid) = sqlx::query_as(
        "SELECT classe_id, annee_id FROM ent_affectation
          WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
            AND date_debut <= ent_aujourdhui_etab($1, now())
            AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1, now())) LIMIT 1",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let (niveau, groupe) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, 'N9T', 'Niveau de test')")
        .bind(niveau)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(classe)
        .bind(niveau)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, 'N9G', 'Groupe de test')")
        .bind(groupe)
        .bind(etab)
        .bind(annee)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, ent_aujourdhui_etab($1, now()))",
    )
    .bind(etab)
    .bind(annee)
    .bind(cast.eleve_lea_id)
    .bind(groupe)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    let apercu = |type_, id| {
        ent.ntf_diffusion_apercu_for_actor(etab, cpe, cpe_role, demande(type_, Some(id), "familles", "Réunion jeudi"))
    };
    assert!(apercu("niveau", Uuid::new_v4()).await.is_err());
    assert!(apercu("niveau", niveau).await.unwrap().nb_personnes >= 1);
    let a = apercu("groupe", groupe).await.unwrap();
    assert!(a.nb_personnes >= 1);

    // Programmation : jamais avant le délai d'annulation ordinaire ; rien ne part avant la date choisie.
    let confirmer = |quand| ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &a.empreinte, Some(quand));
    assert!(confirmer(Utc::now() + Duration::minutes(2)).await.is_err());
    assert!(confirmer(Utc::now() + Duration::days(400)).await.is_err());
    let c = confirmer(Utc::now() + Duration::days(2)).await.unwrap();
    assert_eq!(c.statut, "en_delai");
    let b = executer_dues(ent.pool(), etab, Utc::now() + Duration::days(1)).await.unwrap();
    assert_eq!(b.executees, 0);
    // Le public a changé avant le départ : rien ne part, l'auteur est prévenu et peut encore confirmer.
    sqlx::query("UPDATE ent_ntf_diffusion SET nb_personnes = 999 WHERE id = $1").bind(a.id).execute(ent.pool_verif()).await.unwrap();
    let b = executer_dues(ent.pool(), etab, Utc::now() + Duration::days(3)).await.unwrap();
    assert_eq!((b.executees, b.a_reconfirmer), (0, 1));
    let prevenu: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'diffusion_non_partie'",
    )
    .bind(etab)
    .bind(cpe)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(prevenu, 1);
    let corps: String = sqlx::query_scalar("SELECT corps FROM ent_notification WHERE etablissement_id = $1 AND kind = 'diffusion_non_partie'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(corps.contains("au lieu de 999") && corps.contains("/web/messages-a-tous"), "{corps}");
    let liste = ent.ntf_diffusion_liste_for_actor(etab, cpe, cpe_role).await.unwrap();
    let revenue = liste.iter().find(|d| d.id == a.id).unwrap();
    assert_eq!((revenue.statut.as_str(), revenue.public_avant), ("apercu", Some(999)));
    let empreinte: String = sqlx::query_scalar("SELECT empreinte FROM ent_ntf_diffusion WHERE id = $1")
        .bind(a.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, a.id, &empreinte, None).await.unwrap();
    let b = executer_dues(ent.pool(), etab, Utc::now() + Duration::days(3)).await.unwrap();
    assert_eq!((b.executees, b.a_reconfirmer), (1, 0));

    // Correctif : aux seules personnes qui ont reçu, avec son propre texte.
    let k = ent
        .ntf_diffusion_corriger_for_actor(etab, cpe, cpe_role, a.id, "La réunion est déplacée à vendredi.")
        .await
        .unwrap();
    assert_eq!(k.audience_type, AudienceType::Correctif.code());
    assert_eq!((k.relance_de, k.nb_personnes), (Some(a.id), c.nb_personnes));
    assert!(k.titre.starts_with("Correctif : ") && k.texte.contains("vendredi"));
    let k2 = ent.ntf_diffusion_confirmer_for_actor(etab, cpe, cpe_role, k.id, &k.empreinte, None).await.unwrap();
    assert_eq!(k2.statut, "en_delai");

    // Envoi à tort : la direction voit qui a reçu ; un compte sans le droit de pilotage ne le voit pas.
    let r = ent
        .ntf_diffusion_rapport_for_actor(etab, cast.direction.user_id, cast.direction.role.as_str(), a.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.lignes.len() as i32, c.nb_personnes);
    assert!(r.lancee_le.is_some() && r.lignes.iter().all(|l| l.ouvert_le.is_none()));
    assert!(ent
        .ntf_diffusion_rapport_for_actor(etab, cast.prof.user_id, cast.prof.role.as_str(), a.id)
        .await
        .is_err());
}
