//! Socle 40, lot R2 (self), première tranche « badges et appareils » : tests contre la base locale (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use domain_eleve::{normaliser_code_badge, CauseFinBadge};
use ent_auth::Role;
use uuid::Uuid;

#[tokio::test]
async fn emission_remplacement_et_perte_d_un_badge() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_tom_id);
    let (role, user) = (Role::Direction.as_str(), cast.direction.user_id);

    // Une famille n'émet pas de badge.
    assert!(matches!(
        ent.badge_emettre_for_actor(etab, Role::Parent.as_str(), user, eleve)
            .await,
        Err(EntDbError::Forbidden)
    ));

    let b1 = ent
        .badge_emettre_for_actor(etab, role, user, eleve)
        .await
        .unwrap();
    assert_eq!(b1.code.len(), 16);
    assert_eq!(b1.fin_affichee, b1.code[12..]);
    assert_eq!(
        ent.badge_resoudre(etab, &b1.code).await.unwrap(),
        Some(eleve)
    );
    // Lecture tolérante : minuscules, tirets.
    let tolerant = format!("{}-{}", b1.code[..8].to_lowercase(), &b1.code[8..]);
    assert_eq!(
        ent.badge_resoudre(etab, &tolerant).await.unwrap(),
        Some(eleve)
    );
    assert_eq!(
        ent.badge_resoudre(etab, "n'importe quoi").await.unwrap(),
        None
    );

    // Un second badge actif est refusé (un seul par élève).
    assert!(matches!(
        ent.badge_emettre_for_actor(etab, role, user, eleve).await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // Le départ ne se traite pas par un remplacement.
    assert!(matches!(
        ent.badge_remplacer_for_actor(etab, role, user, eleve, CauseFinBadge::Depart)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));

    // Perte : l'ancien est clos, le nouveau actif, jamais deux actifs.
    let b2 = ent
        .badge_remplacer_for_actor(etab, role, user, eleve, CauseFinBadge::Perdu)
        .await
        .unwrap();
    assert_ne!(b1.code, b2.code);
    assert_eq!(
        ent.badge_resoudre(etab, &b1.code).await.unwrap(),
        None,
        "l'ancien badge n'ouvre plus rien"
    );
    assert_eq!(
        ent.badge_resoudre(etab, &b2.code).await.unwrap(),
        Some(eleve)
    );
    let liste = ent
        .badges_eleve_lister_for_actor(etab, role, eleve)
        .await
        .unwrap();
    assert_eq!(liste.iter().filter(|b| b.actif_au.is_none()).count(), 1);
    assert!(liste
        .iter()
        .any(|b| b.cause_fin.as_deref() == Some("perdu") && b.fin_affichee == b1.fin_affichee));

    // Rien en clair en base : ni le code, ni une colonne qui le contienne ; la base refuse suppression et réécriture.
    let en_clair: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_repas_badge WHERE etablissement_id = $1 AND empreinte LIKE '%' || $2 || '%'")
        .bind(etab)
        .bind(b2.code.to_lowercase())
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(en_clair, 0);
    for sql in [
        "DELETE FROM ent_repas_badge WHERE eleve_id = $1",
        "UPDATE ent_repas_badge SET empreinte = 'h1:' || repeat('0', 64) WHERE eleve_id = $1",
        "UPDATE ent_repas_badge SET actif_au = NULL, cause_fin = NULL WHERE eleve_id = $1 AND actif_au IS NOT NULL",
    ] {
        assert!(sqlx::query(sql).bind(eleve).execute(ent.pool_verif()).await.is_err(), "{sql}");
    }

    // Désactivation : idempotente, plus aucun badge actif.
    assert!(ent
        .badge_desactiver_for_actor(etab, role, eleve, CauseFinBadge::Depart)
        .await
        .unwrap());
    assert!(!ent
        .badge_desactiver_for_actor(etab, role, eleve, CauseFinBadge::Depart)
        .await
        .unwrap());
    assert_eq!(ent.badge_resoudre(etab, &b2.code).await.unwrap(), None);
    // Élève inconnu : refus.
    assert!(ent
        .badge_emettre_for_actor(etab, role, user, Uuid::new_v4())
        .await
        .is_err());
    assert!(normaliser_code_badge(&b2.code).is_some());
}

#[tokio::test]
async fn appareils_du_self() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, role, user) = (
        cast.etablissement_id,
        Role::Direction.as_str(),
        cast.direction.user_id,
    );
    let point = ent
        .point_service_poser_for_actor(
            etab,
            role,
            None,
            &format!("Self R2 {}", Uuid::new_v4()),
            true,
        )
        .await
        .unwrap();

    assert!(matches!(
        ent.appareil_enregistrer_for_actor(etab, Role::Parent.as_str(), user, "Tablette", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.appareil_enregistrer_for_actor(etab, role, user, "  ", None)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Point de service inconnu : refus.
    assert!(ent
        .appareil_enregistrer_for_actor(etab, role, user, "Tablette", Some(Uuid::new_v4()))
        .await
        .is_err());

    let a = ent
        .appareil_enregistrer_for_actor(etab, role, user, " Tablette entrée R2 ", Some(point.id))
        .await
        .unwrap();
    assert_eq!(
        (a.libelle.as_str(), a.point_id, a.actif),
        ("Tablette entrée R2", Some(point.id), true)
    );
    ent.appareil_activer_for_actor(etab, role, a.id, false)
        .await
        .unwrap();
    let liste = ent.appareils_lister_for_actor(etab, role).await.unwrap();
    assert!(liste.iter().any(|x| x.id == a.id && !x.actif));
    assert!(ent
        .appareil_activer_for_actor(etab, role, Uuid::new_v4(), true)
        .await
        .is_err());
}
