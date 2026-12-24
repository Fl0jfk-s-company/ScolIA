//! Messagerie, lot M8a (`docs/socles/16_MESSAGERIE.md` §10, MSG-126, R-M12) : gestes de l'élève, fils encadrés,
//! rédaction à la majorité. Un **témoin** précède chaque attaque.

use super::tests_messagerie_m1::{compte_eleve, labo, ouvrir_un, role};
use super::*;
use ent_auth::Role;
use uuid::Uuid;

fn est_introuvable(e: &EntDbError) -> bool {
    matches!(
        e,
        EntDbError::Domain(
            domain_eleve::DomainError::MsgFilIntrouvable | domain_eleve::DomainError::NotFound
        )
    )
}

#[test]
fn m8_detection_deterministe() {
    assert_eq!(
        crate::detecter_donnees_eleve("Il a eu 4 absences et une moyenne faible"),
        vec!["assiduite", "notes"]
    );
    assert_eq!(
        crate::detecter_donnees_eleve("Rendez-vous à l'infirmerie"),
        vec!["sante"]
    );
    assert!(crate::detecter_donnees_eleve("Bonjour, merci de votre message.").is_empty());
}

#[tokio::test]
async fn m8_muet_ne_coupe_que_les_avis_du_participant() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let o = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Rendez-vous").await;
    let fil = o.fil.id;
    async fn avis(ent: &PgEnt, etab: Uuid, fil: Uuid) -> Vec<Uuid> {
        ent.messages
            .destinataires_famille_fil(etab, fil)
            .await
            .unwrap()
            .unwrap()
    }
    assert!(
        avis(&ent, etab, fil).await.contains(&lily),
        "témoin : Lily reçoit les avis"
    );
    // Un tiers ne peut pas rendre le fil muet pour Lily.
    let e = ent
        .rendre_fil_muet_for_actor(etab, cast.parent_tom.user_id, role(Role::Parent), fil, true)
        .await
        .expect_err("tiers");
    assert!(est_introuvable(&e), "{e:?}");
    assert!(avis(&ent, etab, fil).await.contains(&lily));
    ent.rendre_fil_muet_for_actor(etab, lily, role(Role::Parent), fil, true)
        .await
        .expect("muet");
    assert!(
        !avis(&ent, etab, fil).await.contains(&lily),
        "plus d'avis pour Lily"
    );
    // Le fil reste lisible.
    assert!(ent
        .list_messages_for_actor(etab, lily, role(Role::Parent), fil)
        .await
        .is_ok());
    ent.rendre_fil_muet_for_actor(etab, lily, role(Role::Parent), fil, false)
        .await
        .unwrap();
    assert!(avis(&ent, etab, fil).await.contains(&lily));
}

#[tokio::test]
async fn m8_sortie_de_fil_seulement_d_equipe_classe_delegues() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, harry) = (cast.direction.user_id, cast.eleve_lea_id);
    let compte = compte_eleve(&ent, etab, harry).await;
    // Fil adressé à l'élève (nature `eleve`) : on n'en sort pas par ce geste.
    let o = ouvrir_un(&ent, etab, Role::Direction, dir, harry, "Convocation").await;
    let e = ent
        .sortir_du_fil_for_actor(etab, compte, role(Role::Eleve), o.fil.id)
        .await;
    assert!(e.is_err(), "pas de sortie d'un fil de famille ou d'élève");
    // Fil de classe (posé directement : l'ouverture animée vient avec M8b) : l'élève y est participant.
    sqlx::query("UPDATE ent_msg_fil SET nature = 'classe', audience = 'eleve' WHERE id = $1")
        .bind(o.fil.id)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'eleve')")
        .bind(o.fil.id)
        .bind(compte)
        .execute(ent.pool())
        .await
        .unwrap();
    // Un parent ne sort pas l'élève.
    assert!(ent
        .sortir_du_fil_for_actor(etab, cast.parent_lea.user_id, role(Role::Parent), o.fil.id)
        .await
        .is_err());
    ent.sortir_du_fil_for_actor(etab, compte, role(Role::Eleve), o.fil.id)
        .await
        .expect("sortie du fil de classe");
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_msg_participant WHERE fil_id = $1 AND eleve_id = $2 AND au IS NOT NULL AND motif_sortie = 'sortie_volontaire'",
    )
    .bind(o.fil.id)
    .bind(harry)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(n, 1);
    // Une fois sorti, il ne lit plus et ne sort plus.
    assert!(ent
        .sortir_du_fil_for_actor(etab, compte, role(Role::Eleve), o.fil.id)
        .await
        .is_err());
    // Un fil de vie scolaire (carnet) : jamais.
    let m = ent
        .ecrire_mot_for_actor(
            role(Role::Cpe),
            crate::msg_m7::EcrireMot {
                etablissement_id: etab,
                eleve_id: harry,
                actor_user_id: cast.cpe.user_id,
                type_mot: "information".into(),
                categorie: None,
                corps: "Information".into(),
                signature_requise: false,
                signature_des_deux: false,
                responsables_seulement: false,
            },
        )
        .await
        .unwrap()
        .remove(0);
    assert!(ent
        .sortir_du_fil_for_actor(etab, compte, role(Role::Eleve), m.fil_id)
        .await
        .is_err());
}

