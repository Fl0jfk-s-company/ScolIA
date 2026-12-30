//! Messagerie, lot M7a (`docs/socles/16_MESSAGERIE.md` §18, §19.6 ; R-M35, R-M36 ; Q-M16 ; CM-63) : mots du carnet et prise
//! de connaissance signée, contre la base locale de test (feature `labo`). Un **témoin** précède chaque attaque.
//!
//! | Exigence | Test(s) |
//! |---|---|
//! | un mot est un message `mot` d'un fil `carnet` ; la famille le lit, signe une fois ; preuve (version, empreinte) | `m7_mot_ecrit_lu_et_signe` |
//! | personnel : voit qui a signé ; famille : jamais la liste | `m7_mot_ecrit_lu_et_signe` |
//! | R-M35 : un mineur ne signe pas ; un tiers (autre famille) ne lit ni ne signe ; interdiction de communication | `m7_signature_refusee_mineur_tiers_interdit` |
//! | D7 : sans droit sur l'élève, on n'écrit pas ; validation (observation sans catégorie) | `m7_ecriture_droits_et_validation` |
//! | un mot signé ne se corrige plus ; la signature est en ajout seul | `m7_mot_signe_fige_et_signature_ajout_seul` |
//! | MSG-243 : signatures manquantes | `m7_signatures_manquantes` |
//! | messagerie fermée à un parent : ni attendu pour « les deux », ni auteur d'un mot | `m7_messagerie_fermee_ni_attendue_ni_ecrite` |
//! | séparation entre établissements (RLS) | `m7_isolation_entre_etablissements` |

use super::tests_messagerie_m0a::poser_interdiction;
use super::tests_messagerie_m1::{compte_eleve, labo, role};
use super::*;
use crate::msg_m7::EcrireMot;
use ent_auth::Role;
use uuid::Uuid;

fn mot(etab: Uuid, eleve: Uuid, auteur: Uuid, signature: bool) -> EcrireMot {
    EcrireMot {
        etablissement_id: etab,
        eleve_id: eleve,
        actor_user_id: auteur,
        type_mot: "information".into(),
        categorie: None,
        corps: "Sortie au musée jeudi : prévoir un pique-nique.".into(),
        signature_requise: signature,
        signature_des_deux: false,
        responsables_seulement: false,
    }
}

#[test]
fn m7_validation_pure() {
    let base = mot(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), true);
    assert!(crate::msg_m7::valider_mot(&base).is_ok());
    let mut m = base.clone();
    m.type_mot = "observation".into();
    assert!(
        crate::msg_m7::valider_mot(&m).is_err(),
        "observation sans catégorie"
    );
    m.categorie = Some("travail".into());
    assert!(crate::msg_m7::valider_mot(&m).is_ok());
    let mut m = base.clone();
    m.categorie = Some("travail".into());
    assert!(
        crate::msg_m7::valider_mot(&m).is_err(),
        "catégorie hors observation"
    );
    let mut m = base.clone();
    m.type_mot = "mot_famille".into();
    assert!(crate::msg_m7::valider_mot(&m).is_err(), "mot_famille : M7b");
    let mut m = base.clone();
    m.signature_requise = false;
    m.signature_des_deux = true;
    assert!(
        crate::msg_m7::valider_mot(&m).is_err(),
        "« les deux » sans signature"
    );
    let mut m = base;
    m.corps = "   ".into();
    assert!(crate::msg_m7::valider_mot(&m).is_err());
}

