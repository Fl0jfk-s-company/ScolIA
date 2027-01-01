//! Socle 47, lot PI9 : indicateurs collectifs d'activité des personnels. Base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn activation_apres_information_et_valeurs_collectives() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, prof, parent) = (cast.etablissement_id, cast.direction.user_id, cast.prof.user_id, cast.parent_lea.user_id);
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer", "pilotage.mon_activite"]).await;
    donner(&ent, etab, prof, &["pilotage.mon_activite"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    sqlx::query("SELECT ent_assurer_annee($1, $2)").bind(etab).bind(jour).execute(ent.pool_verif()).await.unwrap();

    // Désactivés par défaut, visibles de tous les personnels, pas des familles.
    let liste = ent.pilotage_activite_liste(etab, prof, "prof").await.unwrap();
    assert_eq!(liste.len(), 3);
    assert!(liste.iter().all(|i| !i.actif && i.manque == vec!["information".to_string()]));
    assert!(matches!(ent.pilotage_activite_liste(etab, parent, "parent").await, Err(EntDbError::Forbidden)));
    assert!(ent.pilotage_activite_activer(etab, dir, "direction", "cahier_tenue", true).await.is_err(), "sans information");
    assert!(ent.pilotage_activite_valeurs(etab, dir, "direction", "cahier_tenue").await.is_err(), "non activé");
    assert!(matches!(
        ent.pilotage_activite_attester(etab, prof, "prof", "cahier_tenue", "information", jour, None).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent.pilotage_activite_attester(etab, dir, "direction", "autre", "information", jour, None).await.is_err());
    assert!(ent.pilotage_activite_attester(etab, dir, "direction", "cahier_tenue", "consultation_cse", jour, None).await.is_err(), "instance");
    let demain = jour.succ_opt().unwrap();
    assert!(ent.pilotage_activite_attester(etab, dir, "direction", "cahier_tenue", "information", demain, None).await.is_err());

    let attestation = ent.pilotage_activite_attester(etab, dir, "direction", "cahier_tenue", "information", jour, None).await.unwrap();
    ent.pilotage_activite_activer(etab, dir, "direction", "cahier_tenue", true).await.unwrap();
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'pilotage.activite_activee'",
    )
    .bind(etab)
    .bind(prof)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1, "chaque personnel est informé");
    assert!(ent.pilotage_activite_retirer_attestation(etab, dir, "direction", attestation).await.is_err(), "indicateur activé");

    for l in ent.pilotage_activite_valeurs(etab, dir, "direction", "cahier_tenue").await.unwrap() {
        assert!(!l.masque || (l.valeur.is_none() && l.detail.is_none()));
    }
    for code in ["appels_realises", "delai_reponse"] {
        ent.pilotage_activite_attester(etab, dir, "direction", code, "information", jour, None).await.unwrap();
        ent.pilotage_activite_activer(etab, dir, "direction", code, true).await.unwrap();
        ent.pilotage_activite_valeurs(etab, dir, "direction", code).await.unwrap();
    }
    assert!(matches!(ent.pilotage_activite_valeurs(etab, prof, "prof", "cahier_tenue").await, Err(EntDbError::Forbidden)));

    ent.pilotage_activite_activer(etab, dir, "direction", "cahier_tenue", false).await.unwrap();
    ent.pilotage_activite_retirer_attestation(etab, dir, "direction", attestation).await.unwrap();
}
