//! Messagerie entre collègues (`msg_col.rs`), contre la base locale de test. Chaque scénario sème son établissement ;
//! un témoin précède chaque refus.

use super::tests_messagerie_m1::labo;
use super::*;
use crate::msg_col::{Collaborateur, NouveauMessageCollegue, NouveauSalon, ReglageColleguesSaisie};
use chrono::{Duration, Utc};
use ent_auth::Role;
use uuid::Uuid;

fn moi(etab: Uuid, user: Uuid, role: Role) -> Collaborateur<'static> {
    Collaborateur {
        etablissement_id: etab,
        user_id: user,
        role: role.as_str(),
    }
}

fn texte(t: &str) -> NouveauMessageCollegue {
    NouveauMessageCollegue {
        id: None,
        corps: t.into(),
        reponse_a: None,
        avec_pieces: false,
    }
}

fn salon(nom: &str, visibilite: &str, role: Option<Role>, membres: Vec<Uuid>) -> NouveauSalon {
    NouveauSalon {
        nom: nom.into(),
        description: String::new(),
        visibilite: visibilite.into(),
        role_reserve: role.map(|r| r.as_str().into()),
        membres,
    }
}

async fn envois(ent: &PgEnt, conv: Uuid, user: Uuid) -> Vec<(String, String, String, String)> {
    sqlx::query_as(
        "SELECT canal, statut, titre, corps FROM ent_notification_envoi
          WHERE source_id = $1 AND destinataire_user_id = $2 ORDER BY canal, created_at",
    )
    .bind(conv)
    .bind(user)
    .fetch_all(ent.pool())
    .await
    .unwrap()
}

#[tokio::test]
async fn col_conversation_a_deux_unique_lue_et_fermee_aux_tiers() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let cpe = moi(etab, cast.cpe.user_id, Role::Cpe);
    let dir = moi(etab, cast.direction.user_id, Role::Direction);

    let c = ent
        .col_ouvrir_directe_for_actor(prof, cpe.user_id)
        .await
        .unwrap();
    // Vide : visible de qui l'a ouverte seulement.
    assert!(ent
        .col_conversations_for_actor(prof)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == c.id));
    assert!(!ent
        .col_conversations_for_actor(cpe)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == c.id));
    // Une seule conversation par paire, quel que soit le sens.
    assert_eq!(
        ent.col_ouvrir_directe_for_actor(cpe, prof.user_id)
            .await
            .unwrap()
            .id,
        c.id
    );
    let msg = ent
        .col_ecrire_for_actor(prof, c.id, texte("Peux-tu voir Léa demain ?"))
        .await
        .unwrap();

    let vu = ent
        .col_conversations_for_actor(cpe)
        .await
        .unwrap()
        .into_iter()
        .find(|x| x.id == c.id)
        .unwrap();
    assert_eq!(vu.non_lus, 1);
    assert_eq!(ent.col_non_lus_for_actor(cpe).await.unwrap(), 1);
    assert_eq!(
        ent.col_non_lus_for_actor(prof).await.unwrap(),
        0,
        "écrire vaut lecture"
    );
    assert_eq!(
        ent.col_messages_for_actor(cpe, c.id, None, None)
            .await
            .unwrap()[0]
            .corps,
        "Peux-tu voir Léa demain ?"
    );
    ent.col_marquer_lu_for_actor(cpe, c.id, Some(msg))
        .await
        .unwrap();
    assert_eq!(ent.col_non_lus_for_actor(cpe).await.unwrap(), 0);

    // La direction n'ouvre pas une conversation à deux dont elle n'est pas.
    assert!(ent
        .col_messages_for_actor(dir, c.id, None, None)
        .await
        .is_err());
    assert!(ent
        .col_ecrire_for_actor(dir, c.id, texte("?"))
        .await
        .is_err());
    assert!(ent.col_corriger_for_actor(dir, msg, "?").await.is_err());
    assert!(ent.col_retirer_for_actor(dir, msg).await.is_err());
}