#[tokio::test]
async fn m7_mot_ecrit_lu_et_signe() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let ecrits = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, true))
        .await
        .expect("écriture");
    assert!(!ecrits.is_empty());
    let m = &ecrits[0];
    let (nature, type_msg): (String, String) = sqlx::query_as(
        "SELECT f.nature, m.type FROM ent_msg m JOIN ent_msg_fil f ON f.id = m.fil_id WHERE m.id = $1",
    )
    .bind(m.message_id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!((nature.as_str(), type_msg.as_str()), ("carnet", "mot"));

    // La famille lit le mot, non signé, sans la liste des signataires.
    let carnet = ent
        .carnet_de_l_eleve_for_actor(etab, lily, role(Role::Parent), harry)
        .await
        .expect("lecture famille");
    let v = carnet
        .iter()
        .find(|v| v.message_id == m.message_id)
        .expect("le mot est lu");
    assert!(v.signature_requise && !v.signature_complete && !v.signe_par_moi);
    assert!(v.signatures.is_none());
    assert!(!serde_json::to_string(&carnet)
        .unwrap()
        .contains("signatures"));

    // Signature : une fois ; preuve posée.
    let s = ent
        .signer_mot_for_actor(etab, lily, role(Role::Parent), m.message_id)
        .await
        .expect("signature");
    assert_eq!(s.qualite, "titulaire");
    assert!(s.signature_complete, "un seul titulaire suffit (Q-M16)");
    let e = ent
        .signer_mot_for_actor(etab, lily, role(Role::Parent), m.message_id)
        .await
        .expect_err("deux fois");
    assert!(matches!(e, EntDbError::ConflitDossier(_)), "{e:?}");
    let (version, empreinte): (i32, String) = sqlx::query_as(
        "SELECT version_signee, empreinte_signee FROM ent_msg_mot_signature WHERE message_id = $1",
    )
    .bind(m.message_id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(version, 1);
    assert_eq!(empreinte.len(), 64);

    // Le personnel voit qui a signé ; la famille voit « signé par moi ».
    let staff = ent
        .carnet_de_l_eleve_for_actor(etab, cpe, role(Role::Cpe), harry)
        .await
        .expect("lecture personnel");
    let vs = staff.iter().find(|v| v.message_id == m.message_id).unwrap();
    assert_eq!(vs.signatures.as_ref().map(Vec::len), Some(1));
    let fam = ent
        .carnet_de_l_eleve_for_actor(etab, lily, role(Role::Parent), harry)
        .await
        .unwrap();
    assert!(
        fam.iter()
            .find(|v| v.message_id == m.message_id)
            .unwrap()
            .signe_par_moi
    );
}

#[tokio::test]
async fn m7_signature_refusee_mineur_tiers_interdit() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, lily, harry) = (
        cast.cpe.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
        cast.eleve_lea_id,
    );
    let narcissa = cast.parent_tom.user_id;
    let m = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, true))
        .await
        .unwrap()
        .remove(0);

    // Un mineur ne signe pas (R-M35).
    let compte = compte_eleve(&ent, etab, harry).await;
    let e = ent
        .signer_mot_for_actor(etab, compte, role(Role::Eleve), m.message_id)
        .await
        .expect_err("mineur");
    assert!(
        matches!(e, EntDbError::Forbidden | EntDbError::Domain(_)),
        "{e:?}"
    );
    // Un parent d'un autre élève ne lit ni ne signe : 404 uniforme.
    let e = ent
        .signer_mot_for_actor(etab, narcissa, role(Role::Parent), m.message_id)
        .await
        .expect_err("tiers");
    assert!(
        matches!(
            e,
            EntDbError::Domain(domain_eleve::DomainError::MsgFilIntrouvable)
        ),
        "{e:?}"
    );
    assert!(ent
        .carnet_de_l_eleve_for_actor(etab, narcissa, role(Role::Parent), harry)
        .await
        .is_err());
    // Le personnel ne signe pas.
    assert!(ent
        .signer_mot_for_actor(etab, cpe, role(Role::Cpe), m.message_id)
        .await
        .is_err());

    // D1 : le titulaire visé par une interdiction de communication ne lit plus et ne signe plus.
    poser_interdiction(&ent, etab, harry, lily, dir).await;
    let lu = ent
        .carnet_de_l_eleve_for_actor(etab, lily, role(Role::Parent), harry)
        .await;
    assert!(
        lu.map(|v| v.iter().all(|x| x.message_id != m.message_id))
            .unwrap_or(true),
        "interdit : rien à lire"
    );
    assert!(ent
        .signer_mot_for_actor(etab, lily, role(Role::Parent), m.message_id)
        .await
        .is_err());
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_msg_mot_signature WHERE message_id = $1")
            .bind(m.message_id)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(n, 0, "aucune signature posée");
}

