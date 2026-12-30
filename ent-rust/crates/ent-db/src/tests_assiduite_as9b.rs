//! Socle 12, lot AS9b (alertes de suivi, export d'un signalement). Réf. : `docs/socles/12_ASSIDUITE.md` §13.4, §13.5.
//! Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use crate::assiduite_as9::NoterTransmission;
use crate::assiduite_as9b::TraiterAlerte;
use chrono::{Datelike, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

async fn demi_journees(ent: &PgEnt, etab: Uuid, eleve: Uuid, mois: NaiveDate, n: u32) {
    for i in 0..n {
        let jour = mois + chrono::Duration::days(i64::from(i / 2));
        let periode = if i % 2 == 0 { "matin" } else { "apres_midi" };
        sqlx::query(
            "INSERT INTO ent_asd_demi_journee (etablissement_id, eleve_id, jour, periode, minutes_manquees, minutes_non_justifiees,
                    seances_manquees, seances_non_justifiees, regle_valide_du, definition, seuil_minutes, coupure, coupure_source,
                    calendrier_source, compte, non_justifiee, raison)
             VALUES ($1, $2, $3, $4, 120, 120, 2, 2, '2000-01-01', 'minutes', 30, '12:00', 'regle', 'repli', true, true, 'compte')",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .bind(periode)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn as9b_alertes_idempotentes_et_traitement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let cpe = cast.cpe.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mois = NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).unwrap();
    // Seuils par défaut (4, 3, 5) : 3 demi-journées → « proche du seuil » ET « absences répétées » ; 0 pour Tom.
    demi_journees(&ent, etab, cast.eleve_lea_id, mois, 3).await;
    // Droits : un professeur ne recalcule pas, une famille non plus.
    assert!(interdit(
        ent.alertes_suivi_recalculer_for_actor(etab, cast.prof.user_id, "prof", jour)
            .await
    ));
    assert!(interdit(
        ent.alertes_suivi_for_actor(etab, cast.parent_lea.user_id, "parent", jour, false)
            .await
    ));
    let b = ent
        .alertes_suivi_recalculer_for_actor(etab, cpe, "cpe", jour)
        .await
        .unwrap();
    assert_eq!(b.creees_ou_mises_a_jour, 2);
    // Idempotent : un second recalcul ne change rien.
    let b2 = ent
        .alertes_suivi_recalculer_for_actor(etab, cpe, "cpe", jour)
        .await
        .unwrap();
    assert_eq!((b2.creees_ou_mises_a_jour, b2.rendues_caduques), (0, 0));
    let liste = ent
        .alertes_suivi_for_actor(etab, cpe, "cpe", jour, true)
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    assert!(liste
        .iter()
        .all(|a| a.eleve_id == cast.eleve_lea_id && a.valeur == 3 && !a.eleve_nom.is_empty()));
    // Traitement : issue de la liste fermée, une seule fois.
    let id = liste
        .iter()
        .find(|a| a.nature == "absences_repetees")
        .unwrap()
        .id;
    assert!(matches!(
        ent.alerte_suivi_traiter_for_actor(
            etab,
            cpe,
            "cpe",
            id,
            TraiterAlerte {
                issue: "autre".into()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    ent.alerte_suivi_traiter_for_actor(
        etab,
        cpe,
        "cpe",
        id,
        TraiterAlerte {
            issue: "famille_contactee".into(),
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.alerte_suivi_traiter_for_actor(
            etab,
            cpe,
            "cpe",
            id,
            TraiterAlerte {
                issue: "sans_suite".into()
            }
        )
        .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert_eq!(
        ent.alertes_suivi_for_actor(etab, cpe, "cpe", jour, true)
            .await
            .unwrap()
            .len(),
        1
    );
    // Tom atteint le seuil (4) : « absences répétées » sans « proche du seuil » ; l'alerte traitée de Léa garde son issue.
    demi_journees(&ent, etab, cast.eleve_tom_id, mois, 4).await;
    let b3 = ent
        .alertes_suivi_recalculer_for_actor(etab, cpe, "cpe", jour)
        .await
        .unwrap();
    assert!(b3.creees_ou_mises_a_jour >= 1);
    let tout = ent
        .alertes_suivi_for_actor(etab, cpe, "cpe", jour, false)
        .await
        .unwrap();
    let traitee = tout.iter().find(|a| a.id == id).unwrap();
    assert_eq!(
        (traitee.etat.as_str(), traitee.issue_code.as_deref()),
        ("traitee", Some("famille_contactee"))
    );
    assert!(tout.iter().any(|a| a.eleve_id == cast.eleve_tom_id
        && a.nature == "absences_repetees"
        && a.valeur == 4));
    assert!(!tout
        .iter()
        .any(|a| a.eleve_id == cast.eleve_tom_id && a.nature == "proche_seuil"));
}

#[tokio::test]
async fn as9b_export_signalement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mois = NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).unwrap();
    let mut ids = Vec::new();
    for (statut, eleve) in [
        ("propose", cast.eleve_lea_id),
        ("valide", cast.eleve_tom_id),
    ] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_signalement_assiduite (id, etablissement_id, eleve_id, mois, demi_journees, seuil, statut) VALUES ($1, $2, $3, $4, 4, 4, $5)")
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(mois)
            .bind(statut)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        for k in 0..4i64 {
            sqlx::query("INSERT INTO ent_signalement_assiduite_detail (etablissement_id, signalement_id, jour, periode, minutes) VALUES ($1, $2, $3, $4, 120)")
                .bind(etab)
                .bind(id)
                .bind(mois + chrono::Duration::days(k / 2))
                .bind(if k % 2 == 0 { "matin" } else { "apres_midi" })
                .execute(ent.pool_verif())
                .await
                .unwrap();
        }
        ids.push(id);
    }
    let (propose, valide) = (ids[0], ids[1]);
    let dir = cast.direction.user_id;
    // La CPE n'exporte pas (la direction décide et exporte) ; un signalement non validé ne s'exporte pas.
    assert!(interdit(
        ent.signalement_export_for_actor(etab, cast.cpe.user_id, "cpe", valide)
            .await
    ));
    assert!(matches!(
        ent.signalement_export_for_actor(etab, dir, "direction", propose)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(matches!(
        ent.signalement_export_for_actor(etab, dir, "direction", Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(_))
    ));
    let e = ent
        .signalement_export_for_actor(etab, dir, "direction", valide)
        .await
        .unwrap();
    assert_eq!(e.lignes.len(), 4);
    assert!(e.transmission.is_none());
    assert!(e.csv().lines().count() == 5);
    assert!(e.pdf().starts_with(b"%PDF"));
    // Une fois transmis, l'export porte la trace de transmission.
    sqlx::query("UPDATE ent_signalement_assiduite SET statut = 'emis' WHERE id = $1")
        .bind(valide)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.signalement_transmission_noter_for_actor(
        etab,
        dir,
        "direction",
        valide,
        NoterTransmission {
            transmis_le: jour,
            outil_code: "adesco".into(),
            reference: Some("DOS-7".into()),
        },
    )
    .await
    .unwrap();
    let e = ent
        .signalement_export_for_actor(etab, dir, "direction", valide)
        .await
        .unwrap();
    let t = e.transmission.unwrap();
    assert!(t.contains("ADESCO") && t.contains("DOS-7"));
}