#[tokio::test]
async fn col_aucun_chemin_pour_les_familles_et_les_eleves() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let liste = ent.col_conversations_for_actor(prof).await.unwrap();
    let general = liste
        .iter()
        .find(|c| c.general)
        .expect("salon Général d'office")
        .id;
    for (u, r) in [
        (cast.parent_lea.user_id, Role::Parent),
        (Uuid::new_v4(), Role::Eleve),
    ] {
        let a = moi(etab, u, r);
        assert!(ent.col_conversations_for_actor(a).await.is_err());
        assert!(ent.col_annuaire_for_actor(a, None).await.is_err());
        assert!(ent
            .col_messages_for_actor(a, general, None, None)
            .await
            .is_err());
        assert!(ent
            .col_ecrire_for_actor(a, general, texte("coucou"))
            .await
            .is_err());
        assert!(ent
            .col_creer_salon_for_actor(a, salon("x", "tous", None, vec![]))
            .await
            .is_err());
    }
    // Un parent n'est ni dans l'annuaire, ni un destinataire possible.
    assert!(!ent
        .col_annuaire_for_actor(prof, None)
        .await
        .unwrap()
        .iter()
        .any(|c| c.user_id == cast.parent_lea.user_id));
    assert!(ent
        .col_ouvrir_directe_for_actor(prof, cast.parent_lea.user_id)
        .await
        .is_err());
    assert!(ent
        .col_creer_salon_for_actor(
            prof,
            salon("Profs", "prive", None, vec![cast.parent_lea.user_id])
        )
        .await
        .is_err());
}

#[tokio::test]
async fn col_salons_visibilite_gerance_et_reglage() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let cpe = moi(etab, cast.cpe.user_id, Role::Cpe);
    let adm = moi(etab, cast.administratif.user_id, Role::Administratif);
    let dir = moi(etab, cast.direction.user_id, Role::Direction);

    let prive = ent
        .col_creer_salon_for_actor(prof, salon("Équipe 3e B", "prive", None, vec![cpe.user_id]))
        .await
        .unwrap();
    assert!(ent.col_detail_for_actor(cpe, prive.id).await.is_ok());
    assert!(
        ent.col_detail_for_actor(dir, prive.id).await.is_err(),
        "privé : pas même la direction"
    );
    assert!(
        ent.col_ajouter_membres_for_actor(cpe, prive.id, &[adm.user_id])
            .await
            .is_err(),
        "membre non gérant"
    );
    ent.col_ajouter_membres_for_actor(prof, prive.id, &[adm.user_id])
        .await
        .unwrap();
    // Le gérant part : le plus ancien membre reprend la gérance, et le partant ne lit plus.
    ent.col_retirer_membre_for_actor(prof, prive.id, prof.user_id)
        .await
        .unwrap();
    assert!(ent
        .col_messages_for_actor(prof, prive.id, None, None)
        .await
        .is_err());
    assert!(ent
        .col_detail_for_actor(cpe, prive.id)
        .await
        .unwrap()
        .membres
        .iter()
        .any(|m| m.gerant));

    // Plus aucun responsable actif : un membre restant peut gérer le salon.
    assert!(
        !ent.col_detail_for_actor(adm, prive.id)
            .await
            .unwrap()
            .peut_gerer
    );
    sqlx::query("UPDATE ent_col_membre SET gerant = false WHERE conv_id = $1")
        .bind(prive.id)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(
        ent.col_detail_for_actor(adm, prive.id)
            .await
            .unwrap()
            .peut_gerer
    );

    let cpes = ent
        .col_creer_salon_for_actor(cpe, salon("Vie scolaire", "role", Some(Role::Cpe), vec![]))
        .await
        .unwrap();
    assert!(
        ent.col_messages_for_actor(prof, cpes.id, None, None)
            .await
            .is_err(),
        "réservé à un autre rôle"
    );
    assert!(ent
        .col_creer_salon_for_actor(
            prof,
            salon("Direction", "role", Some(Role::Direction), vec![])
        )
        .await
        .is_err());
    assert!(
        ent.col_creer_salon_for_actor(prof, salon("vie scolaire", "tous", None, vec![]))
            .await
            .is_err(),
        "nom pris"
    );

    let general = ent
        .col_conversations_for_actor(prof)
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.general)
        .unwrap();
    assert!(
        ent.col_fermer_salon_for_actor(dir, general.id)
            .await
            .is_err(),
        "Général ne se ferme pas"
    );
    let m = ent
        .col_ecrire_for_actor(prof, general.id, texte("Réunion à 17 h"))
        .await
        .unwrap();
    assert!(ent.col_retirer_for_actor(cpe, m).await.is_err());
    ent.col_retirer_for_actor(dir, m).await.unwrap();
    let vus = ent
        .col_messages_for_actor(cpe, general.id, None, None)
        .await
        .unwrap();
    let retire = vus.iter().find(|x| x.id == m).unwrap();
    assert!(retire.retire && retire.corps.is_empty());

    // Réglage : la direction peut se réserver la création des salons.
    let r = ReglageColleguesSaisie {
        salons_libres: false,
        email_secours: false,
        email_delai_minutes: 30,
        conservation_mois: 12,
    };
    assert!(ent
        .col_definir_reglage_for_actor(prof, r.clone())
        .await
        .is_err());
    ent.col_definir_reglage_for_actor(dir, r).await.unwrap();
    assert!(ent
        .col_creer_salon_for_actor(prof, salon("Voyage", "tous", None, vec![]))
        .await
        .is_err());
    assert!(ent
        .col_creer_salon_for_actor(dir, salon("Voyage", "tous", None, vec![]))
        .await
        .is_ok());
}

