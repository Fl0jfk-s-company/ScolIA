//! Socle 18, lot FO8 — renouvellement de rentrée : reprise explicite des choix de l'an dernier, campagne, suivi et revue du
//! catalogue, contre la base locale de test (`docs/socles/18_FORMULAIRES.md` §10, CK-36, CK-40, S18-10). Sans
//! `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::accords::*;
use crate::accords_fo8::{ReprendreSaisie, STATUT_A_REPRENDRE, STATUT_NOUVEAU, STATUT_REFUSE};
use crate::tests_accords_fo1::{objet_propre, objet_publie, saisie, verdict, vider_accords};
use crate::tests_formulaires_fo0::{labo, objet_aleatoire, parent_en_plus, retirer_parent};
use uuid::Uuid;

const DIR: &str = "direction";

/// Fait « vieillir » les décisions d'un objet de 14 mois (la validité d'année scolaire les a fait tomber). Les décisions
/// sont en ajout seul : seule la purge volontaire les modifie, comme dans les autres tests.
async fn vieillir(ent: &PgEnt, etab: Uuid, code: &str) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.purge_etablissement', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_acc_decision SET decide_le = decide_le - interval '14 months'
          WHERE etablissement_id = $1 AND objet_id = (SELECT id FROM ent_acc_objet WHERE etablissement_id = $1 AND code = $2)",
    )
    .bind(etab)
    .bind(code)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
}

fn reprise(code: &str, eleve: Uuid, version: i32, usages: &[&str]) -> ReprendreSaisie {
    ReprendreSaisie {
        objet_code: code.into(),
        eleve_id: Some(eleve),
        version_vue: version,
        usages: usages.iter().map(|u| (*u).into()).collect(),
    }
}

