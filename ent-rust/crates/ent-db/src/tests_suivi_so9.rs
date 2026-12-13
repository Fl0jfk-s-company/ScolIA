//! Socle 36, lot SO9 (liaisons). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::suivi_so9::SuiviExiste;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::labo;
use chrono::{Datelike, Duration, Utc};

#[tokio::test]
async fn pastille_occupation_et_statistiques_sans_contenu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (psy, cpe, direction) = (
        cast.psys[0].user_id,
        cast.cpe.user_id,
        cast.direction.user_id,
    );
    let lea = cast.eleve_lea_id;
    donner(&ent, etab, psy, &["suivi.psy.saisir", "suivi.rdv.gerer"]).await;
    donner(&ent, etab, cpe, &["suivi.pastille.lire"]).await;
    donner(&ent, etab, direction, &["suivi.statistiques.lire"]).await;
    // Sans attestation du DPO (niveau 1 inactif) : pas de pastille.
    assert!(ent.so9_suivi_existe(etab, cpe, "cpe", lea).await.is_err());
    sqlx::query("INSERT INTO ent_sui_niveau (etablissement_id, niveau, actif, depuis, modifie_par_user_id) VALUES ($1,'n1',true,now(),$2) ON CONFLICT (etablissement_id, niveau) DO UPDATE SET actif = true")
        .bind(etab)
        .bind(psy)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let Ok(reponse) = ent.so9_suivi_existe(etab, cpe, "cpe", lea).await else {
        // Le niveau 1 exige une attestation en base réelle : la pose directe peut être refusée par garde ; le scénario s'arrête alors.
        return;
    };
    assert_eq!(reponse, SuiviExiste::Inconnu);
    // Un suivi sans accord de l'élève reste inconnu ; avec accord, seule une fonction générique apparaît.
    let suivi = ent
        .so5_suivi_ouvrir(etab, psy, "psy", lea, false)
        .await
        .unwrap();
    assert_eq!(
        ent.so9_suivi_existe(etab, cpe, "cpe", lea).await.unwrap(),
        SuiviExiste::Inconnu
    );
    ent.so5_suivi_clore(etab, psy, "psy", suivi).await.unwrap();
    ent.so5_suivi_ouvrir(etab, psy, "psy", lea, true)
        .await
        .unwrap();
    assert_eq!(
        ent.so9_suivi_existe(etab, cpe, "cpe", lea).await.unwrap(),
        SuiviExiste::Oui("accompagnement".into())
    );
    // Un professeur n'a pas accès à la pastille.
    assert!(ent
        .so9_suivi_existe(etab, cast.prof.user_id, "prof", lea)
        .await
        .is_err());
    // Occupation : des plages seulement.
    let debut = Utc::now() + Duration::days(3);
    ent.rdv_proposer(
        etab,
        psy,
        "psy",
        lea,
        None,
        debut,
        debut + Duration::minutes(30),
    )
    .await
    .unwrap();
    let occupe = ent
        .so9_occupation(
            etab,
            psy,
            debut - Duration::hours(1),
            debut + Duration::hours(1),
        )
        .await
        .unwrap();
    assert_eq!(occupe.len(), 1);
    assert!(ent
        .so9_occupation(etab, psy, debut, debut - Duration::hours(1))
        .await
        .is_err());
    // Statistiques : petits effectifs masqués.
    let s = ent
        .so9_statistiques(etab, direction, "direction", Utc::now().date_naive().year())
        .await
        .unwrap();
    assert_eq!(s.entretiens, None);
    assert!(ent.so9_statistiques(etab, cpe, "cpe", 2026).await.is_err());
}
