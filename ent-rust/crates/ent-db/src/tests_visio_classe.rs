//! Socle 33, lots VI1 à VI5 et VI10 : classe virtuelle côté serveur contre la base locale (feature `labo`), avec le
//! service média **simulé**. Aucune heure réelle : la séance est au 3 février 2027, 9 h (Paris).

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::visio_classe::{EntreeClasse, ModerationVisio};
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ent_visio::simule::{Geste, ServeurSimule};
use ent_visio::Contexte;
use uuid::Uuid;

fn t(h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2027, 2, 3, h, m, 0).unwrap()
}

async fn sql(ent: &PgEnt, etab: Uuid, q: &str, binds: &[Uuid]) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    let mut r = sqlx::query(q);
    for b in binds {
        r = r.bind(*b);
    }
    r.execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
}

/// Une séance de la classe de Léa, avec `prof`, le 3 février 2027 de 9 h à 10 h.
async fn seance(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    let e = cast.etablissement_id;
    let annee = ent.referentiel_annee_courante_assuree(e).await.unwrap();
    let (classe_id, classe): (Uuid, String) = sqlx::query_as(
        "SELECT c.id, c.code FROM ent_affectation a JOIN ent_classe c ON c.id = a.classe_id \
          WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.date_fin IS NULL LIMIT 1",
    )
    .bind(e)
    .bind(cast.eleve_lea_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    // L'élève est affecté à la date de la séance, quelle que soit la date du jeu de labo.
    sql(ent, e, "UPDATE ent_affectation SET date_debut = DATE '2026-01-01' WHERE etablissement_id = $1 AND classe_id = $2", &[e, classe_id]).await;
    let creneau = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_edt_creneau (id, etablissement_id, classe, matiere_libelle, prof_user_id, jour_semaine, heure_debut, heure_fin) \
         VALUES ($1,$2,$3,'Maths',$4,3,TIME '09:00',TIME '10:00')",
    )
    .bind(creneau)
    .bind(e)
    .bind(&classe)
    .bind(cast.prof.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe, prof_user_id, \
           matiere_libelle, heure_debut, heure_fin) VALUES ($1,$2,$3,$4,DATE '2027-02-03',$5,$6,$7,'Maths',TIME '09:00',TIME '10:00')",
    )
    .bind(id)
    .bind(e)
    .bind(annee.id)
    .bind(creneau)
    .bind(classe_id)
    .bind(&classe)
    .bind(cast.prof.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

fn eleves_de_lea(cast: &LaboCast) -> Vec<&LaboPersona> {
    let classe = &cast
        .eleves
        .iter()
        .find(|e| e.id == cast.eleve_lea_id)
        .unwrap()
        .classe;
    cast.eleves
        .iter()
        .filter(|e| &e.classe == classe)
        .filter_map(|e| e.compte.as_ref())
        .collect()
}

async fn entrer(
    ent: &PgEnt,
    etab: Uuid,
    qui: &LaboPersona,
    c: Contexte,
    id: Uuid,
    m: &ServeurSimule,
    quand: DateTime<Utc>,
) -> Result<EntreeClasse, EntDbError> {
    ent.visio_classe_rejoindre_a(etab, qui.user_id, qui.role.as_str(), c, id, m, quand)
        .await
}

fn session(e: &EntreeClasse) -> Uuid {
    match e {
        EntreeClasse::Admis { session_id, .. } | EntreeClasse::EnAttente { session_id } => {
            *session_id
        }
    }
}

fn dernier_jeton(m: &ServeurSimule, qui: Uuid) -> ent_visio::DemandeJeton {
    m.gestes()
        .into_iter()
        .rev()
        .find_map(|g| match g {
            Geste::Jeton(d) if d.identite == qui => Some(d),
            _ => None,
        })
        .expect("jeton émis")
}

#[tokio::test]
async fn classe_virtuelle_entree_moderation_chat_et_presence() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let s = seance(&ent, &cast).await;
    let m = ServeurSimule::new();
    let eleves = eleves_de_lea(&cast);
    assert!(
        eleves.len() >= 2,
        "le jeu de labo doit donner deux comptes élèves de la classe"
    );
    let (e1, e2, prof) = (eleves[0], eleves[1], &cast.prof);
    let (pr, role) = (prof.user_id, prof.role.as_str());

    // Avant le professeur, personne n'entre ; trop tôt non plus.
    assert!(entrer(&ent, etab, e1, Contexte::Seance, s, &m, t(8, 0))
        .await
        .is_err());
    assert!(entrer(&ent, etab, prof, Contexte::Seance, s, &m, t(7, 0))
        .await
        .is_err());
    let h = entrer(&ent, etab, prof, Contexte::Seance, s, &m, t(7, 45))
        .await
        .unwrap();
    let sess = session(&h);
    let j = dernier_jeton(&m, pr);
    assert!(j.peut_moderer && j.micro && j.camera);

    // Un parent n'est pas attendu dans un cours.
    assert!(entrer(
        &ent,
        etab,
        &cast.parent_lea,
        Contexte::Seance,
        s,
        &m,
        t(8, 0)
    )
    .await
    .is_err());

    let a = entrer(&ent, etab, e1, Contexte::Seance, s, &m, t(8, 0))
        .await
        .unwrap();
    assert!(matches!(a, EntreeClasse::Admis { .. }));
    let j = dernier_jeton(&m, e1.user_id);
    assert!(
        !j.peut_moderer && !j.peut_partager_ecran && !j.donnees,
        "élève : ni partage ni données"
    );

    // Entrée tardive : salle d'attente, aucun jeton, puis admission.
    let avant = m.gestes().len();
    let tard = entrer(&ent, etab, e2, Contexte::Seance, s, &m, t(8, 20))
        .await
        .unwrap();
    assert!(matches!(tard, EntreeClasse::EnAttente { .. }));
    assert_eq!(m.gestes().len(), avant);
    assert!(
        ent.visio_classe_etat(etab, e2.user_id, sess).await.is_err(),
        "en attente : rien à voir"
    );
    assert!(ent
        .visio_classe_decider_a(
            etab,
            e1.user_id,
            e1.role.as_str(),
            sess,
            e2.user_id,
            true,
            t(8, 21)
        )
        .await
        .is_err());
    ent.visio_classe_decider_a(etab, pr, role, sess, e2.user_id, true, t(8, 21))
        .await
        .unwrap();
    assert!(matches!(
        entrer(&ent, etab, e2, Contexte::Seance, s, &m, t(8, 21))
            .await
            .unwrap(),
        EntreeClasse::Admis { .. }
    ));

    // Verrou des micros : le droit est retiré aux élèves, jamais au professeur.
    ent.visio_classe_moderer_a(
        etab,
        pr,
        role,
        sess,
        ModerationVisio::VerrouillerMicros { verrouille: true },
        &m,
        t(8, 22),
    )
    .await
    .unwrap();
    let droits: Vec<_> = m
        .gestes()
        .into_iter()
        .filter_map(|g| match g {
            Geste::Droits(_, qui, d) => Some((qui, d)),
            _ => None,
        })
        .collect();
    assert!(droits
        .iter()
        .any(|(q, d)| *q == e1.user_id && !d.micro && d.camera));
    assert!(droits.iter().any(|(q, d)| *q == pr && d.micro));
    // Un élève ne modère pas.
    assert!(ent
        .visio_classe_moderer_a(
            etab,
            e1.user_id,
            e1.role.as_str(),
            sess,
            ModerationVisio::AdmettreTous,
            &m,
            t(8, 22)
        )
        .await
        .is_err());

    // Chat : jamais entre élèves, vers l'hôte oui (R-VI14).
    assert!(ent
        .visio_classe_ecrire_a(
            etab,
            e1.user_id,
            sess,
            "message",
            "coucou",
            Some(e2.user_id),
            t(8, 23)
        )
        .await
        .is_err());
    ent.visio_classe_ecrire_a(
        etab,
        e1.user_id,
        sess,
        "message",
        "une question",
        Some(pr),
        t(8, 23),
    )
    .await
    .unwrap();
    ent.visio_classe_ecrire_a(etab, pr, sess, "annonce", "On reprend.", None, t(8, 24))
        .await
        .unwrap();
    assert!(ent
        .visio_classe_ecrire_a(etab, e1.user_id, sess, "annonce", "x", None, t(8, 24))
        .await
        .is_err());
    let vu = ent.visio_classe_etat(etab, e2.user_id, sess).await.unwrap();
    assert_eq!(
        vu.messages.len(),
        1,
        "le message privé n'est pas vu par l'autre élève"
    );
    assert!(vu.signalements.is_empty());

    // Sondage et sous-groupes.
    let sondage = ent
        .visio_sondage_lancer_a(
            etab,
            pr,
            role,
            sess,
            "Compris ?",
            vec!["Oui".into(), "Non".into()],
            false,
            t(8, 25),
        )
        .await
        .unwrap();
    ent.visio_sondage_repondre_a(etab, e1.user_id, sess, sondage, Some(1), t(8, 25))
        .await
        .unwrap();
    let vue = ent
        .visio_sondage_a(etab, e1.user_id, sess)
        .await
        .unwrap()
        .unwrap();
    assert!(vue.options.iter().all(|o| o.2.is_none()) && vue.reponses.is_empty());
    let groupes = ent
        .visio_sous_groupes_creer_a(
            etab,
            pr,
            role,
            sess,
            vec![vec![e1.user_id], vec![e2.user_id]],
            10,
            t(8, 26),
        )
        .await
        .unwrap();
    assert!(ent
        .visio_sous_groupe_entrer_a(etab, e1.user_id, sess, groupes[1].id, &m, t(8, 27))
        .await
        .is_err());
    ent.visio_sous_groupe_entrer_a(etab, pr, sess, groupes[1].id, &m, t(8, 27))
        .await
        .unwrap();
    ent.visio_sous_groupes_rappeler_a(etab, pr, role, sess, &m, t(8, 28))
        .await
        .unwrap();

    // Exclusion : retour interdit dans la session.
    ent.visio_classe_moderer_a(
        etab,
        pr,
        role,
        sess,
        ModerationVisio::Exclure {
            personne_id: e2.user_id,
            motif_code: "comportement".into(),
        },
        &m,
        t(8, 30),
    )
    .await
    .unwrap();
    assert!(m
        .gestes()
        .iter()
        .any(|g| matches!(g, Geste::Retrait(_, q) if *q == e2.user_id)));
    assert!(entrer(&ent, etab, e2, Contexte::Seance, s, &m, t(8, 31))
        .await
        .is_err());

    // Fin : chat effacé, présence proposée, salle coupée.
    ent.visio_classe_terminer_a(etab, pr, role, sess, &m, t(9, 0))
        .await
        .unwrap();
    assert!(m.gestes().iter().any(|g| matches!(g, Geste::Fermeture(_))));
    let (restants,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_visio_message WHERE session_id = $1")
            .bind(sess)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(restants, 0);
    let presence = ent
        .visio_presence_seance_a(etab, pr, role, s)
        .await
        .unwrap();
    let e1_id = cast
        .eleves
        .iter()
        .find(|e| e.compte.as_ref().is_some_and(|c| c.user_id == e1.user_id))
        .unwrap()
        .id;
    let p1 = presence.iter().find(|p| p.eleve_id == e1_id).unwrap();
    assert_eq!((p1.statut.as_str(), p1.minutes), ("present", 60));
    assert!(presence.iter().any(|p| p.statut == "jamais_connecte"));
    assert!(ent
        .visio_presence_seance_a(etab, e1.user_id, e1.role.as_str(), s)
        .await
        .is_err());
}

#[tokio::test]
async fn depart_du_dernier_adulte_ferme_et_balayage_sans_eleve() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let m = ServeurSimule::new();
    let s = seance(&ent, &cast).await;
    let e1 = eleves_de_lea(&cast)[0];
    let sess = session(
        &entrer(&ent, etab, &cast.prof, Contexte::Seance, s, &m, t(8, 0))
            .await
            .unwrap(),
    );
    entrer(&ent, etab, e1, Contexte::Seance, s, &m, t(8, 1))
        .await
        .unwrap();
    ent.visio_classe_quitter_a(etab, cast.prof.user_id, sess, &m, t(8, 30))
        .await
        .unwrap();
    let (cause,): (Option<String>,) =
        sqlx::query_as("SELECT motif_fermeture_code FROM ent_visio_session WHERE id = $1")
            .bind(sess)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(cause.as_deref(), Some("dernier_adulte"));

    // Une séance où aucun élève n'entre se ferme un quart d'heure après le début.
    let s2 = seance(&ent, &cast).await;
    let sess2 = session(
        &entrer(&ent, etab, &cast.prof, Contexte::Seance, s2, &m, t(8, 0))
            .await
            .unwrap(),
    );
    assert_eq!(
        ent.visio_classe_balayer_a(etab, &m, t(8, 14))
            .await
            .unwrap(),
        0
    );
    assert!(
        ent.visio_classe_balayer_a(etab, &m, t(8, 15))
            .await
            .unwrap()
            >= 1
    );
    assert!(ent
        .visio_classe_etat(etab, cast.prof.user_id, sess2)
        .await
        .is_err());
}

