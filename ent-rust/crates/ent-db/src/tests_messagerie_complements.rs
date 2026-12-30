//! Messagerie, lots M8 (charte, écriture discrète), M11 (conservation et droits) et M13 (analyse déterministe), contre la
//! base locale de test (feature `labo`). Un témoin précède chaque attaque.

use super::tests_messagerie_m1::{compte_eleve, labo, lit, role};
use super::tests_messagerie_m3::{boite, ouvrir_boite};
use super::*;
use ent_auth::Role;

#[tokio::test]
async fn m8_la_charte_se_publie_et_s_accepte_version_par_version() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    let c = ent.charte_messagerie_for_actor(etab, parent).await.unwrap();
    assert!(!c.acceptee);
    ent.accepter_charte_messagerie_for_actor(etab, parent, c.version)
        .await
        .unwrap();
    assert!(
        ent.charte_messagerie_for_actor(etab, parent)
            .await
            .unwrap()
            .acceptee
    );
    assert!(ent
        .publier_charte_messagerie_for_actor(etab, parent, role(Role::Parent), "Non")
        .await
        .is_err());
    let v = ent
        .publier_charte_messagerie_for_actor(etab, dir, role(Role::Direction), "Nouvelle règle.")
        .await
        .unwrap();
    let apres = ent.charte_messagerie_for_actor(etab, parent).await.unwrap();
    assert_eq!(
        (apres.version, apres.acceptee),
        (v, false),
        "une nouvelle version se relit"
    );
    assert!(
        ent.accepter_charte_messagerie_for_actor(etab, parent, c.version)
            .await
            .is_err(),
        "version dépassée"
    );
}

#[tokio::test]
async fn m8_un_eleve_ecrit_discretement_et_ses_parents_ne_lisent_rien() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, parent) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let eleve = cast.eleve_lea_id;
    let (b, _) = boite(&ent, etab, dir, "vie_scolaire", &[cpe]).await;
    let compte = compte_eleve(&ent, etab, eleve).await;
    let boites = ent
        .boites_discretes_for_actor(etab, compte, role(Role::Eleve))
        .await
        .unwrap();
    assert!(boites.iter().any(|x| x.boite_id == b));
    let o = ent
        .ecrire_discretement_for_actor(etab, compte, role(Role::Eleve), b, "J'ai peur de rentrer.")
        .await
        .unwrap();
    assert!(lit(&ent, etab, compte, Role::Eleve, o.fil_id).await);
    assert!(lit(&ent, etab, cpe, Role::Cpe, o.fil_id).await);
    assert!(!lit(&ent, etab, parent, Role::Parent, o.fil_id).await);
    let (discret,): (bool,) = sqlx::query_as("SELECT discret FROM ent_msg_fil WHERE id = $1")
        .bind(o.fil_id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert!(discret);
    assert!(ent
        .boites_discretes_for_actor(etab, parent, role(Role::Parent))
        .await
        .is_err());
}

