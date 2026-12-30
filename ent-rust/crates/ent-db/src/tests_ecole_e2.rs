//! Socle 50, lot E50-2 : cahier journal, contre la base locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

fn e(dj: &str, d: &str, c: &str) -> EntreeCahierSaisie {
    EntreeCahierSaisie {
        demi_journee: dj.into(),
        domaine: d.into(),
        contenu: c.into(),
    }
}

#[tokio::test]
async fn cahier_journal_ecriture_visa_et_gel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    let c = classe(&ent, etab, s).await;
    let user = Uuid::new_v4();
    let hier = domain_eleve::horloge::jour_paris() - Duration::days(1);

    // Droits : une famille n'écrit ni ne lit.
    assert!(matches!(
        ent.ecole_cahier_journal_ecrire_for_actor(
            etab,
            "parent",
            user,
            c,
            hier,
            &[e("matin", "francais", "Dictée")]
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.ecole_cahier_journal_lire(etab, "parent", user, c, hier)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Refus de saisie.
    for mauvaise in [
        e("soir", "francais", "x"),
        e("matin", "maths", "x"),
        e("matin", "francais", "  "),
    ] {
        assert!(ent
            .ecole_cahier_journal_ecrire_for_actor(etab, "direction", user, c, hier, &[mauvaise])
            .await
            .is_err());
    }
    assert!(ent
        .ecole_cahier_journal_ecrire_for_actor(
            etab,
            "direction",
            user,
            c,
            hier + Duration::days(10),
            &[e("matin", "francais", "x")]
        )
        .await
        .is_err());
    assert!(ent
        .ecole_cahier_journal_lire(etab, "direction", user, c, hier)
        .await
        .unwrap()
        .is_none());

    // Écriture, puis remplacement complet (pas de cumul).
    let p = ent
        .ecole_cahier_journal_ecrire_for_actor(
            etab,
            "direction",
            user,
            c,
            hier,
            &[
                e("matin", "francais", "Dictée"),
                e("apres_midi", "arts", "Arts visuels"),
            ],
        )
        .await
        .unwrap();
    assert_eq!(p.entrees.len(), 2);
    let p2 = ent
        .ecole_cahier_journal_ecrire_for_actor(
            etab,
            "direction",
            user,
            c,
            hier,
            &[e("matin", "mathematiques", "Numération")],
        )
        .await
        .unwrap();
    assert_eq!(p2.id, p.id);
    assert_eq!(p2.entrees.len(), 1);
    // Une page vide ne se vise pas.
    let vide = ent
        .ecole_cahier_journal_ecrire_for_actor(
            etab,
            "direction",
            user,
            c,
            hier - Duration::days(1),
            &[],
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.ecole_cahier_journal_viser_for_actor(etab, "direction", user, vide.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));

    // Visa : figée, y compris pour la base ; rouvrir la rend modifiable.
    let v = ent
        .ecole_cahier_journal_viser_for_actor(etab, "direction", user, p.id)
        .await
        .unwrap();
    assert!(v.visee);
    assert!(matches!(
        ent.ecole_cahier_journal_viser_for_actor(etab, "direction", user, p.id)
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.ecole_cahier_journal_ecrire_for_actor(
            etab,
            "direction",
            user,
            c,
            hier,
            &[e("matin", "arts", "x")]
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(
        sqlx::query("UPDATE ent_ecole_cahier_entree SET contenu = 'x' WHERE journal_id = $1")
            .bind(p.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_ecole_cahier_entree WHERE journal_id = $1")
            .bind(p.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_ecole_cahier_journal WHERE id = $1")
            .bind(p.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Seul un détenteur du visa vise ou rouvre.
    assert!(matches!(
        ent.ecole_cahier_journal_rouvrir_for_actor(etab, "parent", user, p.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .ecole_cahier_journal_rouvrir_for_actor(etab, "direction", user, p.id)
        .await
        .unwrap();
    assert!(!r.visee);
    ent.ecole_cahier_journal_ecrire_for_actor(
        etab,
        "direction",
        user,
        c,
        hier,
        &[e("matin", "arts", "Après réouverture")],
    )
    .await
    .unwrap();
}