#[tokio::test]
async fn appel_entre_personnels_et_salle_essai() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let m = ServeurSimule::new();
    let (a, b) = (&cast.prof, &cast.cpe);
    let conv = Uuid::new_v4();
    sql(&ent, etab, "INSERT INTO ent_col_conv (id, etablissement_id, nature, visibilite, nom, cree_par) VALUES ($1,$2,'salon','prive','Essai visio',$3)", &[conv, etab, a.user_id]).await;
    for u in [a.user_id, b.user_id] {
        sql(
            &ent,
            etab,
            "INSERT INTO ent_col_membre (etablissement_id, conv_id, user_id) VALUES ($1,$2,$3)",
            &[etab, conv, u],
        )
        .await;
    }
    // Familles : jamais.
    assert!(ent
        .visio_appeler_a(
            etab,
            cast.parent_lea.user_id,
            cast.parent_lea.role.as_str(),
            conv,
            &m,
            t(8, 0)
        )
        .await
        .is_err());
    let r = ent
        .visio_appeler_a(etab, a.user_id, a.role.as_str(), conv, &m, t(8, 0))
        .await
        .unwrap();
    let sess = session(&r);
    let sonne = ent
        .visio_appels_entrants_a(etab, b.user_id, t(8, 0))
        .await
        .unwrap();
    assert_eq!(sonne.len(), 1);
    assert!(
        ent.visio_appels_entrants_a(etab, b.user_id, t(8, 2))
            .await
            .unwrap()
            .is_empty(),
        "la sonnerie s'arrête"
    );
    let rep = ent
        .visio_appel_repondre_a(
            etab,
            b.user_id,
            b.role.as_str(),
            sonne[0].appel_id,
            true,
            &m,
            t(8, 0),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(rep, EntreeClasse::Admis { .. }));
    assert!(ent
        .visio_classe_terminer_a(etab, b.user_id, b.role.as_str(), sess, &m, t(8, 5))
        .await
        .is_err());
    ent.visio_classe_terminer_a(etab, a.user_id, a.role.as_str(), sess, &m, t(8, 5))
        .await
        .unwrap();

    // Salle d'essai : la sienne seulement.
    let e1 = eleves_de_lea(&cast)[0];
    assert!(
        entrer(&ent, etab, e1, Contexte::Essai, a.user_id, &m, t(8, 0))
            .await
            .is_err()
    );
    assert!(matches!(
        entrer(&ent, etab, e1, Contexte::Essai, e1.user_id, &m, t(8, 0))
            .await
            .unwrap(),
        EntreeClasse::Admis { .. }
    ));
}

