//! Socle 47, lot PI1 : catalogue, paramètres et périodes de pilotage. Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn catalogue_parametres_periodes_et_controle_de_demande() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    donner(&ent, etab, cast.cpe.user_id, &["pilotage.lire"]).await;

    // Droits : un parent ne lit pas ; un lecteur ne paramètre pas.
    assert!(matches!(
        ent.pilotage_catalogue(etab, cast.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.pilotage_parametrer(
            etab,
            cast.cpe.user_id,
            "cpe",
            "effectifs.au_jour",
            true,
            None
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // Catalogue amorcé : 44 indicateurs, aucun S2, seuils 5 (S0) ou 10 (S1), axes déclarés.
    let cat = ent
        .pilotage_catalogue(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(cat.len(), 44);
    assert!(cat.iter().all(|i| i.sensibilite != "S2"));
    let eff = cat.iter().find(|i| i.code == "effectifs.au_jour").unwrap();
    assert_eq!(
        (eff.k, eff.periode_min.as_str(), eff.axes.len()),
        (5, "jour", 5)
    );
    let age = cat
        .iter()
        .find(|i| i.code == "effectifs.age_retard")
        .unwrap();
    assert_eq!((age.sensibilite.as_str(), age.k), ("S1", 10));

    // Relever k : permis ; le baisser ou descendre sous 5 : refusé ; code inconnu : introuvable.
    ent.pilotage_parametrer(etab, dir, "direction", "effectifs.au_jour", false, Some(8))
        .await
        .unwrap();
    assert!(
        ent.pilotage_parametrer(
            etab,
            dir,
            "direction",
            "effectifs.age_retard",
            false,
            Some(5)
        )
        .await
        .is_err(),
        "baisse sous S1"
    );
    assert!(ent
        .pilotage_parametrer(etab, dir, "direction", "effectifs.au_jour", false, Some(3))
        .await
        .is_err());
    // 65541 tiendrait dans la colonne une fois tronqué (5) : refusé, comme tout seuil au-delà de 1000.
    assert!(ent
        .pilotage_parametrer(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            false,
            Some(65_541)
        )
        .await
        .is_err());
    assert!(ent
        .pilotage_parametrer(etab, dir, "direction", "inconnu.x", false, None)
        .await
        .is_err());
    let cat = ent
        .pilotage_catalogue(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        cat.iter()
            .find(|i| i.code == "effectifs.au_jour")
            .unwrap()
            .k,
        8
    );
    // Trace en ajout seul de chaque changement : posé (k 8), puis les refus ne laissent rien.
    let trace: Vec<(Option<i16>, Option<i16>, Option<Uuid>)> = sqlx::query_as(
        "SELECT k_avant, k_apres, acteur_user_id FROM pil_parametre_journal WHERE etablissement_id = $1 AND indicateur_code = 'effectifs.au_jour' ORDER BY le",
    ).bind(etab).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(trace, vec![(None, Some(8), Some(dir))]);
    ent.pilotage_parametrer(etab, dir, "direction", "effectifs.au_jour", false, Some(9))
        .await
        .unwrap();
    let (n, avant): (i64, Option<i16>) = sqlx::query_as(
        "SELECT count(*), max(k_avant) FROM pil_parametre_journal WHERE etablissement_id = $1 AND indicateur_code = 'effectifs.au_jour'",
    ).bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!((n, avant), (2, Some(8)));
    assert!(sqlx::query(
        "UPDATE pil_parametre_journal SET k_apres = 1 WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM pil_parametre_journal WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Masquer : l'indicateur disparaît du catalogue et de toute demande.
    ent.pilotage_parametrer(etab, dir, "direction", "effectifs.moyen", true, None)
        .await
        .unwrap();
    assert!(ent
        .pilotage_catalogue(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .all(|i| i.code != "effectifs.moyen"));
    // Les réglages, eux, le montrent encore (pour le rétablir), avec les seuils de départ et appliqué ; ils sont réservés à qui paramètre.
    let reglages = ent
        .pilotage_parametrage(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        reglages
            .iter()
            .find(|i| i.code == "effectifs.moyen")
            .unwrap()
            .masque
    );
    let jour = reglages
        .iter()
        .find(|i| i.code == "effectifs.au_jour")
        .unwrap();
    assert_eq!((jour.k_defaut, jour.k, jour.masque), (5, 9, false));
    assert!(matches!(
        ent.pilotage_parametrage(etab, cast.cpe.user_id, "cpe")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.moyen",
            &["niv"],
            "mois",
            true
        )
        .await
        .is_err());

    // Demandes : axe non déclaré, trop d'axes, période trop fine, jour réservé à l'établissement entier.
    assert!(ent
        .pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            &["niv", "div"],
            "semaine",
            true
        )
        .await
        .is_ok());
    assert!(ent
        .pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            &["niv", "div", "sx"],
            "semaine",
            true
        )
        .await
        .is_err());
    assert!(
        ent.pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            &["cr"],
            "semaine",
            true
        )
        .await
        .is_err(),
        "axe non déclaré"
    );
    assert!(ent
        .pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            &["niv"],
            "jour",
            false
        )
        .await
        .is_err());
    assert!(ent
        .pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            &["niv"],
            "jour",
            true
        )
        .await
        .is_ok());
    assert!(
        ent.pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.entrees",
            &["niv"],
            "semaine",
            true
        )
        .await
        .is_err(),
        "mois minimum"
    );
    assert!(ent
        .pilotage_demande_controler(
            etab,
            dir,
            "direction",
            "effectifs.au_jour",
            &["niv"],
            "quinzaine",
            true
        )
        .await
        .is_err());

    // Périodes : choisies dans le calendrier, idempotentes, dans l'année.
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (debut_annee, fin_annee): (NaiveDate, NaiveDate) =
        sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut lundi = debut_annee + Duration::days(10);
    while lundi.format("%u").to_string() != "1" {
        lundi += Duration::days(1);
    }
    let p1 = ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi,
            lundi + Duration::days(6),
        )
        .await
        .unwrap();
    assert_eq!(
        p1,
        ent.pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi,
            lundi + Duration::days(6)
        )
        .await
        .unwrap()
    );
    assert!(
        ent.pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi + Duration::days(1),
            lundi + Duration::days(7)
        )
        .await
        .is_err(),
        "pas un lundi"
    );
    assert!(
        ent.pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "mois",
            lundi,
            lundi + Duration::days(20)
        )
        .await
        .is_err(),
        "intervalle libre"
    );
    assert!(ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "jour",
            lundi,
            lundi + Duration::days(1)
        )
        .await
        .is_err());
    assert!(
        ent.pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "annee",
            debut_annee,
            fin_annee + Duration::days(40)
        )
        .await
        .is_err(),
        "hors de l'année"
    );
    ent.pilotage_periode_assurer(
        etab,
        dir,
        "direction",
        annee,
        "annee",
        debut_annee,
        fin_annee,
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.pilotage_periode_assurer(
            etab,
            cast.cpe.user_id,
            "cpe",
            annee,
            "annee",
            debut_annee,
            fin_annee
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}
