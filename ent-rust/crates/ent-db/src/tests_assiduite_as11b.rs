//! Socle 12, lot AS11b (registre d'appel, absences d'une période, employeur, statistiques). Réf. : RA-01, RA-20, RA-31, R-AS27,
//! AS-189 à AS-193. Sans `ENT_DATABASE_URL` : ignorés par absence de base (le test échoue en CI, qui fournit Postgres).

use super::*;
use chrono::{NaiveDate, NaiveTime};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn t(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).unwrap()
}

async fn demi_journee(
    ent: &PgEnt,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
    periode: &str,
    non_justifiee: bool,
) {
    sqlx::query(
        "INSERT INTO ent_asd_demi_journee (etablissement_id, eleve_id, jour, periode, minutes_manquees, minutes_non_justifiees,
                seances_manquees, seances_non_justifiees, regle_valide_du, definition, seuil_minutes, coupure, coupure_source,
                calendrier_source, compte, non_justifiee, raison)
         VALUES ($1, $2, $3, $4, 120, 0, 2, 0, '2000-01-01', 'minutes', 30, '12:00', 'regle', 'repli', true, $5, 'compte')
         ON CONFLICT DO NOTHING",
    )
    .bind(etab)
    .bind(eleve)
    .bind(jour)
    .bind(periode)
    .bind(non_justifiee)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