#[tokio::test]
async fn col_avis_neutre_email_de_secours_annule_si_lu() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let cpe = moi(etab, cast.cpe.user_id, Role::Cpe);
    let adm = moi(etab, cast.administratif.user_id, Role::Administratif);
    let c = ent
        .col_ouvrir_directe_for_actor(prof, cpe.user_id)
        .await
        .unwrap();
    let maintenant = Utc::now();
    ent.col_ecrire_a(prof, c.id, texte("Secret : Harry"), maintenant)
        .await
        .unwrap();
    ent.col_ecrire_a(prof, c.id, texte("encore"), maintenant)
        .await
        .unwrap();
    let e = envois(&ent, c.id, cpe.user_id).await;
    let courriels: Vec<_> = e.iter().filter(|x| x.0 == "email").collect();
    assert_eq!(
        courriels.len(),
        1,
        "un seul avis par série de non lus : {e:?}"
    );
    assert!(e
        .iter()
        .all(|x| !x.2.contains("Harry") && !x.3.contains("Harry")));
    assert!(envois(&ent, c.id, prof.user_id).await.is_empty());

    // Lu avant l'échéance : l'e-mail ne part pas.
    ent.col_marquer_lu_for_actor(cpe, c.id, None).await.unwrap();
    expedier(&ent, etab, maintenant + Duration::days(3)).await;
    let e = envois(&ent, c.id, cpe.user_id).await;
    assert!(
        e.iter().filter(|x| x.0 == "email").all(|x| x.1 == "ignore"),
        "{e:?}"
    );

    // Non lu : il part.
    ent.col_ecrire_a(prof, c.id, texte("toujours là ?"), maintenant)
        .await
        .unwrap();
    expedier(&ent, etab, maintenant + Duration::days(3)).await;
    let e = envois(&ent, c.id, cpe.user_id).await;
    assert!(e.iter().any(|x| x.0 == "email" && x.1 == "simule"), "{e:?}");

    // Message retiré avant l'échéance : son e-mail est annulé, et le message suivant en déclenche un autre.
    ent.col_marquer_lu_for_actor(cpe, c.id, None).await.unwrap();
    let nombre = |e: &[(String, String, String, String)], statut: &str| {
        e.iter().filter(|x| x.0 == "email" && x.1 == statut).count()
    };
    let avant = envois(&ent, c.id, cpe.user_id).await;
    let retire = ent
        .col_ecrire_a(prof, c.id, texte("erreur"), maintenant)
        .await
        .unwrap();
    ent.col_retirer_for_actor(prof, retire).await.unwrap();
    expedier(&ent, etab, maintenant + Duration::days(3)).await;
    let e = envois(&ent, c.id, cpe.user_id).await;
    assert_eq!(nombre(&e, "ignore"), nombre(&avant, "ignore") + 1, "{e:?}");
    ent.col_ecrire_a(prof, c.id, texte("le bon"), maintenant)
        .await
        .unwrap();
    expedier(&ent, etab, maintenant + Duration::days(3)).await;
    let e = envois(&ent, c.id, cpe.user_id).await;
    assert_eq!(nombre(&e, "simule"), nombre(&avant, "simule") + 1, "{e:?}");

    // Salon ouvert : seuls les abonnés sont avisés.
    let s = ent
        .col_creer_salon_for_actor(prof, salon("Sorties", "tous", None, vec![]))
        .await
        .unwrap();
    ent.col_ecrire_a(cpe, s.id, texte("qui vient ?"), maintenant)
        .await
        .unwrap();
    assert!(envois(&ent, s.id, adm.user_id).await.is_empty());
    assert!(
        !envois(&ent, s.id, prof.user_id).await.is_empty(),
        "le créateur est abonné"
    );
}

