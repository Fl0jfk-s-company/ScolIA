//! Socle 12, lot AS11a (décompte en jours pour la retenue de bourse, export des boursiers). Réf. : RA-28, R-AS31.
//! Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use crate::assiduite_as11::bornes_annee;
use crate::assiduite_as7::annee_scolaire_du;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

#[tokio::test]
async fn as11_jours_injustifies_et_export_bourses() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();
    let annee = annee_scolaire_du(aujourdhui);
    let (debut, _) = bornes_annee(&annee).unwrap();
    // 32 demi-journées injustifiées pour Léa (16 jours), 4 pour Tom ; une justifiée de Léa ne compte pas.
    for (eleve, jours) in [(cast.eleve_lea_id, 16i64), (cast.eleve_tom_id, 2)] {
        for k in 0..jours {
            for periode in ["matin", "apres_midi"] {
                sqlx::query(
                    "INSERT INTO ent_asd_demi_journee (etablissement_id, eleve_id, jour, periode, minutes_manquees, minutes_non_justifiees,
                            seances_manquees, seances_non_justifiees, regle_valide_du, definition, seuil_minutes, coupure, coupure_source,
                            calendrier_source, compte, non_justifiee, raison)
                     VALUES ($1, $2, $3, $4, 120, 120, 2, 2, '2000-01-01', 'minutes', 30, '12:00', 'regle', 'repli', true, true, 'compte')",
                )
                .bind(etab).bind(eleve).bind(debut + chrono::Duration::days(k)).bind(periode)
                .execute(ent.pool_verif()).await.unwrap();
            }
        }
    }
    sqlx::query(
        "INSERT INTO ent_asd_demi_journee (etablissement_id, eleve_id, jour, periode, minutes_manquees, minutes_non_justifiees,
                seances_manquees, seances_non_justifiees, regle_valide_du, definition, seuil_minutes, coupure, coupure_source,
                calendrier_source, compte, non_justifiee, raison)
         VALUES ($1, $2, $3, 'matin', 120, 0, 2, 0, '2000-01-01', 'minutes', 30, '12:00', 'regle', 'repli', true, false, 'compte')",
    )
    .bind(etab).bind(cast.eleve_lea_id).bind(debut + chrono::Duration::days(40))
    .execute(ent.pool_verif()).await.unwrap();
    // Droits : ni la CPE, ni un professeur, ni une famille.
    for (u, r) in [
        (cast.cpe.user_id, "cpe"),
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        assert!(
            matches!(
                ent.jours_injustifies_for_actor(etab, u, r, cast.eleve_lea_id, None, None)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.export_bourses_for_actor(etab, u, r, None, None, false)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
    }
    let lea = ent
        .jours_injustifies_for_actor(
            etab,
            dir,
            "direction",
            cast.eleve_lea_id,
            None,
            Some(debut + chrono::Duration::days(400)),
        )
        .await
        .unwrap();
    assert_eq!(
        (lea.demi_journees, lea.jours, lea.depasse, lea.jours_au_dela),
        (32, 16, true, 1)
    );
    assert!(lea.trimestre_franchissement.is_some());
    // Avant le seuil, la même élève n'a pas franchi : on borne à 10 jours.
    let tot = ent
        .jours_injustifies_for_actor(
            etab,
            dir,
            "direction",
            cast.eleve_lea_id,
            None,
            Some(debut + chrono::Duration::days(9)),
        )
        .await
        .unwrap();
    assert_eq!((tot.jours, tot.depasse), (10, false));
    assert!(matches!(
        ent.jours_injustifies_for_actor(
            etab,
            dir,
            "direction",
            cast.eleve_lea_id,
            Some("2026-2030".into()),
            None
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.jours_injustifies_for_actor(etab, dir, "direction", Uuid::new_v4(), None, None)
            .await,
        Err(EntDbError::Domain(_))
    ));
    // Export : sans dossier de bourse accordé, personne.
    assert!(ent
        .export_bourses_for_actor(etab, dir, "direction", None, None, false)
        .await
        .unwrap()
        .is_empty());
    // Un dossier accordé pour Léa (campagne de l'année) : elle seule figure, et au dépassement.
    let campagne = Uuid::new_v4();
    sqlx::query("INSERT INTO brs_campagne (id, etablissement_id, annee_scolaire, libelle, ouverture, cloture_prevue, cree_par) VALUES ($1, $2, $3, 'Campagne', $4, $5, $6)")
        .bind(campagne).bind(etab).bind(&annee).bind(debut).bind(debut + chrono::Duration::days(300)).bind(dir)
        .execute(ent.pool_verif()).await.unwrap();
    sqlx::query(
        "INSERT INTO brs_dossier (id, etablissement_id, campagne_id, eleve_id, statut, echelon, montant_annuel_centimes, mode_versement, decide_par, decide_le, saisi_par)
         SELECT $1, $2, $3, $4, 'accordee', 3, 30000, 'deduction', $5, now(), $5",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(cast.eleve_lea_id).bind(dir)
    .execute(ent.pool_verif()).await.unwrap();
    let export = ent
        .export_bourses_for_actor(
            etab,
            dir,
            "direction",
            None,
            Some(debut + chrono::Duration::days(400)),
            true,
        )
        .await
        .unwrap();
    assert_eq!(export.len(), 1);
    assert_eq!(export[0].eleve_id, cast.eleve_lea_id);
    assert!(crate::assiduite_as11::csv(&export).lines().count() == 2);
}