#[tokio::test]
async fn as11b_registre_periode_statistiques_employeur() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (prof, cpe, dir) = (cast.prof.user_id, cast.cpe.user_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();

    // Un appel validé de 4B : Léa absente (registre, demi-journée de classe observée).
    let c = ent
        .seed_creneau_du_jour(etab, "4B", "AS11B", prof, jour, t(8, 0), t(9, 0), None)
        .await
        .expect("créneau")
        .id;
    let appel = ent
        .ouvrir_appel(etab, c, jour, prof, "prof")
        .await
        .expect("ouvrir")
        .0
        .id;
    let lu = ent.appel_v2_lu(etab, appel, prof, "prof").await.unwrap();
    let absent = lu.lignes[0].eleve_id;
    ent.pointer_ligne_v2(
        etab,
        appel,
        absent,
        prof,
        "prof",
        SaisieLigne {
            etat: "absent".into(),
            minutes: None,
            lieu_code: None,
        },
        "web",
    )
    .await
    .unwrap();
    ent.valider_appel_v2(
        etab,
        appel,
        prof,
        "prof",
        ValidationAppel {
            confirme_non_pointes: true,
            canal: Some("web".into()),
        },
    )
    .await
    .unwrap();

    // Droits : le professeur et la famille ne lisent rien ; la vie scolaire consulte mais n'exporte pas ; la direction exporte.
    for (u, r) in [(prof, "prof"), (cast.parent_lea.user_id, "parent")] {
        assert!(
            matches!(
                ent.registre_appel_for_actor(etab, u, r, "4B", jour, jour)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.statistiques_assiduite_for_actor(etab, u, r, jour, jour)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.absences_periode_for_actor(etab, u, r, absent, jour, jour)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.registre_appel_export_for_actor(etab, u, r, "4B", jour, jour)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.employeur_export_for_actor(etab, u, r, absent, jour, jour)
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
    }
    assert!(matches!(
        ent.registre_appel_export_for_actor(etab, cpe, "cpe", "4B", jour, jour)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Registre : l'appel et la ligne d'absence, sans motif ; borné à 31 jours ; classe obligatoire.
    let registre = ent
        .registre_appel_for_actor(etab, cpe, "cpe", "4B", jour, jour)
        .await
        .unwrap();
    let ligne = registre
        .iter()
        .find(|l| l.etat == "absent" && l.etat_appel == "valide")
        .expect("la ligne d'absence figure au registre");
    assert_eq!(
        (
            ligne.etat.as_str(),
            ligne.etat_appel.as_str(),
            ligne.classe.as_str()
        ),
        ("absent", "valide", "4B")
    );
    assert_eq!(ligne.heure_debut.as_deref(), Some("08:00"));
    let csv = crate::assiduite_as11b::registre_csv(
        &ent.registre_appel_export_for_actor(etab, dir, "direction", "4B", jour, jour)
            .await
            .unwrap(),
    );
    assert!(csv.lines().count() >= 2 && csv.contains(";absent;"));
    assert!(matches!(
        ent.registre_appel_for_actor(
            etab,
            cpe,
            "cpe",
            "4B",
            jour,
            jour + chrono::Duration::days(40)
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.registre_appel_for_actor(etab, cpe, "cpe", " ", jour, jour)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(
        ent.registre_appel_for_actor(etab, cpe, "cpe", "ZZ9", jour, jour)
            .await
            .unwrap()
            .is_empty(),
        "une autre classe : rien"
    );

    // absences_periode : 3 demi-journées dont 2 non justifiées, un retard de 12 min, sur une période à part.
    let (du, au) = (
        NaiveDate::from_ymd_opt(2031, 3, 1).unwrap(),
        NaiveDate::from_ymd_opt(2031, 3, 31).unwrap(),
    );
    let lea = cast.eleve_lea_id;
    demi_journee(&ent, etab, lea, du, "matin", true).await;
    demi_journee(&ent, etab, lea, du, "apres_midi", true).await;
    demi_journee(
        &ent,
        etab,
        lea,
        du + chrono::Duration::days(1),
        "matin",
        false,
    )
    .await;
    sqlx::query("INSERT INTO ent_asd_retard (id, etablissement_id, eleve_id, jour, arrivee_heure, minutes, motif_code, cree_par) VALUES ($1, $2, $3, $4, '08:12', 12, 'transport', $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(lea).bind(du + chrono::Duration::days(2)).bind(dir)
        .execute(ent.pool_verif()).await.unwrap();
    let p = ent
        .absences_periode_for_actor(etab, dir, "direction", lea, du, au)
        .await
        .unwrap();
    assert_eq!(
        (
            p.demi_journees,
            p.dont_non_justifiees,
            p.retards,
            p.minutes_de_retard
        ),
        (3, 2, 1, 12)
    );
    let vide = ent
        .absences_periode_for_actor(
            etab,
            cpe,
            "cpe",
            lea,
            du - chrono::Duration::days(60),
            du - chrono::Duration::days(40),
        )
        .await
        .unwrap();
    assert_eq!((vide.demi_journees, vide.retards), (0, 0));
    assert!(matches!(
        ent.absences_periode_for_actor(etab, dir, "direction", Uuid::new_v4(), du, au)
            .await,
        Err(EntDbError::Domain(_))
    ));
    let classe = ent
        .absences_periode_classe_for_actor(etab, dir, "direction", "4B", du, au)
        .await
        .unwrap();
    assert!(
        classe
            .iter()
            .any(|x| x.eleve_id == lea && x.demi_journees == 3),
        "Léa est en 4B"
    );

    // Statistiques : jamais un nom ; la classe et le niveau cumulent ; sans appel validé sur la période, pas de taux.
    let s = ent
        .statistiques_assiduite_for_actor(etab, cpe, "cpe", du, au)
        .await
        .unwrap();
    let c4b = s
        .classes
        .iter()
        .find(|x| x.classe == "4B")
        .expect("classe 4B");
    assert!(
        c4b.demi_journees_absence >= 3 && c4b.dont_non_justifiees >= 2 && c4b.eleves_concernes >= 1
    );
    assert_eq!((c4b.demi_journees_classe, c4b.taux), (0, None));
    // Le niveau est celui de la fiche de la classe (référentiel), pas un chiffre tiré de son nom.
    assert!(s.niveaux.iter().any(|n| n.niveau == "4e"));
    assert!(s.jours.iter().any(|j| j.matin + j.apres_midi > 0));
    let json = serde_json::to_string(&s).unwrap();
    assert!(
        !json.contains("Harry") && !json.contains("Hermione") && !json.contains("Potter"),
        "aucun nom d'élève dans les statistiques"
    );
    let auj = ent
        .statistiques_assiduite_for_actor(etab, dir, "direction", jour, jour)
        .await
        .unwrap();
    let c = auj.classes.iter().find(|x| x.classe == "4B").unwrap();
    assert!(
        c.demi_journees_classe >= 1 && c.taux.is_some(),
        "un appel validé fait une demi-journée de classe"
    );
    assert!(matches!(
        ent.statistiques_assiduite_for_actor(
            etab,
            dir,
            "direction",
            jour,
            jour + chrono::Duration::days(400)
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    // Employeur : seulement pour un apprenti sous contrat.
    assert!(matches!(
        ent.employeur_export_for_actor(etab, dir, "direction", lea, du, au)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.employeur_export_for_actor(etab, dir, "direction", Uuid::new_v4(), du, au)
            .await,
        Err(EntDbError::Domain(_))
    ));
}