#[tokio::test]
async fn col_pieces_quarantaine_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let cpe = moi(etab, cast.cpe.user_id, Role::Cpe);
    let dir = moi(etab, cast.direction.user_id, Role::Direction);
    let c = ent
        .col_ouvrir_directe_for_actor(prof, cpe.user_id)
        .await
        .unwrap();
    let m = ent
        .col_ecrire_for_actor(
            prof,
            c.id,
            NouveauMessageCollegue {
                avec_pieces: true,
                ..texte("")
            },
        )
        .await
        .unwrap();
    let f = crate::msg_col::FichierCollegue {
        nom: "note.txt".into(),
        mime: "text/plain".into(),
        contenu: b"bonjour".to_vec(),
    };
    assert!(
        ent.col_joindre_for_actor(cpe, m, f.clone()).await.is_err(),
        "pas son message"
    );
    let p = ent.col_joindre_for_actor(prof, m, f).await.unwrap();
    assert_eq!(p.etat, "en_quarantaine");
    assert!(
        ent.col_telecharger_for_actor(cpe, p.id).await.is_err(),
        "rien avant analyse"
    );
    ent.col_analyser_pieces(etab, super::tests_messagerie_m5::AvTest::sain(), 10)
        .await
        .unwrap();
    assert_eq!(
        ent.col_telecharger_for_actor(cpe, p.id)
            .await
            .unwrap()
            .contenu,
        b"bonjour"
    );
    assert!(ent.col_telecharger_for_actor(dir, p.id).await.is_err());
    ent.col_retirer_for_actor(prof, m).await.unwrap();
    assert!(
        ent.col_telecharger_for_actor(cpe, p.id).await.is_err(),
        "message retiré"
    );
}

#[tokio::test]
async fn col_cloisonnement_entre_etablissements() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let Some((_ent2, autre)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let c = ent
        .col_ouvrir_directe_for_actor(prof, cast.cpe.user_id)
        .await
        .unwrap();
    assert_ne!(
        autre.etablissement_id, etab,
        "chaque semis crée son établissement"
    );
    let ailleurs = moi(autre.etablissement_id, autre.prof.user_id, Role::Prof);
    assert!(ent
        .col_messages_for_actor(ailleurs, c.id, None, None)
        .await
        .is_err());
    assert!(ent
        .col_ouvrir_directe_for_actor(prof, autre.cpe.user_id)
        .await
        .is_err());
}

