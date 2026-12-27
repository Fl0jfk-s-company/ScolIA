//! Socle 50 (L35) : jours sans classe, tableau de l'école, bilan de fin de cycle et livret en PDF, contre la base
//! locale (feature `labo`).

use super::*;
use crate::tests_ecole_e0::{annee_depuis_2000, classe, saisie, site};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use uuid::Uuid;

fn lundi_passe() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() - Duration::days(1);
    while j.weekday() != Weekday::Mon {
        j -= Duration::days(1);
    }
    j
}

async fn affecter(ent: &PgEnt, etab: Uuid, annee: Uuid, classe: Uuid, eleve: Uuid) {
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, '2000-01-01')",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .bind(classe)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

#[tokio::test]
async fn jour_ferme_refuse_l_appel_et_le_tableau_signale_retards_et_seuil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let s = site(&ent, etab).await;
    let mut profil = saisie(s, "elementaire");
    profil.seuil_signalement = Some(1);
    ent.ecole_profil_poser_for_actor(etab, "direction", profil).await.unwrap();
    let c = classe(&ent, etab, s).await;
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1").bind(c).fetch_one(ent.pool_verif()).await.unwrap();
    annee_depuis_2000(&ent, annee).await;
    affecter(&ent, etab, annee, c, lea).await;
    let user = Uuid::new_v4();
    let lundi = lundi_passe();
    let le = Utc.from_utc_datetime(&(lundi + Duration::days(1)).and_hms_opt(10, 0, 0).unwrap());

    // Avant tout appel : retard sur les deux demi-journées ; une famille ne lit pas le tableau.
    assert!(matches!(ent.ecole_tableau_for_actor(etab, "parent", user, lundi, le).await, Err(EntDbError::Forbidden)));
    let t = ent.ecole_tableau_for_actor(etab, "direction", user, lundi, le).await.unwrap();
    let ecole = t.ecoles.iter().find(|e| e.site_id == s).unwrap();
    let cl = ecole.classes.iter().find(|x| x.classe_id == c).unwrap();
    assert_eq!((cl.effectif, cl.matin.as_str(), cl.apres_midi.as_str()), (1, "en_retard", "en_retard"));
    // Un professeur sans cette classe n'en voit aucune.
    let t = ent.ecole_tableau_for_actor(etab, "prof", Uuid::new_v4(), lundi, le).await.unwrap();
    assert!(t.ecoles.iter().all(|e| e.classes.iter().all(|x| x.classe_id != c)));
    // Le professeur déclaré directeur de l'école en voit toutes les classes.
    let prof = cast.prof.user_id;
    let diriger = |qui: Option<Uuid>| {
        sqlx::query("UPDATE ent_ecole_profil SET directeur_user_id = $3 WHERE etablissement_id = $1 AND site_id = $2")
            .bind(etab)
            .bind(s)
            .bind(qui)
            .execute(ent.pool_verif())
    };
    diriger(Some(prof)).await.unwrap();
    let t = ent.ecole_tableau_for_actor(etab, "prof", prof, lundi, le).await.unwrap();
    assert!(t.ecoles.iter().any(|e| e.site_id == s && e.classes.iter().any(|x| x.classe_id == c)));
    diriger(None).await.unwrap();

    // Appel du matin clôturé avec une absence sans motif : fait, et l'élève atteint le seuil de 1.
    let a = ent.ecole_appel_ouvrir_for_actor(etab, "direction", user, c, lundi, "matin").await.unwrap();
    ent.ecole_appel_saisir_for_actor(etab, "direction", user, a.id, &[LigneAppelSaisie { eleve_id: lea, statut: "absent".into(), heure_arrivee: None, motif: None }]).await.unwrap();
    ent.ecole_appel_cloturer_for_actor(etab, "direction", user, a.id).await.unwrap();
    let t = ent.ecole_tableau_for_actor(etab, "direction", user, lundi, le).await.unwrap();
    let ecole = t.ecoles.iter().find(|e| e.site_id == s).unwrap();
    assert_eq!(ecole.classes.iter().find(|x| x.classe_id == c).unwrap().matin, "fait");
    assert!(ecole.alertes.iter().any(|x| x.eleve_id == lea && x.demi_journees == 1));

    // Fermeture au calendrier : l'appel est refusé et le tableau le dit.
    let mardi = lundi + Duration::days(1);
    sqlx::query("INSERT INTO ent_jour_calendrier (id, etablissement_id, jour, kind, libelle) VALUES (gen_random_uuid(), $1, $2, 'ferme', 'Pont de l''école')")
        .bind(etab)
        .bind(mardi)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    if mardi <= domain_eleve::horloge::jour_paris() {
        assert!(ent.ecole_appel_ouvrir_for_actor(etab, "direction", user, c, mardi, "matin").await.is_err());
    }
    let t = ent.ecole_tableau_for_actor(etab, "direction", user, mardi, le).await.unwrap();
    let ecole = t.ecoles.iter().find(|e| e.site_id == s).unwrap();
    assert_eq!(ecole.sans_classe.as_deref(), Some("Pont de l'école"));
    assert_eq!(ecole.classes.iter().find(|x| x.classe_id == c).unwrap().matin, "sans_classe");
}

