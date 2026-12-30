//! Messagerie, lot M10 (protection) : retrait par modération, restriction et réexamen, supervision motivée, export,
//! comportement, gels. Chaque refus a son témoin : le même geste par l'acteur légitime réussit.

use super::tests_messagerie_m1::{ecrit, labo, lit, ouvrir_un, role};
use super::tests_messagerie_m3::{boite, ouvrir_boite};
use super::*;
use ent_auth::Role;
use uuid::Uuid;

async fn scalaire(ent: &PgEnt, sql: &str, id: Uuid) -> i64 {
    sqlx::query_scalar(sql)
        .bind(id)
        .fetch_one(ent.pool())
        .await
        .unwrap()
}

async fn message_de(ent: &PgEnt, fil: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM ent_msg WHERE fil_id = $1 ORDER BY created_at LIMIT 1")
        .bind(fil)
        .fetch_one(ent.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn m10d_retrait_par_moderation() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (dir, cpe, lily, harry) = (
        c.direction.user_id,
        c.cpe.user_id,
        c.parent_lea.user_id,
        c.eleve_lea_id,
    );
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Retrait").await;
    let msg = message_de(&ent, o.fil.id).await;
    for (u, r) in [(cpe, Role::Cpe), (lily, Role::Parent)] {
        assert!(matches!(
            ent.retirer_par_moderation_for_actor(etab, u, role(r), msg, "injure")
                .await,
            Err(EntDbError::Forbidden)
        ));
    }
    assert!(ent
        .retirer_par_moderation_for_actor(
            etab,
            dir,
            role(Role::Direction),
            Uuid::new_v4(),
            "injure"
        )
        .await
        .is_err());
    assert!(ent
        .retirer_par_moderation_for_actor(etab, dir, role(Role::Direction), msg, "parce que")
        .await
        .is_err());
    // Un autre établissement ne retire rien ici.
    let (_, autre) = labo().await.unwrap();
    assert!(ent
        .retirer_par_moderation_for_actor(
            autre.etablissement_id,
            autre.direction.user_id,
            role(Role::Direction),
            msg,
            "injure"
        )
        .await
        .is_err());
    ent.retirer_par_moderation_for_actor(etab, dir, role(Role::Direction), msg, "injure")
        .await
        .unwrap();
    let (_, lus) = ent
        .list_messages_for_actor(etab, lily, role(Role::Parent), o.fil.id)
        .await
        .unwrap();
    assert!(lus
        .iter()
        .any(|m| m.message.corps == "Message retiré par l'établissement."));
    // Preuve conservée.
    let corps: String = sqlx::query_scalar("SELECT corps FROM ent_msg WHERE id = $1")
        .bind(msg)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert!(!corps.starts_with("Message retiré"));
    assert!(ent
        .retirer_par_moderation_for_actor(etab, dir, role(Role::Direction), msg, "injure")
        .await
        .is_err());
    // Un fil gelé ne perd aucun message.
    let g = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Gelé").await;
    let m2 = message_de(&ent, g.fil.id).await;
    ent.geler_fil_for_actor(etab, dir, role(Role::Direction), g.fil.id, "procedure")
        .await
        .unwrap();
    assert!(matches!(
        ent.retirer_par_moderation_for_actor(etab, dir, role(Role::Direction), m2, "injure")
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
}

#[tokio::test]
async fn m10d_restriction_et_reexamen() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (dir, cpe, lily, tom, harry) = (
        c.direction.user_id,
        c.cpe.user_id,
        c.parent_lea.user_id,
        c.parent_tom.user_id,
        c.eleve_lea_id,
    );
    let (vs, _) = boite(&ent, etab, dir, "vie_scolaire", &[cpe]).await;
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Restriction").await;
    assert!(ecrit(&ent, etab, lily, Role::Parent, o.fil.id, "avant").await);
    let d = role(Role::Direction);
    // Seule la direction restreint, et seulement une famille ou un élève.
    assert!(ent
        .restreindre_for_actor(
            etab,
            cpe,
            role(Role::Cpe),
            lily,
            "lecture_seule",
            "harcelement",
            None
        )
        .await
        .is_err());
    assert!(ent
        .restreindre_for_actor(etab, dir, d, cpe, "lecture_seule", "harcelement", None)
        .await
        .is_err());
    assert!(ent
        .restreindre_for_actor(etab, dir, d, lily, "muet", "harcelement", None)
        .await
        .is_err());
    let id = ent
        .restreindre_for_actor(etab, dir, d, lily, "lecture_seule", "volume_excessif", None)
        .await
        .unwrap();
    assert!(ent
        .restreindre_for_actor(etab, dir, d, lily, "boite_seulement", "autre", None)
        .await
        .is_err());
    let refus = |r: Result<domain_eleve::Message, EntDbError>| {
        matches!(r, Err(EntDbError::ConflitDossier(_)))
    };
    let rep = |u: Uuid| domain_eleve::RepondreFil {
        etablissement_id: etab,
        fil_id: o.fil.id,
        corps: "après".into(),
        actor_user_id: u,
    };
    assert!(refus(
        ent.repondre_fil_for_actor(role(Role::Parent), rep(lily))
            .await
    ));
    // Lecture conservée ; aucun fil orphelin à l'ouverture refusée, ni vers la boîte en lecture seule.
    assert!(lit(&ent, etab, lily, Role::Parent, o.fil.id).await);
    let avant = scalaire(
        &ent,
        "SELECT count(*) FROM ent_msg_fil WHERE etablissement_id = $1",
        etab,
    )
    .await;
    assert!(ent
        .ouvrir_fils_for_actor(
            role(Role::Parent),
            domain_eleve::OuvrirFil {
                etablissement_id: etab,
                eleve_id: harry,
                sujet: "x".into(),
                premier_message: "y".into(),
                actor_user_id: lily
            },
            Default::default()
        )
        .await
        .is_err());
    assert!(ent
        .ouvrir_fil_boite_for_actor(etab, lily, role(Role::Parent), vs, harry, "s", "c")
        .await
        .is_err());
    assert_eq!(
        scalaire(
            &ent,
            "SELECT count(*) FROM ent_msg_fil WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant
    );
    // Filet : aucune écriture directe non plus.
    assert!(sqlx::query(
        "INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at) VALUES ($1,$2,$3,$4,'x',now())")
        .bind(Uuid::new_v4()).bind(etab).bind(o.fil.id).bind(lily)
        .execute(ent.pool()).await.is_err());
    // Les autres ne sont pas touchés.
    assert!(ecrit(&ent, etab, cpe, Role::Cpe, o.fil.id, "réponse").await);
    let ma = ent
        .ma_restriction_for_actor(etab, lily)
        .await
        .unwrap()
        .expect("ma restriction");
    assert!(ma.peut_demander && ma.information == INFORMATION_PAR_DEFAUT);
    assert!(ent
        .ma_restriction_for_actor(etab, tom)
        .await
        .unwrap()
        .is_none());
    assert!(ent
        .demander_reexamen_for_actor(etab, tom, "pourquoi ?")
        .await
        .is_err());
    ent.demander_reexamen_for_actor(etab, lily, "Je souhaite un réexamen.")
        .await
        .unwrap();
    assert!(ent
        .demander_reexamen_for_actor(etab, lily, "encore")
        .await
        .is_err());
    let l = ent.restrictions_for_actor(etab, d).await.unwrap();
    let demande = l
        .iter()
        .find(|r| r.id == id)
        .and_then(|r| r.demande.clone())
        .expect("demande");
    assert!(ent
        .restrictions_for_actor(etab, role(Role::Cpe))
        .await
        .is_err());
    assert!(ent
        .decider_reexamen_for_actor(etab, dir, d, demande.id, "maintenue", "  ")
        .await
        .is_err());
    ent.decider_reexamen_for_actor(
        etab,
        dir,
        d,
        demande.id,
        "maintenue",
        "Les envois restent trop nombreux.",
    )
    .await
    .unwrap();
    let ma = ent
        .ma_restriction_for_actor(etab, lily)
        .await
        .unwrap()
        .unwrap();
    assert!(!ma.peut_demander, "une demande par 30 jours");
    assert_eq!(
        ma.derniere_reponse.as_deref(),
        Some("Les envois restent trop nombreux.")
    );
    sqlx::query("UPDATE ent_msg_reexamen SET demande_le = now() - interval '31 days' WHERE etablissement_id = $1")
        .bind(etab).execute(ent.pool()).await.unwrap();
    ent.demander_reexamen_for_actor(etab, lily, "Deuxième demande.")
        .await
        .unwrap();
    let l = ent.restrictions_for_actor(etab, d).await.unwrap();
    let demande = l
        .iter()
        .find(|r| r.id == id)
        .and_then(|r| r.demande.clone())
        .unwrap();
    ent.decider_reexamen_for_actor(etab, dir, d, demande.id, "levee", "Apaisement.")
        .await
        .unwrap();
    assert!(ecrit(&ent, etab, lily, Role::Parent, o.fil.id, "de nouveau").await);
    // « Boîte seulement » : la boîte reste ouverte, les fils ordinaires non.
    ent.restreindre_for_actor(
        etab,
        dir,
        d,
        lily,
        "boite_seulement",
        "harcelement",
        Some("Écrivez à la vie scolaire."),
    )
    .await
    .unwrap();
    assert!(refus(
        ent.repondre_fil_for_actor(role(Role::Parent), rep(lily))
            .await
    ));
    let b = ouvrir_boite(&ent, etab, lily, Role::Parent, vs, harry, "Par la boîte").await;
    assert!(ecrit(&ent, etab, lily, Role::Parent, b.fil_id, "suite").await);
}

#[tokio::test]
async fn m10e_supervision_motivee_journal_et_export() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (dir, cpe, lily, harry) = (
        c.direction.user_id,
        c.cpe.user_id,
        c.parent_lea.user_id,
        c.eleve_lea_id,
    );
    let prof = c.prof.user_id;
    let d = role(Role::Direction);
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Supervision").await;
    let motif = "Plainte de la famille sur les propos tenus";
    // R-M53 : sans clause attestée, aucune supervision.
    assert!(matches!(
        ent.ouvrir_supervision_for_actor(etab, dir, d, o.fil.id, motif)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(ent
        .attester_charte_supervision_for_actor(etab, cpe, role(Role::Cpe), Some("Charte v3"))
        .await
        .is_err());
    ent.attester_charte_supervision_for_actor(etab, dir, d, Some("Charte v3"))
        .await
        .unwrap();
    assert!(ent
        .ouvrir_supervision_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, motif)
        .await
        .is_err());
    assert!(ent
        .ouvrir_supervision_for_actor(etab, dir, d, o.fil.id, "court")
        .await
        .is_err());
    let (avant_part, avant_acc) = (
        scalaire(
            &ent,
            "SELECT count(*) FROM ent_msg_participant WHERE fil_id = $1",
            o.fil.id,
        )
        .await,
        scalaire(
            &ent,
            "SELECT count(*) FROM ent_msg_accuse WHERE etablissement_id = $1",
            etab,
        )
        .await,
    );
    let s = ent
        .ouvrir_supervision_for_actor(etab, dir, d, o.fil.id, motif)
        .await
        .unwrap();
    let lu = ent
        .lire_supervision_for_actor(etab, dir, d, s.id)
        .await
        .unwrap();
    assert_eq!(lu.messages.len(), 1);
    // Ni participation ni accusé : la famille ne voit pas « lu ».
    assert_eq!(
        scalaire(
            &ent,
            "SELECT count(*) FROM ent_msg_participant WHERE fil_id = $1",
            o.fil.id
        )
        .await,
        avant_part
    );
    assert_eq!(
        scalaire(
            &ent,
            "SELECT count(*) FROM ent_msg_accuse WHERE etablissement_id = $1",
            etab
        )
        .await,
        avant_acc
    );
    // La supervision est personnelle.
    let autre_dir = c
        .directions
        .iter()
        .map(|p| p.user_id)
        .find(|u| *u != dir)
        .unwrap_or(c.admin.user_id);
    assert!(ent
        .lire_supervision_for_actor(etab, autre_dir, d, s.id)
        .await
        .is_err());
    assert!(ent
        .lire_supervision_for_actor(etab, lily, role(Role::Parent), s.id)
        .await
        .is_err());
    // Référent désigné : ouvre ; retiré : ne lit plus.
    ent.designer_referent_supervision_for_actor(etab, dir, d, cpe)
        .await
        .unwrap();
    let s2 = ent
        .ouvrir_supervision_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, motif)
        .await
        .unwrap();
    ent.retirer_referent_supervision_for_actor(etab, dir, d, cpe)
        .await
        .unwrap();
    assert!(ent
        .lire_supervision_for_actor(etab, cpe, role(Role::Cpe), s2.id)
        .await
        .is_err());
    // Expirée.
    let perimee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_msg_journal_sensible (id, etablissement_id, fil_id, acteur_user_id, nature, motif, expire_le)
                 VALUES ($1,$2,$3,$4,'supervision_ouverte',$5, now() - interval '1 minute')")
        .bind(perimee).bind(etab).bind(o.fil.id).bind(dir).bind(motif).execute(ent.pool()).await.unwrap();
    assert!(ent
        .lire_supervision_for_actor(etab, dir, d, perimee)
        .await
        .is_err());
    // Journal : direction seulement, en ajout seul.
    let j = ent.journal_sensible_for_actor(etab, d).await.unwrap();
    assert!(
        j.iter().any(|e| e.nature == "supervision_lue")
            && j.iter().any(|e| e.motif.as_deref() == Some(motif))
    );
    assert!(ent
        .journal_sensible_for_actor(etab, role(Role::Cpe))
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_msg_journal_sensible WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool())
            .await
            .is_err()
    );
    // C3 : jamais.
    let (inf, _) = boite(&ent, etab, dir, "infirmerie", &[c.infirmieres[0].user_id]).await;
    let c3 = ouvrir_boite(&ent, etab, lily, Role::Parent, inf, harry, "Santé").await;
    assert!(matches!(
        ent.ouvrir_supervision_for_actor(etab, dir, d, c3.fil_id, motif)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // R-M46 : un fil interne « personnel » n'est pas supervisable ; la supervision déjà ouverte se ferme.
    let i = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Entre collègues").await;
    assert!(ent
        .marquer_fil_personnel_for_actor(etab, cpe, role(Role::Cpe), i.fil.id, true)
        .await
        .is_err());
    sqlx::query("UPDATE ent_msg_fil SET nature = 'interne' WHERE id = $1")
        .bind(i.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let si = ent
        .ouvrir_supervision_for_actor(etab, dir, d, i.fil.id, motif)
        .await
        .unwrap();
    assert!(ent
        .marquer_fil_personnel_for_actor(etab, prof, role(Role::Prof), i.fil.id, true)
        .await
        .is_err());
    ent.marquer_fil_personnel_for_actor(etab, cpe, role(Role::Cpe), i.fil.id, true)
        .await
        .unwrap();
    assert!(ent
        .lire_supervision_for_actor(etab, dir, d, si.id)
        .await
        .is_err());
    assert!(ent
        .ouvrir_supervision_for_actor(etab, dir, d, i.fil.id, motif)
        .await
        .is_err());
    // Charte retirée : plus aucune lecture.
    ent.attester_charte_supervision_for_actor(etab, dir, d, None)
        .await
        .unwrap();
    assert!(ent
        .lire_supervision_for_actor(etab, dir, d, s.id)
        .await
        .is_err());

    // Export : fil gelé au préalable, direction, journalisé avec l'empreinte du document.
    assert!(matches!(
        ent.exporter_fil_plainte_for_actor(etab, dir, d, o.fil.id, motif, "PV 2026-12")
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    ent.geler_fil_for_actor(etab, dir, d, o.fil.id, "procedure")
        .await
        .unwrap();
    assert!(ent
        .exporter_fil_plainte_for_actor(etab, cpe, role(Role::Cpe), o.fil.id, motif, "PV 2026-12")
        .await
        .is_err());
    assert!(ent
        .exporter_fil_plainte_for_actor(etab, dir, d, o.fil.id, motif, "")
        .await
        .is_err());
    let pdf = ent
        .exporter_fil_plainte_for_actor(etab, dir, d, o.fil.id, motif, "PV 2026-12")
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    let attendu = format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(&pdf));
    let j = ent.journal_sensible_for_actor(etab, d).await.unwrap();
    assert!(j
        .iter()
        .any(|e| e.nature == "export_plainte" && e.empreinte.as_deref() == Some(attendu.as_str())));
}

#[tokio::test]
async fn m10f_comportement_gels_et_information_preoccupante() {
    let Some((ent, c)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = c.etablissement_id;
    let (dir, cpe, lily, tom, harry) = (
        c.direction.user_id,
        c.cpe.user_id,
        c.parent_lea.user_id,
        c.parent_tom.user_id,
        c.eleve_lea_id,
    );
    let d = role(Role::Direction);
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Comportement").await;
    let personnes = ent
        .personnes_du_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil.id)
        .await
        .unwrap();
    assert!(personnes.iter().any(|p| p.user_id == lily));
    assert!(ent
        .personnes_du_fil_for_actor(etab, lily, role(Role::Parent), o.fil.id)
        .await
        .is_err());
    let recit = "Vingt messages insultants depuis lundi.";
    assert!(ent
        .signaler_comportement_for_actor(
            etab,
            lily,
            role(Role::Parent),
            tom,
            None,
            "injures",
            recit
        )
        .await
        .is_err());
    // La personne visée doit être dans le fil désigné, et être une famille ou un élève.
    assert!(ent
        .signaler_comportement_for_actor(
            etab,
            cpe,
            role(Role::Cpe),
            tom,
            Some(o.fil.id),
            "injures",
            recit
        )
        .await
        .is_err());
    assert!(ent
        .signaler_comportement_for_actor(etab, cpe, role(Role::Cpe), dir, None, "injures", recit)
        .await
        .is_err());
    let id = ent
        .signaler_comportement_for_actor(
            etab,
            cpe,
            role(Role::Cpe),
            lily,
            Some(o.fil.id),
            "harcelement",
            recit,
        )
        .await
        .unwrap();
    assert!(ent
        .comportements_for_actor(etab, role(Role::Cpe))
        .await
        .is_err());
    assert!(ent
        .comportements_for_actor(etab, d)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == id && x.vise_user_id == lily));
    // Le harcèlement a gelé le fil.
    let gels = ent.gels_for_actor(etab, d).await.unwrap();
    let g = gels.iter().find(|g| g.fil_id == o.fil.id).expect("gel");
    assert!(!g.a_revoir && g.motif == "harcelement");
    assert!(ent.gels_for_actor(etab, role(Role::Cpe)).await.is_err());
    ent.traiter_comportement_for_actor(etab, dir, d, id, "restriction")
        .await
        .unwrap();
    assert!(ent
        .traiter_comportement_for_actor(etab, dir, d, id, "classe")
        .await
        .is_err());
    // Revue annuelle.
    sqlx::query("UPDATE ent_msg_gel SET pose_le = now() - interval '13 months' WHERE fil_id = $1")
        .bind(o.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let a_revoir = |l: &[GelActif]| l.iter().any(|g| g.fil_id == o.fil.id && g.a_revoir);
    assert!(a_revoir(&ent.gels_for_actor(etab, d).await.unwrap()));
    assert!(ent
        .maintenir_gel_for_actor(
            etab,
            cpe,
            role(Role::Cpe),
            o.fil.id,
            "Procédure toujours ouverte"
        )
        .await
        .is_err());
    assert!(ent
        .maintenir_gel_for_actor(etab, dir, d, o.fil.id, "non")
        .await
        .is_err());
    ent.maintenir_gel_for_actor(etab, dir, d, o.fil.id, "Procédure toujours ouverte")
        .await
        .unwrap();
    assert!(!a_revoir(&ent.gels_for_actor(etab, d).await.unwrap()));
    // Information préoccupante : gel, élève rendu, rien pour la famille.
    let p = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Révélation").await;
    assert!(ent
        .information_preoccupante_depuis_fil_for_actor(
            etab,
            c.prof.user_id,
            role(Role::Prof),
            p.fil.id
        )
        .await
        .is_err());
    assert!(ent
        .information_preoccupante_depuis_fil_for_actor(etab, lily, role(Role::Parent), p.fil.id)
        .await
        .is_err());
    assert_eq!(
        ent.information_preoccupante_depuis_fil_for_actor(etab, cpe, role(Role::Cpe), p.fil.id)
            .await
            .unwrap(),
        harry
    );
    assert!(ent
        .gels_for_actor(etab, d)
        .await
        .unwrap()
        .iter()
        .any(|g| g.fil_id == p.fil.id && g.motif == "maltraitance"));
}