#[tokio::test]
async fn col_conservation_efface_retires_anciens_et_salons_fermes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let prof = moi(etab, cast.prof.user_id, Role::Prof);
    let cpe = moi(etab, cast.cpe.user_id, Role::Cpe);
    let c = ent
        .col_ouvrir_directe_for_actor(prof, cpe.user_id)
        .await
        .unwrap();
    let garde = ent
        .col_ecrire_for_actor(prof, c.id, texte("premier"))
        .await
        .unwrap();
    ent.col_corriger_for_actor(prof, garde, "gardé")
        .await
        .unwrap();
    let retire = ent
        .col_ecrire_for_actor(prof, c.id, texte("à effacer"))
        .await
        .unwrap();
    let f = crate::msg_col::FichierCollegue {
        nom: "note.txt".into(),
        mime: "text/plain".into(),
        contenu: b"bonjour".to_vec(),
    };
    ent.col_joindre_for_actor(prof, retire, f).await.unwrap();
    ent.col_retirer_for_actor(prof, retire).await.unwrap();
    let s = ent
        .col_creer_salon_for_actor(prof, salon("Ancien projet", "prive", None, vec![]))
        .await
        .unwrap();
    ent.col_ecrire_for_actor(prof, s.id, texte("bilan"))
        .await
        .unwrap();
    ent.col_fermer_salon_for_actor(prof, s.id).await.unwrap();
    let ferme_par: Option<Uuid> =
        sqlx::query_scalar("SELECT ferme_par FROM ent_col_conv WHERE id = $1")
            .bind(s.id)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(
        ferme_par,
        Some(prof.user_id),
        "la fermeture dit qui l'a faite"
    );

    async fn etat(ent: &PgEnt, id: Uuid) -> Option<(String, i64, i64)> {
        sqlx::query_as(
            "SELECT m.corps, (SELECT count(*) FROM ent_col_piece p WHERE p.message_id = m.id),
                    (SELECT count(*) FROM ent_col_msg_version v WHERE v.message_id = m.id)
               FROM ent_col_msg m WHERE m.id = $1",
        )
        .bind(id)
        .fetch_optional(ent.pool())
        .await
        .unwrap()
    }
    // Avant les délais : rien ne bouge.
    ent.col_purger(etab, Utc::now()).await.unwrap();
    assert_eq!(etat(&ent, retire).await, Some(("à effacer".into(), 1, 0)));
    // Retiré depuis plus de sept jours : texte et pièce effacés, la ligne « Message retiré » reste.
    ent.col_purger(etab, Utc::now() + Duration::days(8))
        .await
        .unwrap();
    assert_eq!(etat(&ent, retire).await, Some((String::new(), 0, 0)));
    assert_eq!(etat(&ent, garde).await, Some(("gardé".into(), 0, 1)));
    // Au-delà de la durée de conservation : messages, versions et salon fermé disparaissent.
    ent.col_purger(etab, Utc::now() + Duration::days(400))
        .await
        .unwrap();
    assert_eq!(etat(&ent, garde).await, None);
    let (salons,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_col_conv WHERE id = $1")
        .bind(s.id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(salons, 0);
}

#[tokio::test]
async fn col_email_de_secours_des_familles_respecte_leur_choix() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let lea = cast.parent_lea.user_id;
    async fn courriels(ent: &PgEnt, fil: Uuid, user: Uuid) -> usize {
        ent.msg_courriels_secours(ent_etab(ent, fil).await, Utc::now() + Duration::hours(1))
            .await
            .unwrap();
        envois(ent, fil, user)
            .await
            .iter()
            .filter(|x| x.0 == "email")
            .count()
    }
    let fil = super::tests_messagerie_m1::ouvrir_un(
        &ent,
        etab,
        Role::Direction,
        cast.direction.user_id,
        cast.eleve_lea_id,
        "Réunion",
    )
    .await
    .fil
    .id;
    assert_eq!(courriels(&ent, fil, lea).await, 1, "témoin : par défaut");
    // Déjà lu, ou message retiré avant l'échéance : aucun e-mail.
    for (sujet, lu) in [("Lu", true), ("Retiré", false)] {
        let fil = super::tests_messagerie_m1::ouvrir_un(
            &ent,
            etab,
            Role::Direction,
            cast.direction.user_id,
            cast.eleve_lea_id,
            sujet,
        )
        .await
        .fil
        .id;
        if lu {
            assert!(super::tests_messagerie_m1::lit(&ent, etab, lea, Role::Parent, fil).await);
            ent.marquer_lu_for_actor(etab, lea, "parent", fil, None)
                .await
                .unwrap();
        } else {
            sqlx::query("UPDATE ent_msg SET retire_le = now(), retire_par = auteur_user_id, retrait_par = 'auteur' WHERE fil_id = $1")
                .bind(fil)
                .execute(ent.pool())
                .await
                .unwrap();
        }
        assert_eq!(courriels(&ent, fil, lea).await, 0, "{sujet}");
    }
    ent.definir_preferences_notification(
        etab,
        lea,
        crate::notifications::Preferences {
            email: false,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let fil = super::tests_messagerie_m1::ouvrir_un(
        &ent,
        etab,
        Role::Direction,
        cast.direction.user_id,
        cast.eleve_lea_id,
        "Sortie",
    )
    .await
    .fil
    .id;
    assert_eq!(courriels(&ent, fil, lea).await, 0, "e-mail coupé");
}

async fn ent_etab(ent: &PgEnt, fil: Uuid) -> Uuid {
    sqlx::query_as::<_, (Uuid,)>("SELECT etablissement_id FROM ent_msg_fil WHERE id = $1")
        .bind(fil)
        .fetch_one(ent.pool())
        .await
        .unwrap()
        .0
}

/// Limité à l'établissement du test : les autres tests gardent leurs envois.
async fn expedier(ent: &PgEnt, etab: Uuid, quand: chrono::DateTime<Utc>) {
    let x = ent.expediteur(crate::notifications::ConfigExpedition {
        etablissement: Some(etab),
        ..Default::default()
    });
    x.expedier(quand).await.unwrap();
}