#[tokio::test]
async fn invite_exterieur_lien_code_et_salle_d_attente() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let m = ServeurSimule::new();
    let dir = &cast.direction;
    let rdv = Uuid::new_v4();
    // Un rendez-vous en visio de l'agenda (socle 19), tenu par la direction.
    sql(&ent, etab, "DELETE FROM ent_agenda_rdv WHERE etablissement_id = $1 AND hote_user_id = $2 AND modalite = 'visio'", &[etab, dir.user_id]).await;
    sql(
        &ent,
        etab,
        "INSERT INTO ent_agenda_rdv (id, etablissement_id, eleve_id, hote_user_id, initiative, demande_par_user_id, modalite, statut, debut, fin) \
         VALUES ($1,$2,$3,$4,'personnel',$4,'visio','confirme', TIMESTAMPTZ '2027-02-03 08:00:00+00', TIMESTAMPTZ '2027-02-03 08:30:00+00')",
        &[rdv, etab, cast.eleve_lea_id, dir.user_id],
    )
    .await;
    let n = |adresse: Option<&str>| NouvelleInvitation {
        nom_affiche: "Interprète".into(),
        personne_id: None,
        adresse: adresse.map(Into::into),
        interprete: true,
        observateur: false,
    };
    // Un professeur n'invite pas un extérieur à ce rendez-vous.
    assert!(ent
        .visio_inviter_a(
            etab,
            cast.prof.user_id,
            cast.prof.role.as_str(),
            Contexte::Rdv,
            rdv,
            n(Some("a@b.fr")),
            t(7, 0)
        )
        .await
        .is_err());
    let i = ent
        .visio_inviter_a(
            etab,
            dir.user_id,
            dir.role.as_str(),
            Contexte::Rdv,
            rdv,
            n(Some("interprete@exemple.fr")),
            t(7, 0),
        )
        .await
        .unwrap();
    assert_eq!(i.destinataire_masque, "i…@exemple.fr");
    assert!(!format!("{i:?}").contains(&i.code));
    // Avant l'hôte : refusé.
    assert!(ent
        .visio_invite_entrer_a(&i.lien, &i.code, &m, t(7, 55))
        .await
        .is_err());
    let sess = session(
        &entrer(&ent, etab, dir, Contexte::Rdv, rdv, &m, t(7, 55))
            .await
            .unwrap(),
    );
    let a = ent
        .visio_invite_entrer_a(&i.lien, &i.code, &m, t(7, 56))
        .await
        .unwrap();
    assert_eq!(a, EntreeInvite::EnAttente);
    ent.visio_classe_decider_a(
        etab,
        dir.user_id,
        dir.role.as_str(),
        sess,
        i.invite_id,
        true,
        t(7, 57),
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.visio_invite_entrer_a(&i.lien, &i.code, &m, t(7, 58))
            .await
            .unwrap(),
        EntreeInvite::Admis { .. }
    ));
    let etat = ent
        .visio_classe_etat(etab, dir.user_id, sess)
        .await
        .unwrap();
    assert!(etat.participants.iter().any(|p| p.invite && p.interprete));
    // Cinq codes faux bloquent l'invitation, même le bon code ensuite.
    for _ in 0..5 {
        assert!(ent
            .visio_invite_entrer_a(&i.lien, "AAAA-AAAA-AAAA", &m, t(8, 0))
            .await
            .is_err());
    }
    assert!(ent
        .visio_invite_entrer_a(&i.lien, &i.code, &m, t(8, 0))
        .await
        .is_err());
    ent.visio_revoquer_invitation_a(
        etab,
        dir.user_id,
        dir.role.as_str(),
        i.invite_id,
        &m,
        t(8, 1),
    )
    .await
    .unwrap();
    assert!(m
        .gestes()
        .iter()
        .any(|g| matches!(g, Geste::Retrait(_, q) if *q == i.invite_id)));
}