#[tokio::test]
async fn m7_ecriture_droits_et_validation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, compta, lily, harry) = (
        cast.cpe.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
        cast.eleve_lea_id,
    );
    // Témoin : la CPE écrit.
    assert!(ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, false))
        .await
        .is_ok());
    // Attaques : comptabilité, parent.
    let e = ent
        .ecrire_mot_for_actor(role(Role::Compta), mot(etab, harry, compta, false))
        .await
        .expect_err("compta");
    assert!(matches!(e, EntDbError::Forbidden), "{e:?}");
    let e = ent
        .ecrire_mot_for_actor(role(Role::Parent), mot(etab, harry, lily, false))
        .await
        .expect_err("parent");
    assert!(matches!(e, EntDbError::Forbidden), "{e:?}");
    // Observation sans catégorie : refus avant toute écriture.
    let avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_msg_mot WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    let mut o = mot(etab, harry, cpe, false);
    o.type_mot = "observation".into();
    assert!(ent
        .ecrire_mot_for_actor(role(Role::Cpe), o.clone())
        .await
        .is_err());
    o.categorie = Some("comportement".into());
    o.responsables_seulement = true;
    assert!(ent.ecrire_mot_for_actor(role(Role::Cpe), o).await.is_ok());
    let apres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_msg_mot WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    assert_eq!(apres, avant + 1);
    // Le fil carnet est réutilisé : un seul fil par foyer.
    let fils: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_msg_fil WHERE eleve_id = $1 AND nature = 'carnet' AND created_by_user_id = $2",
    )
    .bind(harry)
    .bind(cpe)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(fils, 1);
}

#[tokio::test]
async fn m7_mot_signe_fige_et_signature_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let m = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, true))
        .await
        .unwrap()
        .remove(0);
    // Témoin : avant signature le texte se corrige.
    sqlx::query("UPDATE ent_msg SET corps = corps || ' (précision)' WHERE id = $1")
        .bind(m.message_id)
        .execute(ent.pool())
        .await
        .expect("correction avant signature");
    ent.signer_mot_for_actor(etab, lily, role(Role::Parent), m.message_id)
        .await
        .unwrap();
    assert!(
        sqlx::query("UPDATE ent_msg SET corps = 'autre' WHERE id = $1")
            .bind(m.message_id)
            .execute(ent.pool())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_msg_mot_signature SET qualite = 'eleve_majeur' WHERE message_id = $1"
    )
    .bind(m.message_id)
    .execute(ent.pool())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_msg_mot_signature WHERE message_id = $1")
            .bind(m.message_id)
            .execute(ent.pool())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn m7_signatures_manquantes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, compta, harry) = (
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.compta.user_id,
        cast.eleve_lea_id,
    );
    let m = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, true))
        .await
        .unwrap()
        .remove(0);
    let manquants = ent
        .mots_a_signer_for_actor(etab, cpe, role(Role::Cpe), Some(harry))
        .await
        .unwrap();
    assert!(
        manquants.iter().any(|x| x.message_id == m.message_id),
        "témoin : le mot manque"
    );
    ent.signer_mot_for_actor(etab, lily, role(Role::Parent), m.message_id)
        .await
        .unwrap();
    let manquants = ent
        .mots_a_signer_for_actor(etab, cpe, role(Role::Cpe), None)
        .await
        .unwrap();
    assert!(
        manquants.iter().all(|x| x.message_id != m.message_id),
        "signé : plus attendu"
    );
    assert!(ent
        .mots_a_signer_for_actor(etab, compta, role(Role::Compta), Some(harry))
        .await
        .is_err());
    assert!(ent
        .mots_a_signer_for_actor(etab, lily, role(Role::Parent), None)
        .await
        .is_err());
}

#[tokio::test]
async fn m7_isolation_entre_etablissements() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, harry) = (cast.cpe.user_id, cast.eleve_lea_id);
    let m = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, true))
        .await
        .unwrap()
        .remove(0);
    let autre = Uuid::new_v4();
    let e = ent
        .signer_mot_for_actor(
            autre,
            cast.parent_lea.user_id,
            role(Role::Parent),
            m.message_id,
        )
        .await;
    assert!(e.is_err(), "un autre établissement ne voit pas le mot");
}

