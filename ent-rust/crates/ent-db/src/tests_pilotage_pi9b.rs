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

#[tokio::test]
async fn delai_de_reponse_ne_compte_que_les_personnels_et_dit_les_demandes_sans_reponse() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, cpe, prof, adm) =
        (cast.etablissement_id, cast.direction.user_id, cast.cpe.user_id, cast.prof.user_id, cast.administratif.user_id);
    let (parent, autre_parent, eleve) = (cast.parent_lea.user_id, cast.parent_tom.user_id, cast.eleve_lea_id);
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    sqlx::query("SELECT ent_assurer_annee($1, $2)").bind(etab).bind(jour).execute(ent.pool_verif()).await.unwrap();
    let boite = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_msg_boite (id, etablissement_id, code, catalogue, libelle) VALUES ($1,$2,'labo_delai',false,'Accueil labo')")
        .bind(boite)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Quatre demandes d'il y a trois jours : le second parent écrit en premier partout, trois personnels répondent ensuite
    // aux trois premières, la quatrième reste sans réponse d'un personnel.
    for repondant in [Some(cpe), Some(prof), Some(adm), None] {
        let fil = uuid::Uuid::new_v4();
        sqlx::query("INSERT INTO ent_msg_fil (id, etablissement_id, eleve_id, sujet, created_by_user_id) VALUES ($1,$2,$3,'Demande',$4)")
            .bind(fil)
            .bind(etab)
            .bind(eleve)
            .bind(parent)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_msg_traitement (etablissement_id, fil_id, boite_id, cree_le) VALUES ($1,$2,$3, now() - interval '3 days')")
            .bind(etab)
            .bind(fil)
            .bind(boite)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        for (auteur, heures) in [(Some(autre_parent), 1), (repondant, 10)] {
            let Some(auteur) = auteur else { continue };
            sqlx::query(
                "INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at) \
                 VALUES (gen_random_uuid(), $1, $2, $3, 'Message', now() - interval '3 days' + make_interval(hours => $4))",
            )
            .bind(etab)
            .bind(fil)
            .bind(auteur)
            .bind(heures)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        }
    }
    ent.pilotage_activite_attester(etab, dir, "direction", "delai_reponse", "information", jour, None).await.unwrap();
    ent.pilotage_activite_activer(etab, dir, "direction", "delai_reponse", true).await.unwrap();
    let lignes = ent.pilotage_activite_valeurs(etab, dir, "direction", "delai_reponse").await.unwrap();
    let l = lignes.iter().find(|l| l.libelle == "Accueil labo").unwrap();
    assert_eq!(l.valeur.as_deref(), Some("10 h"), "le second parent n'est pas une réponse");
    assert_eq!(l.detail.as_deref(), Some("médiane sur 3 demandes répondues, 1 sans réponse"));
}
