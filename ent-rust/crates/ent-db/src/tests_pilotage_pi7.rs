//! Socle 47, ports de la suite (PI4 et PI7) : chaque requête s'exécute sur le schéma réel, et le lecteur a les droits du domaine.

use super::*;
use crate::pilotage_pi7::INDICATEURS_PI7;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn chaque_port_s_execute_et_se_lit_avec_les_droits_du_domaine() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    donner(
        &ent,
        etab,
        dir,
        &[
            "pilotage.lire",
            "pilotage.parametrer",
            "facturation.pilotage",
            "discipline.pilotage.lire",
            "notes.lire",
        ],
    )
    .await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (debut, fin): (chrono::NaiveDate, chrono::NaiveDate) =
        sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let periode = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "annee", debut, fin)
        .await
        .unwrap();
    let catalogue = ent
        .pilotage_catalogue(etab, dir, "direction")
        .await
        .unwrap();
    for code in INDICATEURS_PI7 {
        assert!(
            catalogue.iter().any(|i| i.code == *code),
            "{code} absent du catalogue de la direction"
        );
        match ent
            .pilotage_recalculer(etab, dir, "direction", code, periode)
            .await
        {
            // Rien à compter dans la base d'essai : le refus est métier, pas une panne.
            Ok(_) | Err(EntDbError::Refus(..)) => {}
            Err(e) => panic!("{code} : {e:?}"),
        }
        ent.pilotage_valeur(etab, dir, "direction", code, periode)
            .await
            .unwrap_or_else(|e| panic!("{code} : {e:?}"));
    }
    assert!(matches!(
        ent.pilotage_valeur(etab, prof, "prof", "finances.facture", periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.pilotage_valeur(etab, prof, "prof", "discipline.sanctions", periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

async fn un_eleve(ent: &PgEnt, etab: Uuid, i: u32, jour: chrono::NaiveDate) {
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Publi{}", char::from(b'a' + i as u8)),
        prenom: "Noa".into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: chrono::NaiveDate::from_ymd_opt(2012, 1, 1),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: jour.pred_opt(),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn mon_activite_est_personnelle_et_la_publication_est_reservee_et_figee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, parent) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    donner(
        &ent,
        etab,
        dir,
        &["pilotage.lire", "pilotage.parametrer", "pilotage.publier"],
    )
    .await;
    donner(&ent, etab, prof, &["pilotage.mon_activite"]).await;
    let jour = domain_eleve::horloge::jour_paris();

    let avant = ent
        .pilotage_mon_activite(etab, prof, "prof", jour)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_appel (id, etablissement_id, classe, jour, auteur_user_id) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4()).bind(etab).bind(format!("X{}", &Uuid::new_v4().simple().to_string()[..5])).bind(jour).bind(prof)
        .execute(ent.pool_verif()).await.unwrap();
    let apres = ent
        .pilotage_mon_activite(etab, prof, "prof", jour)
        .await
        .unwrap();
    assert_eq!(
        (apres.appels_annee, apres.appels_mois),
        (avant.appels_annee + 1, avant.appels_mois + 1)
    );
    assert!(matches!(
        ent.pilotage_mon_activite(etab, parent, "parent", jour)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Douze élèves de plus : l'effectif dépasse le plancher de publication.
    for i in 0..12 {
        un_eleve(&ent, etab, i, jour).await;
    }
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let periode = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour)
        .await
        .unwrap();
    ent.pilotage_recalculer(etab, dir, "direction", "effectifs.au_jour", periode)
        .await
        .unwrap();
    let publiables = ent
        .pilotage_publiables(etab, dir, "direction", periode)
        .await
        .unwrap();
    assert!(
        publiables
            .iter()
            .any(|c| c.indicateur_code == "effectifs.au_jour"),
        "{publiables:?}"
    );
    assert!(
        publiables
            .iter()
            .all(|c| !c.indicateur_code.starts_with("finances.")),
        "sans droit finances, rien de financier"
    );

    let codes = vec!["effectifs.au_jour".to_string()];
    assert!(matches!(
        ent.pilotage_publiables(etab, prof, "prof", periode).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.pilotage_publier(
            etab,
            dir,
            "direction",
            periode,
            "Notre rentrée",
            "",
            &codes,
            false
        )
        .await
        .is_err(),
        "sans confirmation"
    );
    let sensible = vec!["effectifs.age_retard".to_string()];
    assert!(
        ent.pilotage_publier(
            etab,
            dir,
            "direction",
            periode,
            "Notre rentrée",
            "",
            &sensible,
            true
        )
        .await
        .is_err(),
        "indicateur sensible"
    );
    let id = ent
        .pilotage_publier(
            etab,
            dir,
            "direction",
            periode,
            "Notre rentrée",
            "Bienvenue.",
            &codes,
            true,
        )
        .await
        .unwrap();
    let lues = ent.pilotage_publications(etab).await.unwrap();
    assert!(lues
        .iter()
        .any(|p| p.id == id && p.chiffres.len() == 1 && !p.chiffres[0].valeur.is_empty()));
    ent.pilotage_retirer_publication(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(ent
        .pilotage_publications(etab)
        .await
        .unwrap()
        .iter()
        .all(|p| p.id != id));
}