#[tokio::test]
async fn m7b_mot_famille_ecrit_lu_du_personnel_et_refus() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, dir, lily, harry) = (
        cast.cpe.user_id,
        cast.direction.user_id,
        cast.parent_lea.user_id,
        cast.eleve_lea_id,
    );
    let narcissa = cast.parent_tom.user_id;
    let p = role(Role::Parent);
    // Témoin : le titulaire écrit.
    let m = ent
        .ecrire_mot_famille_for_actor(
            etab,
            lily,
            p,
            harry,
            "retard",
            "Harry arrivera à 9 h demain (rendez-vous médical).",
        )
        .await
        .expect("mot de famille");
    let (nature, type_msg, origine): (String, String, String) = sqlx::query_as(
        "SELECT f.nature, m.type, f.origine FROM ent_msg m JOIN ent_msg_fil f ON f.id = m.fil_id WHERE m.id = $1",
    )
    .bind(m.message_id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(
        (nature.as_str(), type_msg.as_str(), origine.as_str()),
        ("carnet", "mot", "famille")
    );
    // Le personnel qui suit l'élève le lit ; la famille aussi.
    for (u, r) in [(cpe, Role::Cpe), (lily, Role::Parent)] {
        let c = ent
            .carnet_de_l_eleve_for_actor(etab, u, role(r), harry)
            .await
            .expect("lecture");
        let v = c
            .iter()
            .find(|v| v.message_id == m.message_id)
            .expect("mot lu");
        assert_eq!(
            (v.type_mot.as_str(), v.objet.as_deref()),
            ("mot_famille", Some("retard"))
        );
    }
    // Attaques : tiers, personnel, objet inconnu, texte vide, parent sans droit « vie scolaire ».
    assert!(ent
        .ecrire_mot_famille_for_actor(etab, narcissa, p, harry, "retard", "x")
        .await
        .is_err());
    assert!(ent
        .ecrire_mot_famille_for_actor(etab, cpe, role(Role::Cpe), harry, "retard", "x")
        .await
        .is_err());
    assert!(ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "sanction", "x")
        .await
        .is_err());
    assert!(ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "retard", "  ")
        .await
        .is_err());
    let tom = cast.eleve_tom_id;
    assert!(
        ent.ecrire_mot_famille_for_actor(etab, narcissa, p, tom, "retard", "x")
            .await
            .is_err(),
        "Narcissa n'a pas le droit « vie scolaire » sur Draco"
    );
    // D1 : interdite de communication, elle n'écrit plus.
    poser_interdiction(&ent, etab, harry, lily, dir).await;
    assert!(ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "retard", "après")
        .await
        .is_err());
}

/// Un fil carnet gelé refuse tout nouveau mot (famille et personnel, aucun foyer servi à moitié) ; un fil clos n'est
/// jamais réutilisé : le mot ouvre un nouveau fil, l'ancien garde sa date de clôture.
#[tokio::test]
async fn m7_mot_refuse_si_carnet_gele_et_nouveau_fil_si_clos() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    // Second foyer : un carnet par foyer.
    let james = super::tests_messagerie_m1::nouvel_utilisateur(&ent, etab, "parent", "James").await;
    let foyer = super::tests_messagerie_m1::nouveau_foyer(&ent, etab).await;
    super::tests_messagerie_m1::lier(&ent, etab, harry, james, Some(foyer)).await;
    let p = role(Role::Parent);
    let nb_mots = || {
        let ent = &ent;
        async move {
            sqlx::query_scalar::<_, i64>(
                "SELECT count(*) FROM ent_msg_mot WHERE etablissement_id = $1",
            )
            .bind(etab)
            .fetch_one(ent.pool())
            .await
            .unwrap()
        }
    };
    let etat = |fil: Uuid, sql: &'static str| {
        let ent = &ent;
        async move {
            sqlx::query(sql)
                .bind(fil)
                .execute(ent.pool())
                .await
                .unwrap()
        }
    };
    // Témoin : un mot par foyer, puis la famille écrit dans le fil de son foyer.
    let ecrits = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, false))
        .await
        .expect("témoin");
    assert_eq!(ecrits.len(), 2);
    let ancien = ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "retard", "Retard")
        .await
        .expect("témoin")
        .fil_id;
    assert!(
        ecrits.iter().any(|m| m.fil_id == ancien),
        "le fil du foyer est réutilisé"
    );
    assert_eq!(nb_mots().await, 3);

    // Gelé : 409 pour la famille et pour le personnel ; rien n'est écrit, pas même à l'autre foyer.
    etat(ancien, "UPDATE ent_msg_fil SET etat = 'gele' WHERE id = $1").await;
    let e = ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "retard", "Encore")
        .await
        .expect_err("gelé");
    assert!(matches!(e, EntDbError::ConflitDossier(_)), "{e:?}");
    let e = ent
        .ecrire_mot_for_actor(role(Role::Cpe), mot(etab, harry, cpe, false))
        .await
        .expect_err("gelé");
    assert!(matches!(e, EntDbError::ConflitDossier(_)), "{e:?}");
    assert_eq!(nb_mots().await, 3);

    // Clos : nouveau fil, réutilisé ensuite ; l'ancien ne bouge plus.
    etat(ancien, "UPDATE ent_msg_fil SET etat = 'clos', clos_le = now() - interval '11 months' WHERE id = $1").await;
    let neuf = ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "retard", "Rentrée")
        .await
        .expect("clos")
        .fil_id;
    assert_ne!(neuf, ancien);
    let suivant = ent
        .ecrire_mot_famille_for_actor(etab, lily, p, harry, "retard", "Suite")
        .await
        .unwrap()
        .fil_id;
    assert_eq!(suivant, neuf);
    let (toujours_clos, mots): (bool, i64) = sqlx::query_as(
        "SELECT f.etat = 'clos' AND f.clos_le < now() - interval '10 months',
                (SELECT count(*) FROM ent_msg_mot mo WHERE mo.fil_id = f.id) FROM ent_msg_fil f WHERE f.id = $1",
    )
    .bind(ancien)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!((toujours_clos, mots), (true, 2));
}