#[tokio::test]
async fn distances_sans_motif_reglages_preferences_charte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let jour = NaiveDate::from_ymd_opt(2027, 2, 3).unwrap();
    let n = NouvelleDistance {
        eleve_id: cast.eleve_lea_id,
        du: jour,
        au: jour + chrono::Duration::days(20),
        cours_ids: vec![],
    };
    assert!(ent
        .visio_distance_poser_a(
            etab,
            cast.prof.user_id,
            cast.prof.role.as_str(),
            n.clone(),
            t(8, 0)
        )
        .await
        .is_err());
    let id = ent
        .visio_distance_poser_a(etab, cast.cpe.user_id, cast.cpe.role.as_str(), n, t(8, 0))
        .await
        .unwrap();
    let l = ent
        .visio_distances_a(etab, cast.cpe.user_id, cast.cpe.role.as_str(), jour, jour)
        .await
        .unwrap();
    assert!(l.iter().any(|d| d.id == id));
    ent.visio_distance_modifier_a(
        etab,
        cast.cpe.user_id,
        cast.cpe.role.as_str(),
        id,
        None,
        t(9, 0),
    )
    .await
    .unwrap();
    assert!(!ent
        .visio_distances_a(etab, cast.cpe.user_id, cast.cpe.role.as_str(), jour, jour)
        .await
        .unwrap()
        .iter()
        .any(|d| d.id == id));

    let r = ReglagesVisio {
        retard_seuil_min: 12,
        ..Default::default()
    };
    assert!(ent
        .visio_regler(etab, cast.prof.user_id, cast.prof.role.as_str(), r)
        .await
        .is_err());
    ent.visio_regler(
        etab,
        cast.direction.user_id,
        cast.direction.role.as_str(),
        r,
    )
    .await
    .unwrap();
    assert_eq!(ent.visio_reglages(etab).await.unwrap(), r);
    ent.visio_regler(
        etab,
        cast.direction.user_id,
        cast.direction.role.as_str(),
        ReglagesVisio::default(),
    )
    .await
    .unwrap();

    let p = PreferencesVisio {
        audio_seul: true,
        ..Default::default()
    };
    ent.visio_preferences_enregistrer(
        etab,
        cast.parent_lea.user_id,
        cast.parent_lea.role.as_str(),
        p,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.visio_preferences(etab, cast.parent_lea.user_id)
            .await
            .unwrap(),
        p
    );

    ent.visio_charte_accuser_a(etab, cast.prof.user_id, 2027, t(8, 0))
        .await
        .unwrap();
    assert!(ent
        .visio_charte_lue(etab, cast.prof.user_id, 2027)
        .await
        .unwrap());
}

