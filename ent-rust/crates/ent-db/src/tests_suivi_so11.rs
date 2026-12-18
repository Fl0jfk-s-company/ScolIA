//! Socle 36, lot SO11 (conservation). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::labo;

#[tokio::test]
async fn droit_durees_et_rien_n_est_echu_au_depart() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    // Sans le droit : refusé.
    assert!(matches!(
        ent.conservation_echeances(etab, dir, "direction").await,
        Err(EntDbError::Forbidden)
    ));
    donner(&ent, etab, dir, &["suivi.conservation.gerer"]).await;
    let d = ent
        .conservation_durees_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(d.len(), 4);
    assert!(d.iter().all(|x| x.proposee));
    assert!(ent
        .conservation_duree_ecrire(etab, dir, "direction", "demande", 0)
        .await
        .is_err());
    ent.conservation_duree_ecrire(etab, dir, "direction", "demande", 6)
        .await
        .unwrap();
    let d = ent
        .conservation_durees_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert!(d
        .iter()
        .any(|x| x.categorie == "demande" && x.mois == 6 && !x.proposee));
    // Rien d'échu sur une base neuve ; détruire un objet inconnu est refusé ; journal vide.
    assert!(ent
        .conservation_echeances(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .all(|e| e.categorie == "journal_acces" || e.nombre == 1));
    assert!(ent
        .conservation_detruire(
            etab,
            dir,
            "direction",
            "demande",
            Some(uuid::Uuid::new_v4())
        )
        .await
        .is_err());
    assert!(ent
        .conservation_detruire(etab, dir, "direction", "demande", None)
        .await
        .is_err());
    assert!(ent
        .conservation_journal(etab, dir, "direction")
        .await
        .unwrap()
        .is_empty());
    assert_eq!(ent.conservation_rejouer(etab).await.unwrap(), 0);
}
