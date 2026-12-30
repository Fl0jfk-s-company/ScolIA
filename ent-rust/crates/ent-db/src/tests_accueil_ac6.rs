//! Socle 14, lot AC6 « main courante » : règles testées contre la base locale (feature `labo`). La base de labo est
//! partagée : chaque test retrouve ses propres faits par identifiant.

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, Duration, TimeZone, Utc};
use ent_types::accueil::*;

fn t(h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 11, h, m, 0).unwrap()
}

fn fait(texte: &str, transmis: Option<&str>) -> McSaisieDto {
    McSaisieDto {
        categorie: "incident".into(),
        survenu_a: None,
        texte: texte.into(),
        personnes: vec!["visiteur".into(), "parent".into(), "parent".into()],
        transmis_a: transmis.map(str::to_string),
    }
}

const ACC: &str = "accueil";
const DIR: &str = "direction";

#[tokio::test]
async fn saisie_correction_suite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, dir) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.direction.user_id,
    );
    let e = ent
        .noter_main_courante_a(
            etab,
            acc,
            ACC,
            &fait("Portail forcé", Some("direction")),
            t(8, 0),
        )
        .await
        .unwrap();
    assert_eq!(
        e.personnes,
        vec!["parent".to_string(), "visiteur".to_string()]
    );
    let c = ent
        .corriger_main_courante_a(
            etab,
            acc,
            ACC,
            e.id,
            &fait("Portillon forcé", None),
            t(8, 5),
        )
        .await
        .unwrap();
    assert_eq!(c.texte.as_deref(), Some("Portillon forcé"));
    assert_eq!(c.transmis_a.as_deref(), Some("direction"));
    assert_eq!(c.versions.len(), 1);
    assert_eq!(c.versions[0].texte.as_deref(), Some("Portail forcé"));
    let jour = ent
        .main_courante_jour_a(etab, acc, ACC, t(9, 0))
        .await
        .unwrap();
    assert!(jour.entrees.iter().any(|x| x.id == e.id));
    let a_suivre = ent
        .main_courante_a_suivre_a(etab, dir, DIR, t(9, 0))
        .await
        .unwrap();
    assert!(a_suivre.iter().any(|x| x.id == e.id));
    // L'accueil ne donne pas de suite et ne relit pas l'historique.
    let suite = McSuiteSaisieDto {
        texte: "Serrurier appelé".into(),
    };
    assert!(matches!(
        ent.suivre_main_courante_a(etab, acc, ACC, e.id, &suite, t(9, 0))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let j = t(9, 0).date_naive();
    assert!(matches!(
        ent.main_courante_historique_a(etab, acc, ACC, j, j, t(9, 0))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let s = ent
        .suivre_main_courante_a(etab, dir, DIR, e.id, &suite, t(9, 10))
        .await
        .unwrap();
    assert_eq!(s.suites.len(), 1);
    let a_suivre = ent
        .main_courante_a_suivre_a(etab, dir, DIR, t(9, 20))
        .await
        .unwrap();
    assert!(!a_suivre.iter().any(|x| x.id == e.id));
}

#[tokio::test]
async fn refus_et_gardes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    let mut vieux = fait("Trop tard", None);
    vieux.survenu_a = Some(t(8, 0) - Duration::hours(30));
    assert!(ent
        .noter_main_courante_a(etab, acc, ACC, &vieux, t(8, 0))
        .await
        .is_err());
    let mut futur = fait("Demain", None);
    futur.survenu_a = Some(t(10, 0));
    assert!(ent
        .noter_main_courante_a(etab, acc, ACC, &futur, t(8, 0))
        .await
        .is_err());
    let mut mauvais = fait("x", None);
    mauvais.personnes = vec!["malade".into()];
    assert!(ent
        .noter_main_courante_a(etab, acc, ACC, &mauvais, t(8, 0))
        .await
        .is_err());
    assert!(matches!(
        ent.noter_main_courante_a(etab, cast.prof.user_id, "prof", &fait("x", None), t(8, 0))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let e = ent
        .noter_main_courante_a(etab, acc, ACC, &fait("Ajout seul", None), t(8, 0))
        .await
        .unwrap();
    for sql in [
        "DELETE FROM ent_accueil_mc_entree WHERE id = $1",
        "UPDATE ent_accueil_mc_entree SET texte = 'réécrit' WHERE id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(e.id)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "{sql}"
        );
    }
}