#[tokio::test]
async fn fo8_reprise_explicite_campagne_suivi_et_revue() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let (lea, harry) = (cast.parent_lea.user_id, cast.eleve_lea_id);
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(
            &code,
            "consentement",
            "un",
            Some("signer_documents"),
            &["fil_classe", "interne_personnels_x"],
        ),
    )
    .await;

    // Léa accorde l'un, refuse l'autre. Rien n'est expiré : rien à reprendre.
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true))
        .await
        .unwrap();
    ent.accords_decider(
        etab,
        lea,
        saisie(&code, harry, &["interne_personnels_x"], false),
    )
    .await
    .unwrap();
    assert!(ent
        .accords_renouvellement_plan(etab, lea)
        .await
        .unwrap()
        .sujets
        .is_empty());
    assert_eq!(
        verdict(&ent, etab, &code, "fil_classe", harry).await,
        Verdict::Autorise
    );

    // Un an plus tard : l'accord est expiré, le refus protège toujours.
    vieillir(&ent, etab, &code).await;
    assert_eq!(
        verdict(&ent, etab, &code, "fil_classe", harry).await,
        Verdict::Expire
    );
    let plan = ent.accords_renouvellement_plan(etab, lea).await.unwrap();
    let sujet = plan
        .sujets
        .iter()
        .find(|s| s.eleve_id == Some(harry))
        .expect("Harry à renouveler");
    let a = sujet.accords.iter().find(|a| a.objet_code == code).unwrap();
    let statut = |c: &str| {
        a.usages
            .iter()
            .find(|u| u.code == c)
            .unwrap()
            .statut
            .clone()
    };
    assert_eq!(statut("fil_classe"), STATUT_A_REPRENDRE);
    assert_eq!(statut("interne_personnels_x"), STATUT_REFUSE);
    assert_eq!((a.version_courante, a.version_precedente), (1, Some(1)));
    assert!(a.texte_precedent.is_some() && !a.texte.is_empty());

    // Le second titulaire n'a rien décidé l'an dernier : il ne voit rien à reprendre, et ne peut rien reprendre à la place.
    let pere = parent_en_plus(&ent, etab, harry, true, false).await;
    assert!(ent
        .accords_renouvellement_plan(etab, pere)
        .await
        .unwrap()
        .sujets
        .is_empty());
    let r = ent
        .accords_renouveler(etab, pere, reprise(&code, harry, 1, &["fil_classe"]))
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");

    // Garde-fous : texte relu (version vue différente), refus repris à la place, usage inconnu, doublon, liste vide.
    let r = ent
        .accords_renouveler(etab, lea, reprise(&code, harry, 7, &["fil_classe"]))
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    let r = ent
        .accords_renouveler(
            etab,
            lea,
            reprise(&code, harry, 1, &["interne_personnels_x"]),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::ConflitDossier(_))),
        "un refus ne se reprend pas : {r:?}"
    );
    let r = ent
        .accords_renouveler(etab, lea, reprise(&code, harry, 1, &["absent_xyz"]))
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    let r = ent
        .accords_renouveler(
            etab,
            lea,
            reprise(&code, harry, 1, &["fil_classe", "fil_classe"]),
        )
        .await;
    assert!(matches!(r, Err(EntDbError::SaisieInvalide(_))), "{r:?}");
    let r = ent
        .accords_renouveler(etab, lea, reprise(&code, harry, 1, &[]))
        .await;
    assert!(matches!(r, Err(EntDbError::SaisieInvalide(_))), "{r:?}");
    // Un enfant qui n'est pas le sien : introuvable.
    let r = ent
        .accords_renouveler(
            etab,
            lea,
            reprise(&code, Uuid::new_v4(), 1, &["fil_classe"]),
        )
        .await;
    assert!(r.is_err());

    // Campagne : le secrétariat et la direction seulement ; une par année ; message borné.
    for (u, r) in [(lea, "parent"), (cast.prof.user_id, "prof")] {
        assert!(
            matches!(
                ent.accords_campagne_ouvrir(etab, u, r, None).await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.accords_campagne_suivi(etab, u, r).await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.accords_revue_catalogue(etab, u, r).await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
    }
    assert!(matches!(
        ent.accords_campagne_ouvrir(etab, dir, DIR, Some("x".repeat(501)))
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(ent
        .accords_campagne_suivi(etab, dir, DIR)
        .await
        .unwrap()
        .is_none());
    let c = ent
        .accords_campagne_ouvrir(
            etab,
            dir,
            DIR,
            Some("Bonne rentrée : reprenez vos choix.".into()),
        )
        .await
        .unwrap();
    assert!(c.cloturee_le.is_none());
    assert!(matches!(
        ent.accords_campagne_ouvrir(etab, dir, DIR, None).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let plan = ent.accords_renouvellement_plan(etab, lea).await.unwrap();
    assert_eq!(
        plan.campagne.as_ref().and_then(|c| c.message.as_deref()),
        Some("Bonne rentrée : reprenez vos choix.")
    );
    let suivi = ent
        .accords_campagne_suivi(etab, dir, DIR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((suivi.total_a_reprendre, suivi.total_renouveles), (1, 0));

    // Relance (FRM-209) : un seul compte à prévenir, droit exigé, un envoi par jour au plus.
    assert_eq!((suivi.a_relancer, suivi.derniere_relance), (1, None));
    assert!(matches!(
        ent.accords_campagne_relancer(etab, lea, "parent").await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.accords_campagne_relancer(etab, dir, DIR)
            .await
            .unwrap()
            .destinataires,
        1
    );
    let r = ent.accords_campagne_relancer(etab, dir, DIR).await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    let suivi = ent
        .accords_campagne_suivi(etab, dir, DIR)
        .await
        .unwrap()
        .unwrap();
    assert!(suivi.derniere_relance.is_some());

    // Titulaire visé par une interdiction (D-342) : aucune reprise proposée, puisqu'elle serait refusée.
    let personne: Uuid = sqlx::query_scalar("SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(harry)
        .bind(lea)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let interdiction = ent
        .poser_interdiction_for_actor(
            etab,
            dir,
            DIR,
            harry,
            &crate::dossier_personnes::InterdictionSaisie {
                personne_id: Some(personne),
                objet: vec!["contact_eleve".into()],
                fondement: "decision_justice".into(),
                consigne: "Prévenir la direction".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(ent
        .accords_renouvellement_plan(etab, lea)
        .await
        .unwrap()
        .sujets
        .is_empty());
    ent.lever_interdiction_for_actor(etab, dir, DIR, interdiction, "fin du test")
        .await
        .unwrap();

    // La reprise : une décision de la famille, accordée, datée d'aujourd'hui, journalisée « renouvellement ».
    let m = ent
        .accords_renouveler(etab, lea, reprise(&code, harry, 1, &["fil_classe"]))
        .await
        .unwrap();
    assert_eq!(
        (m.decision.as_str(), m.qualite.as_str()),
        ("accorde", "titulaire")
    );
    assert_eq!(
        verdict(&ent, etab, &code, "fil_classe", harry).await,
        Verdict::Autorise
    );
    assert!(ent
        .accords_renouvellement_plan(etab, lea)
        .await
        .unwrap()
        .sujets
        .is_empty());
    // Le refus n'a pas bougé : il n'a pas été repris, ni écrasé.
    let vue = ent.accords_mes_accords(etab, lea).await.unwrap();
    let mon = vue
        .iter()
        .find(|s| s.eleve_id == Some(harry))
        .unwrap()
        .accords
        .iter()
        .find(|a| a.objet_code == code)
        .unwrap();
    assert_eq!(
        mon.usages
            .iter()
            .find(|u| u.code == "interne_personnels_x")
            .unwrap()
            .ma_decision,
        Some(false)
    );
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_acc_journal WHERE etablissement_id = $1 AND acte = 'decision' AND detail = 'renouvellement'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    let suivi = ent
        .accords_campagne_suivi(etab, dir, DIR)
        .await
        .unwrap()
        .unwrap();
    assert_eq!((suivi.total_a_reprendre, suivi.total_renouveles), (0, 1));
    let (lu,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_acc_journal WHERE etablissement_id = $1 AND acte = 'lecture_detaillee' AND detail = 'campagne_suivi'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(lu >= 2, "la lecture du suivi est journalisée");
    // Un usage jamais décidé reste « nouveau » : il ne se reprend pas.
    assert_eq!(STATUT_NOUVEAU, "nouveau");

    // Clôture : une fois ; une campagne ne se modifie pas.
    let c = ent.accords_campagne_cloturer(etab, dir, DIR).await.unwrap();
    assert!(c.cloturee_le.is_some());
    assert!(matches!(
        ent.accords_campagne_cloturer(etab, dir, DIR).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(ent
        .accords_renouvellement_plan(etab, lea)
        .await
        .unwrap()
        .campagne
        .is_none());
    for sql in [
        "UPDATE ent_acc_campagne SET message = 'x'",
        "DELETE FROM ent_acc_campagne",
    ] {
        let r = sqlx::query(sql).execute(ent.pool_verif()).await;
        assert!(
            matches!(&r, Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some("42501")),
            "{sql} : {r:?}"
        );
    }

    // Revue du catalogue : l'objet est à revoir tant que son texte n'est pas relu.
    let revue = ent.accords_revue_catalogue(etab, dir, DIR).await.unwrap();
    let o = revue.iter().find(|o| o.objet_code == code).unwrap();
    assert_eq!((o.version, o.nb_usages), (Some(1), 2));
    assert!(o.raisons.iter().any(|r| r == "texte_provisoire"));

    retirer_parent(&ent, etab, pere).await;
    vider_accords(&ent, etab).await;
}