#[tokio::test]
async fn m8_fil_encadre_et_mention() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, harry, lily) = (cast.cpe.user_id, cast.eleve_lea_id, cast.parent_lea.user_id);
    let compte = compte_eleve(&ent, etab, harry).await;
    // Fil famille : pas d'élève participant, pas encadré.
    let f = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Famille").await;
    let e = ent
        .encadrement_du_fil_for_actor(etab, lily, role(Role::Parent), f.fil.id)
        .await
        .unwrap();
    assert!(!e.encadre && e.mention.is_none());
    // Fil adulte–élève mineur : encadré.
    sqlx::query("SELECT ent_msg_ajouter_participant($1, $2, 'ajoute', 'eleve')")
        .bind(f.fil.id)
        .bind(compte)
        .execute(ent.pool())
        .await
        .unwrap();
    let e = ent
        .encadrement_du_fil_for_actor(etab, cpe, role(Role::Cpe), f.fil.id)
        .await
        .unwrap();
    assert!(e.encadre);
    assert_eq!(e.mention, Some(crate::MENTION_FIL_ENCADRE));
    // Un tiers ne sait même pas que le fil existe.
    let e = ent
        .encadrement_du_fil_for_actor(etab, cast.parent_tom.user_id, role(Role::Parent), f.fil.id)
        .await
        .expect_err("tiers");
    assert!(est_introuvable(&e));
}

#[tokio::test]
async fn m8_alerte_de_redaction_a_la_majorite() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (cpe, lily, harry) = (cast.cpe.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    let f = ouvrir_un(&ent, etab, Role::Cpe, cpe, harry, "Suivi").await;
    let texte = "Harry a eu trois absences et une moyenne en baisse.";
    // Témoin : mineur, aucune alerte.
    assert!(ent
        .alerte_redaction_majeur_for_actor(etab, cpe, role(Role::Cpe), f.fil.id, texte)
        .await
        .unwrap()
        .is_none());
    // Un parent n'a pas cet outil.
    assert!(ent
        .alerte_redaction_majeur_for_actor(etab, lily, role(Role::Parent), f.fil.id, texte)
        .await
        .is_err());
    // L'élève devient majeur (projection d'identité, comme les tests M2).
    let mut tx = ent.pool().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = $2 WHERE id = $1")
        .bind(harry)
        .bind(domain_eleve::horloge::jour_paris() - chrono::Duration::days(365 * 19))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let a = ent
        .alerte_redaction_majeur_for_actor(etab, cpe, role(Role::Cpe), f.fil.id, texte)
        .await
        .unwrap();
    // Le fil garde Lily comme participante tant que la majorité n'a pas été appliquée.
    let a = a.expect("alerte");
    assert_eq!(a.familles, vec!["assiduite", "notes"]);
    assert!(ent
        .alerte_redaction_majeur_for_actor(
            etab,
            cpe,
            role(Role::Cpe),
            f.fil.id,
            "Merci, à bientôt."
        )
        .await
        .unwrap()
        .is_none());
    let _ = Uuid::nil();
}