/// Un parent dont la messagerie est fermée ne lit plus le carnet : il n'est plus attendu pour « les deux signatures » et
/// n'écrit plus de mot. Rouverte, tout revient.
#[tokio::test]
async fn m7_messagerie_fermee_ni_attendue_ni_ecrite() {
    use ent_types::dossier_droits_parents::{ReglageRubrique, ReglerRubriquesBody};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let p = role(Role::Parent);
    // Second titulaire dans le même foyer : un seul fil, deux signatures attendues.
    let foyer: Option<Uuid> = sqlx::query_scalar(
        "SELECT foyer_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(harry)
    .bind(lily)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert!(foyer.is_some(), "Lily a un foyer");
    let james = super::tests_messagerie_m1::nouvel_utilisateur(&ent, etab, "parent", "James").await;
    let lien = super::tests_messagerie_m1::lier(&ent, etab, harry, james, foyer).await;
    let regler = |ouverte: bool| {
        let ent = &ent;
        let direction = cast.direction.user_id;
        async move {
            let b = ReglerRubriquesBody {
                rubriques: vec![ReglageRubrique {
                    code: "messagerie".into(),
                    ouverte,
                }],
                motif: "Essai".into(),
            };
            ent.regler_rubriques_lien_for_actor(etab, direction, "direction", lien, &b)
                .await
                .expect("réglage");
        }
    };
    let ecrits = ent
        .ecrire_mot_for_actor(
            role(Role::Cpe),
            EcrireMot {
                signature_des_deux: true,
                ..mot(etab, harry, cpe, true)
            },
        )
        .await
        .expect("mot");
    assert_eq!(ecrits.len(), 1, "un seul foyer");
    let id = ecrits[0].message_id;
    let complete = || {
        let ent = &ent;
        async move {
            ent.carnet_de_l_eleve_for_actor(etab, cpe, role(Role::Cpe), harry)
                .await
                .expect("carnet")
                .iter()
                .find(|v| v.message_id == id)
                .expect("mot lu")
                .signature_complete
        }
    };

    // Témoins : James écrit, et la signature de Lily seule ne suffit pas.
    ent.ecrire_mot_famille_for_actor(etab, james, p, harry, "retard", "Retard")
        .await
        .expect("témoin");
    let s = ent
        .signer_mot_for_actor(etab, lily, p, id)
        .await
        .expect("signature");
    assert!(!s.signature_complete, "James est encore attendu");
    assert!(!complete().await);

    regler(false).await;
    assert!(complete().await, "James ne lit plus le mot : plus attendu");
    assert!(ent.signer_mot_for_actor(etab, james, p, id).await.is_err());
    let e = ent
        .ecrire_mot_famille_for_actor(etab, james, p, harry, "retard", "Retard")
        .await
        .expect_err("messagerie fermée");
    assert!(matches!(e, EntDbError::Forbidden), "{e:?}");

    regler(true).await;
    assert!(!complete().await, "rouverte : de nouveau attendu");
    let s = ent
        .signer_mot_for_actor(etab, james, p, id)
        .await
        .expect("signature de James");
    assert!(s.signature_complete);
}