/// Contre-revue : l'élève ne voit que ses cours à distance, un lien interdit ferme la porte même après l'invitation, et
/// ni un transfert ni un appel terminé ne contournent les règles de la salle.
#[tokio::test]
async fn salles_du_jour_lien_interdit_transfert_et_appel_termine() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let m = ServeurSimule::new();
    let jour = NaiveDate::from_ymd_opt(2027, 2, 3).unwrap();
    let e1 = eleves_de_lea(&cast)[0];
    let s = seance(&ent, &cast).await;
    let voit = |l: &[SalleDuJour]| l.iter().any(|x| x.contexte_id == s);
    let prof = &cast.prof;

    // Un cours ordinaire n'est pas un cours à distance pour l'élève ; le professeur peut l'ouvrir.
    let l = ent
        .visio_classe_du_jour_a(etab, e1.user_id, e1.role.as_str(), jour, t(7, 0))
        .await
        .unwrap();
    assert!(!voit(&l));
    let l = ent
        .visio_classe_du_jour_a(etab, prof.user_id, prof.role.as_str(), jour, t(7, 0))
        .await
        .unwrap();
    assert!(voit(&l));
    // Dispositif « suit à distance » : le cours apparaît, sans que le professeur soit déjà là.
    let eleve_id = cast
        .eleves
        .iter()
        .find(|e| e.compte.as_ref().is_some_and(|c| c.user_id == e1.user_id))
        .unwrap()
        .id;
    let d = Uuid::new_v4();
    sql(&ent, etab, "INSERT INTO ent_visio_distance (id, etablissement_id, eleve_id, du, au, pose_par, cree_le) VALUES ($1,$2,$3,DATE '2027-02-01',DATE '2027-02-05',$4, now())", &[d, etab, eleve_id, cast.cpe.user_id]).await;
    let l = ent
        .visio_classe_du_jour_a(etab, e1.user_id, e1.role.as_str(), jour, t(7, 0))
        .await
        .unwrap();
    assert!(voit(&l));
    sql(&ent, etab, "UPDATE ent_visio_distance SET leve_le = now(), leve_par = $3 WHERE etablissement_id = $1 AND id = $2", &[etab, d, cast.cpe.user_id]).await;
    let l = ent
        .visio_classe_du_jour_a(etab, e1.user_id, e1.role.as_str(), jour, t(7, 0))
        .await
        .unwrap();
    assert!(!voit(&l));
    // Salle ouverte par le professeur : l'élève la voit.
    let s_prof = session(
        &entrer(&ent, etab, prof, Contexte::Seance, s, &m, t(8, 0))
            .await
            .unwrap(),
    );
    let l = ent
        .visio_classe_du_jour_a(etab, e1.user_id, e1.role.as_str(), jour, t(8, 1))
        .await
        .unwrap();
    assert!(voit(&l));

    // Rendez-vous de la CPE avec la mère de Léa.
    let (dir, mere) = (&cast.cpe, &cast.parent_lea);
    let rdv = Uuid::new_v4();
    sql(
        &ent,
        etab,
        "INSERT INTO ent_agenda_rdv (id, etablissement_id, eleve_id, hote_user_id, initiative, demande_par_user_id, modalite, statut, debut, fin) \
         VALUES ($1,$2,$3,$4,'personnel',$4,'visio','confirme', TIMESTAMPTZ '2027-02-03 08:00:00+00', TIMESTAMPTZ '2027-02-03 08:30:00+00')",
        &[rdv, etab, cast.eleve_lea_id, dir.user_id],
    )
    .await;
    for (u, r) in [(mere.user_id, "responsable"), (prof.user_id, "collegue")] {
        sql(
            &ent,
            etab,
            &format!("INSERT INTO ent_agenda_rdv_participant (id, etablissement_id, rdv_id, user_id, role) VALUES ($1,$2,$3,$4,'{r}')"),
            &[Uuid::new_v4(), etab, rdv, u],
        )
        .await;
    }
    let s_dir = session(
        &entrer(&ent, etab, dir, Contexte::Rdv, rdv, &m, t(8, 0))
            .await
            .unwrap(),
    );
    assert!(matches!(
        entrer(&ent, etab, mere, Contexte::Rdv, rdv, &m, t(8, 1))
            .await
            .unwrap(),
        EntreeClasse::EnAttente { .. }
    ));
    // Elle patiente : l'état le dit au lieu de prétendre qu'elle a été sortie.
    assert!(matches!(
        ent.visio_classe_etat(etab, mere.user_id, s_dir).await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Le lien est suspendu après l'invitation : la porte se ferme (CVI-17).
    let lien = "UPDATE ent_eleve_lien SET suspendu_le = $S, suspension_motif = 'Essai visio' WHERE etablissement_id = $1 AND eleve_id = $2 AND personne_id IN \
                (SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $3)";
    let ids = [etab, cast.eleve_lea_id, mere.user_id];
    sql(&ent, etab, &lien.replace("$S", "now()"), &ids).await;
    let refuse = entrer(&ent, etab, mere, Contexte::Rdv, rdv, &m, t(8, 2)).await;
    sql(&ent, etab, &lien.replace("$S", "NULL"), &ids).await;
    assert!(refuse.is_err());
    assert!(entrer(&ent, etab, mere, Contexte::Rdv, rdv, &m, t(8, 3))
        .await
        .is_ok());

    // Transfert vers une salle où l'on n'est pas attendu : refusé, et la personne reste où elle est.
    entrer(&ent, etab, e1, Contexte::Seance, s, &m, t(8, 4))
        .await
        .unwrap();
    assert!(ent
        .visio_transferer_a(
            etab,
            prof.user_id,
            prof.role.as_str(),
            s_prof,
            e1.user_id,
            s_dir,
            &m,
            t(8, 5)
        )
        .await
        .is_err());
    assert!(ent
        .visio_classe_etat(etab, e1.user_id, s_prof)
        .await
        .is_ok());

    // Appel terminé : répondre ensuite n'ouvre pas une salle vide.
    let conv = Uuid::new_v4();
    sql(&ent, etab, "INSERT INTO ent_col_conv (id, etablissement_id, nature, visibilite, nom, cree_par) VALUES ($1,$2,'salon','prive','Essai visio 2',$3)", &[conv, etab, prof.user_id]).await;
    for u in [prof.user_id, cast.cpe.user_id] {
        sql(
            &ent,
            etab,
            "INSERT INTO ent_col_membre (etablissement_id, conv_id, user_id) VALUES ($1,$2,$3)",
            &[etab, conv, u],
        )
        .await;
    }
    let a = session(
        &ent.visio_appeler_a(etab, prof.user_id, prof.role.as_str(), conv, &m, t(8, 10))
            .await
            .unwrap(),
    );
    let appel = ent
        .visio_appels_entrants_a(etab, cast.cpe.user_id, t(8, 10))
        .await
        .unwrap()[0]
        .appel_id;
    ent.visio_classe_terminer_a(etab, prof.user_id, prof.role.as_str(), a, &m, t(8, 10))
        .await
        .unwrap();
    assert!(ent
        .visio_appel_repondre_a(
            etab,
            cast.cpe.user_id,
            cast.cpe.role.as_str(),
            appel,
            true,
            &m,
            t(8, 10)
        )
        .await
        .is_err());
}
