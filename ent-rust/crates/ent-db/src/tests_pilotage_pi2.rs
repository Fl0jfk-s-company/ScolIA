//! Socle 47, lot PI2 : tableaux de bord par profil, épingles, journal des consultations (feature `labo`).

use super::*;
use crate::pilotage_pi3::CelluleCalculee;
use crate::tests_paie_rh1::donner;
use chrono::{Datelike, Duration, NaiveDate};
use uuid::Uuid;

#[tokio::test]
async fn tableau_par_profil_epingles_et_journal() {
    let Some(url) = crate::url_guard::url_labo_ou_echec() else {
        return;
    };
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let cpe = cast.cpe.user_id;
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    donner(&ent, etab, cpe, &["pilotage.lire"]).await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (debut,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut lundi = debut + Duration::days(10);
    while lundi.format("%u").to_string() != "1" {
        lundi += Duration::days(1);
    }
    let p = ent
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
    let cel = |base: i64| CelluleCalculee {
        modalite_1: None,
        modalite_2: None,
        numerateur: base as f64,
        denominateur: None,
        effectif_base: base,
        effectif_complement: None,
        incomplet: false,
        fiabilite_pct: Some(100),
    };
    ent.pilotage_ecrire_calcul(etab, "effectifs.au_jour", p, "nuit", &[cel(120)])
        .await
        .unwrap();

    // Modèle par défaut : une tuile calculée (valeur), les autres « indisponibles », jamais un zéro (R-PI26).
    let t = ent
        .pilotage_tableau(etab, dir, "direction", "direction", p)
        .await
        .unwrap();
    assert!(!t.modele_etablissement);
    let au_jour = t
        .tuiles
        .iter()
        .find(|x| x.code == "effectifs.au_jour")
        .unwrap();
    assert_eq!(au_jour.valeurs.as_ref().unwrap()[0].numerateur, Some(120.0));
    assert!(t
        .tuiles
        .iter()
        .filter(|x| x.code != "effectifs.au_jour")
        .all(|x| x.valeurs.is_none()));
    // Profil sans indicateur au catalogue : tableau vide ; profil inconnu et droits.
    assert!(ent
        .pilotage_tableau(etab, dir, "direction", "dpo", p)
        .await
        .unwrap()
        .tuiles
        .is_empty());
    assert!(ent
        .pilotage_tableau(etab, dir, "direction", "famille", p)
        .await
        .is_err());
    assert!(matches!(
        ent.pilotage_tableau(etab, cast.parent_lea.user_id, "parent", "direction", p)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Un tableau n'est pas visible hors du profil : la vie scolaire n'ouvre pas celui de la direction.
    assert_eq!(ent.pilotage_profils(etab, cpe, "cpe").await.unwrap(), vec!["cpe"]);
    assert!(matches!(
        ent.pilotage_tableau(etab, cpe, "cpe", "direction", p).await,
        Err(EntDbError::Forbidden)
    ));
    // La fiche d'un indicateur visible dit ce qu'il mesure ; un code inconnu est introuvable.
    let f = ent.pilotage_fiche(etab, dir, "direction", "effectifs.au_jour").await.unwrap();
    assert!(!f.versions.is_empty() && !f.versions[0].definition.is_empty());
    assert!(ent.pilotage_fiche(etab, dir, "direction", "inconnu.code").await.is_err());

    // Modèle d'établissement : validations, remplacement, droit de paramétrage.
    let m = |c: &str, l: i16| (c.to_string(), l);
    assert!(matches!(
        ent.pilotage_modele_definir(etab, cpe, "cpe", "cpe", &[m("effectifs.au_jour", 4)])
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.pilotage_modele_definir(etab, dir, "direction", "cpe", &[m("effectifs.au_jour", 5)])
            .await
            .is_err(),
        "largeur"
    );
    assert!(
        ent.pilotage_modele_definir(
            etab,
            dir,
            "direction",
            "cpe",
            &[m("effectifs.au_jour", 4), m("effectifs.au_jour", 6)]
        )
        .await
        .is_err(),
        "doublon"
    );
    assert!(
        ent.pilotage_modele_definir(etab, dir, "direction", "cpe", &[m("inconnu.x", 4)])
            .await
            .is_err(),
        "indicateur inconnu"
    );
    assert!(ent
        .pilotage_modele_definir(etab, dir, "direction", "famille", &[])
        .await
        .is_err());
    ent.pilotage_modele_definir(etab, dir, "direction", "cpe", &[m("effectifs.au_jour", 12)])
        .await
        .unwrap();
    ent.pilotage_modele_definir(
        etab,
        dir,
        "direction",
        "cpe",
        &[m("effectifs.au_jour", 8), m("assiduite.retards", 4)],
    )
    .await
    .unwrap();
    let t = ent
        .pilotage_tableau(etab, cpe, "cpe", "cpe", p)
        .await
        .unwrap();
    assert!(t.modele_etablissement);
    assert_eq!(
        t.tuiles
            .iter()
            .map(|x| (x.code.as_str(), x.largeur))
            .collect::<Vec<_>>(),
        vec![("effectifs.au_jour", 8), ("assiduite.retards", 4)]
    );
    // Un indicateur masqué par l'établissement devient indisponible (pas de zéro) et ne peut plus entrer dans un modèle.
    ent.pilotage_parametrer(etab, dir, "direction", "assiduite.retards", true, None)
        .await
        .unwrap();
    assert!(ent
        .pilotage_modele_definir(etab, dir, "direction", "cpe", &[m("assiduite.retards", 4)])
        .await
        .is_err());
    let tableau = ent
        .pilotage_tableau(etab, cpe, "cpe", "cpe", p)
        .await
        .unwrap();
    let masquee = tableau
        .tuiles
        .iter()
        .find(|x| x.code == "assiduite.retards")
        .unwrap();
    assert!(masquee.valeurs.is_none());
    assert_ne!(masquee.libelle, masquee.code, "le nom reste lisible");
    // Composition lue pour la modifier : celle de l'établissement, réservée à qui paramètre.
    let (compo, propre) = ent
        .pilotage_modele_composition(etab, dir, "direction", "cpe")
        .await
        .unwrap();
    assert!(propre && compo.len() == 2);
    assert!(matches!(
        ent.pilotage_modele_composition(etab, cpe, "cpe", "cpe")
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.pilotage_parametrer(etab, dir, "direction", "assiduite.retards", false, None)
        .await
        .unwrap();
    // Réinitialisation : retour au modèle par défaut.
    ent.pilotage_modele_reinitialiser(etab, dir, "direction", "cpe")
        .await
        .unwrap();
    assert!(
        !ent.pilotage_tableau(etab, cpe, "cpe", "cpe", p)
            .await
            .unwrap()
            .modele_etablissement
    );

    // Épingles : personnelles, idempotentes, visibles seulement de leur auteur, indicateur disponible exigé.
    ent.pilotage_epingler(etab, cpe, "cpe", "effectifs.au_jour")
        .await
        .unwrap();
    ent.pilotage_epingler(etab, cpe, "cpe", "effectifs.au_jour")
        .await
        .unwrap();
    ent.pilotage_epingler(etab, cpe, "cpe", "effectifs.moyen")
        .await
        .unwrap();
    assert!(ent
        .pilotage_epingler(etab, cpe, "cpe", "inconnu.x")
        .await
        .is_err());
    let t = ent
        .pilotage_tableau(etab, cpe, "cpe", "cpe", p)
        .await
        .unwrap();
    let epinglees: Vec<&str> = t
        .tuiles
        .iter()
        .filter(|x| x.epinglee)
        .map(|x| x.code.as_str())
        .collect();
    assert_eq!(
        epinglees,
        vec!["effectifs.au_jour", "effectifs.moyen"],
        "au_jour n'est pas au modèle cpe par défaut"
    );
    let td = ent
        .pilotage_tableau(etab, dir, "direction", "cpe", p)
        .await
        .unwrap();
    assert!(
        td.tuiles.iter().all(|x| !x.epinglee),
        "les épingles d'un autre ne se voient pas"
    );
    ent.pilotage_desepingler(etab, cpe, "cpe", "effectifs.moyen")
        .await
        .unwrap();
    assert_eq!(
        ent.pilotage_tableau(etab, cpe, "cpe", "cpe", p)
            .await
            .unwrap()
            .tuiles
            .iter()
            .filter(|x| x.epinglee)
            .count(),
        1
    );
    // Douze épingles au plus.
    let catalogue = ent
        .pilotage_catalogue(etab, dir, "direction")
        .await
        .unwrap();
    for i in catalogue
        .iter()
        .filter(|i| i.code != "assiduite.retards")
        .take(12)
    {
        let _ = ent.pilotage_epingler(etab, dir, "direction", &i.code).await;
    }
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM pil_epingle WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(dir)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 12);
    assert!(
        ent.pilotage_epingler(etab, dir, "direction", "assiduite.retards")
            .await
            .is_err(),
        "treizième épingle"
    );

    // Journal : une ligne par consultation, le profil seulement, jamais une valeur ; ajout seul.
    let (c, v): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(sum(nb_eleves_nommes), 0)::bigint FROM ent_pil_consultation WHERE etablissement_id = $1 AND user_id = $2 AND intention = 'tableau.direction'",
    ).bind(etab).bind(dir).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(c >= 1);
    assert_eq!(v, 0);

    // IND-116 : l'évolution reprend les périodes de même nature qui ont une valeur, de la plus ancienne à la choisie.
    let precedente = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "semaine", lundi - Duration::days(7), lundi - Duration::days(1))
        .await
        .unwrap();
    ent.pilotage_ecrire_calcul(etab, "effectifs.au_jour", precedente, "nuit", &[cel(110)]).await.unwrap();
    let serie = ent.pilotage_serie(etab, dir, "direction", "effectifs.au_jour", p).await.unwrap();
    assert_eq!(serie.iter().map(|x| x.valeur.numerateur).collect::<Vec<_>>(), vec![Some(110.0), Some(120.0)]);
    assert_eq!(ent.pilotage_serie(etab, dir, "direction", "effectifs.au_jour", precedente).await.unwrap().len(), 1);
    assert!(ent.pilotage_serie(etab, cast.parent_lea.user_id, "parent", "effectifs.au_jour", p).await.is_err());

    // IND-154, IND-155 : personne n'est abonné d'office ; le résumé part le lundi seulement, aux droits du moment.
    assert!(!ent.pilotage_resume_abonne(etab, dir, "direction").await.unwrap());
    assert!(ent.pilotage_resume_abonner(etab, cast.parent_lea.user_id, "parent", true).await.is_err());
    let mois = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "mois", lundi.with_day(1).unwrap(), fin_de_mois(lundi))
        .await
        .unwrap();
    ent.pilotage_ecrire_calcul(etab, "effectifs.au_jour", mois, "nuit", &[cel(125)]).await.unwrap();
    ent.pilotage_resume_abonner(etab, dir, "direction", true).await.unwrap();
    assert!(ent.pilotage_resume_abonne(etab, dir, "direction").await.unwrap());
    assert_eq!(ent.pilotage_resume_envoyer_a(etab, lundi + Duration::days(1), 9).await.unwrap(), 0, "pas un lundi");
    assert_eq!(ent.pilotage_resume_envoyer_a(etab, lundi, 2).await.unwrap(), 0, "pas la nuit");
    assert_eq!(ent.pilotage_resume_envoyer_a(etab, lundi, 9).await.unwrap(), 1);
    ent.pilotage_resume_abonner(etab, dir, "direction", false).await.unwrap();
    assert_eq!(ent.pilotage_resume_envoyer_a(etab, lundi, 9).await.unwrap(), 0, "désabonné");
    // Le jour d'envoi est réglable : au mardi, la semaine suivante part le mardi et non le lundi.
    ent.pilotage_resume_abonner(etab, dir, "direction", true).await.unwrap();
    crate::tests_reglages_p28::regler(&ent, etab, dir, "pilotage.resume_jour", serde_json::json!(2)).await;
    assert_eq!(ent.pilotage_resume_envoyer_a(etab, lundi + Duration::days(7), 9).await.unwrap(), 0, "plus le lundi");
    assert_eq!(ent.pilotage_resume_envoyer_a(etab, lundi + Duration::days(8), 9).await.unwrap(), 1);
}

fn fin_de_mois(jour: NaiveDate) -> NaiveDate {
    let premier = jour.with_day(1).unwrap();
    (premier + Duration::days(32)).with_day(1).unwrap() - Duration::days(1)
}