#[tokio::test]
async fn m11_un_lot_vise_se_detruit_et_un_effacement_respecte_le_gel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, parent) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let (b, _) = boite(&ent, etab, dir, "vie_scolaire", &[cpe]).await;
    let o = ouvrir_boite(
        &ent,
        etab,
        parent,
        Role::Parent,
        b,
        cast.eleve_lea_id,
        "Ancienne question",
    )
    .await;
    let gele = ouvrir_boite(
        &ent,
        etab,
        parent,
        Role::Parent,
        b,
        cast.eleve_lea_id,
        "Question gelée",
    )
    .await;
    // Droit d'accès d'un tiers : la direction seule, avec un motif.
    let copie = ent
        .exporter_echanges_personne_for_actor(
            etab,
            dir,
            role(Role::Direction),
            parent,
            "demande écrite du 2/01",
        )
        .await
        .unwrap();
    assert!(copie.fils.iter().any(|f| f.fil_id == o.fil_id));
    assert!(ent
        .exporter_echanges_personne_for_actor(etab, cpe, role(Role::Cpe), parent, "curiosité")
        .await
        .is_err());
    // Effacement refusé sur un fil gelé.
    sqlx::query("UPDATE ent_msg_fil SET etat = 'gele' WHERE id = $1")
        .bind(gele.fil_id)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(ent
        .effacer_message_for_actor(
            etab,
            dir,
            role(Role::Direction),
            gele.message_id,
            "demande de la famille"
        )
        .await
        .is_err());
    // Lot : le fil clos depuis longtemps est visé puis détruit.
    sqlx::query("UPDATE ent_msg_fil SET etat = 'clos', clos_le = now() - interval '2 years', nature = 'famille' WHERE id = $1")
        .bind(o.fil_id)
        .execute(ent.pool())
        .await
        .unwrap();
    let lot = ent
        .proposer_lot_elimination_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    let id = lot.lot_id.expect("un fil échu");
    assert!(
        ent.executer_lot_elimination_for_actor(etab, dir, role(Role::Direction), id)
            .await
            .is_err(),
        "non visé"
    );
    ent.viser_lot_elimination_for_actor(etab, dir, role(Role::Direction), id, "visa 2027-01")
        .await
        .unwrap();
    let bilan = ent
        .executer_lot_elimination_for_actor(etab, dir, role(Role::Direction), id)
        .await
        .unwrap();
    assert!(bilan.detruits >= 1);
    let (corps,): (String,) = sqlx::query_as("SELECT corps FROM ent_msg WHERE id = $1")
        .bind(o.message_id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(corps, CONTENU_DETRUIT);
    let (intact,): (String,) = sqlx::query_as("SELECT corps FROM ent_msg WHERE id = $1")
        .bind(gele.message_id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_ne!(intact, CONTENU_DETRUIT);
}

#[tokio::test]
async fn m11_les_fils_d_un_eleve_sorti_se_closent() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, parent) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    let (b, _) = boite(&ent, etab, dir, "vie_scolaire", &[cpe]).await;
    let o = ouvrir_boite(
        &ent,
        etab,
        parent,
        Role::Parent,
        b,
        cast.eleve_lea_id,
        "Cantine",
    )
    .await;
    sqlx::query("UPDATE ent_msg_fil SET nature = 'famille' WHERE id = $1")
        .bind(o.fil_id)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_sortie = ent_aujourdhui_etab(etablissement_id) - 10 WHERE id = $1")
        .bind(cast.eleve_lea_id)
        .execute(ent.pool())
        .await
        .unwrap();
    ent.clore_fils_eleves_sortis_for_actor(etab, dir, role(Role::Direction))
        .await
        .unwrap();
    let (etat,): (String,) = sqlx::query_as("SELECT etat FROM ent_msg_fil WHERE id = $1")
        .bind(o.fil_id)
        .fetch_one(ent.pool())
        .await
        .unwrap();
    assert_eq!(etat, "clos");
}

#[tokio::test]
async fn m13_l_analyse_est_reservee_au_personnel_qui_lit_le_fil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, parent, prof) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
    );
    let (b, _) = boite(&ent, etab, dir, "vie_scolaire", &[cpe]).await;
    let o = ouvrir_boite(
        &ent,
        etab,
        parent,
        Role::Parent,
        b,
        cast.eleve_lea_id,
        "Absence de demain",
    )
    .await;
    let a = ent
        .analyser_fil_for_actor(etab, cpe, role(Role::Cpe), o.fil_id)
        .await
        .unwrap();
    assert_eq!(a.carte_proposee, Some("justifier_absence"));
    assert!(ent
        .analyser_fil_for_actor(etab, parent, role(Role::Parent), o.fil_id)
        .await
        .is_err());
    assert!(ent
        .analyser_fil_for_actor(etab, prof, role(Role::Prof), o.fil_id)
        .await
        .is_err());
    let r = ent
        .resume_boite_for_actor(etab, cpe, role(Role::Cpe), b)
        .await
        .unwrap();
    assert!(r.total >= 1 && r.prioritaires.iter().any(|p| p.0 == o.fil_id));
}