#[tokio::test]
async fn bilan_de_cycle_et_livret_en_pdf_seulement_une_fois_vise() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire")).await.unwrap();
    let c = classe(&ent, etab, s).await;
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1").bind(c).fetch_one(ent.pool_verif()).await.unwrap();
    annee_depuis_2000(&ent, annee).await;
    affecter(&ent, etab, annee, c, lea).await;
    let ce2 = sqlx::query_scalar::<_, Uuid>("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES (gen_random_uuid(), $1, $2, $2) ON CONFLICT (etablissement_id, code) DO UPDATE SET code = EXCLUDED.code RETURNING id")
        .bind(etab).bind("CE2").fetch_one(ent.pool_verif()).await.unwrap();
    ent.classe_niveaux_poser_for_actor(etab, "direction", c, &[ce2]).await.unwrap();
    let user = Uuid::new_v4();
    let parent = cast.parent_lea.user_id;

    let l = ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "BF", &[PositionLivret { domaine: "francais".into(), maitrise: "atteints".into() }]).await.unwrap();
    assert!(ent.ecole_livret_periode_pdf_for_actor(etab, "direction", user, annee, lea, "BF").await.is_err(), "non visé");
    assert!(ent.ecole_livret_famille_pdf_for_actor(etab, parent, "parent", lea).await.is_err(), "rien à montrer");
    let tout: Vec<PositionLivret> = l.domaines_attendus.iter().map(|d| PositionLivret { domaine: d.clone(), maitrise: "atteints".into() }).collect();
    ent.ecole_livret_positionner_for_actor(etab, "direction", user, annee, lea, "BF", &tout).await.unwrap();
    ent.ecole_livret_apprecier_for_actor(etab, "direction", user, annee, lea, "BF", "Fin de cycle réussie.").await.unwrap();
    ent.ecole_livret_viser_for_actor(etab, "direction", user, annee, lea, "BF").await.unwrap();

    assert!(ent.ecole_livret_periode_pdf_for_actor(etab, "direction", user, annee, lea, "BF").await.unwrap().starts_with(b"%PDF"));
    assert!(ent.ecole_livret_famille_pdf_for_actor(etab, parent, "parent", lea).await.unwrap().starts_with(b"%PDF"));
    assert!(ent.ecole_livret_famille_pdf_for_actor(etab, cast.parent_tom.user_id, "parent", lea).await.is_err());
    assert!(matches!(ent.ecole_livret_periode_pdf_for_actor(etab, "parent", parent, annee, lea, "BF").await, Err(EntDbError::Forbidden)));
}
