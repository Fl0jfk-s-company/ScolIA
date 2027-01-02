//! Socle 38 : salles réquisitionnées, calendrier publié, conflits, éprouvés contre PostgreSQL (feature `labo`).

use super::tests_sante_s3::{interdit, labo};
use crate::examens_ex2::{CiblePublic, ModifEpreuve, NouvelleEpreuve, NouvelleSession, Version};
use crate::examens_ex3::NouvelleSalle;
use crate::service::EntDbError;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

#[tokio::test]
async fn ex2c_calendrier_publie_conflits_et_salles() {
    let Some((ent, cast)) = labo().await else { return eprintln!("skip: ENT_DATABASE_URL") };
    let etab = cast.etablissement_id;
    let (dir, adm, prof, par) = (cast.direction.user_id, cast.administratif.user_id, cast.prof.user_id, cast.parent_lea.user_id);
    let lea = cast.eleve_lea_id;
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(pool).await.unwrap();
    let fin_an: NaiveDate = sqlx::query_scalar("SELECT date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let j = (jour + Duration::days(3)).min(fin_an);
    let debut = DateTime::<Utc>::from_naive_utc_and_offset(j.and_hms_opt(8, 0, 0).unwrap(), Utc);
    let t = format!("CAL-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let sid = ent.examens_session_creer_for_actor(etab, adm, "administratif", NouvelleSession { annee_id: None, nature: "interne".into(), gabarit_code: None, titre: t, du: jour, au: j, responsable_user_id: None, regle_notes: None }).await.unwrap();
    let ep = ent.examens_epreuve_ajouter_for_actor(etab, adm, "administratif", sid, NouvelleEpreuve { matiere_id: None, libelle: "Maths".into(), nature: "ecrit".into(), debut, duree_minutes: 120, materiel: None, anonymat: None }).await.unwrap();
    ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep, CiblePublic { niveau_id: None, classe_id: None, groupe_id: None, eleve_id: Some(lea) }).await.unwrap();

    // Brouillon : ni publication ni visibilité.
    assert!(matches!(ent.examens_calendrier_publier_for_actor(etab, adm, "administratif", sid).await, Err(EntDbError::Refus(..))));
    assert!(ent.examens_mes_epreuves_for_actor(etab, par, "parent").await.unwrap().iter().all(|e| e.epreuve_id != ep));
    let v = ent.examens_session_for_actor(etab, dir, "direction", sid).await.unwrap().session.version;
    ent.examens_session_planifier_for_actor(etab, dir, "direction", sid, Version { version: v }).await.unwrap();
    assert!(interdit(ent.examens_calendrier_publier_for_actor(etab, prof, "prof", sid).await));
    assert_eq!(ent.examens_calendrier_publier_for_actor(etab, adm, "administratif", sid).await.unwrap(), 1);
    assert!(matches!(ent.examens_calendrier_publier_for_actor(etab, adm, "administratif", sid).await, Err(EntDbError::Refus(..))), "une seule fois");
    assert!(ent.examens_session_for_actor(etab, dir, "direction", sid).await.unwrap().session.calendrier_publie);

    // La famille voit l'épreuve de l'élève ; un personnel la voit sans nom d'élève.
    let famille = ent.examens_mes_epreuves_for_actor(etab, par, "parent").await.unwrap();
    assert!(famille.iter().any(|e| e.epreuve_id == ep && e.eleve_id == Some(lea)));
    assert!(ent.examens_mes_epreuves_for_actor(etab, prof, "prof").await.unwrap().iter().any(|e| e.epreuve_id == ep && e.eleve.is_none()));

    // L'épreuve publiée entre dans l'agenda de la famille (20 C3).
    let acteur = crate::Acteur { etablissement_id: etab, user_id: par, role: "parent" };
    let agenda = ent.cdt_agenda(&acteur, Some(lea), jour, j).await.unwrap();
    assert!(agenda.lignes.iter().any(|l| l.id == ep && l.genre == "epreuve"), "{:?}", agenda.lignes);

    // Conflits : une sortie et une exclusion conservatoire le jour de l'épreuve sont signalées.
    assert!(interdit(ent.examens_conflits_for_actor(etab, prof, "prof", sid).await));
    assert!(ent.examens_conflits_for_actor(etab, adm, "administratif", sid).await.unwrap().is_empty());
    sqlx::query("INSERT INTO ent_stage (id, etablissement_id, eleve_id, dispositif_code, du, au, etat) SELECT $1, $2, $3, code, $4, $4, 'signe' FROM ref_stage_dispositif ORDER BY code LIMIT 1")
        .bind(Uuid::new_v4()).bind(etab).bind(lea).bind(j).execute(pool).await.unwrap();
    let conflits = ent.examens_conflits_for_actor(etab, adm, "administratif", sid).await.unwrap();
    assert!(conflits.iter().any(|c| c.epreuve_id == ep && c.nature == "stage"), "{conflits:?}");

    // Salles : sans salle, refus ; avec une salle, elle devient indisponible une seule fois, et l'annulation la rend.
    assert!(matches!(ent.examens_salles_requisitionner_for_actor(etab, dir, "direction", ep, true).await, Err(EntDbError::Refus(..))));
    let salle = Uuid::new_v4();
    let site = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Site examen')")
        .bind(site).bind(etab).bind(format!("EX2C-{}", &site.simple().to_string()[..8])).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, capacite, actif, site_id, created_by_user_id) VALUES ($1, $2, $3, 'Salle examen', 40, true, $4, $5)")
        .bind(salle).bind(etab).bind(format!("EX{}", &salle.simple().to_string()[..6])).bind(site).bind(dir).execute(pool).await.unwrap();
    ent.examens_salle_ajouter_for_actor(etab, dir, "direction", ep, NouvelleSalle { salle_id: salle, capacite_utile: Some(20), a_part: false, responsable_user_id: None }).await.unwrap();
    assert!(ent.examens_requisition_apercu_for_actor(etab, dir, "direction", ep).await.unwrap().is_empty());
    let r = ent.examens_salles_requisitionner_for_actor(etab, dir, "direction", ep, true).await.unwrap();
    assert_eq!((r.salles, r.cours_sans_salle, r.cours_refuses), (1, 0, 0), "{r:?}");
    assert_eq!(ent.examens_salles_requisitionner_for_actor(etab, dir, "direction", ep, false).await.unwrap().salles, 0, "rejouable");
    let vivantes = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_salle_indisponibilite WHERE etablissement_id = $1 AND evenement_ref = $2 AND annulee_le IS NULL")
            .bind(etab).bind(ep).fetch_one(pool).await.unwrap()
    };
    assert_eq!(vivantes().await, 1);
    // Retirer la salle rend sa réservation aussitôt.
    let salle_epreuve = ent.examens_salles_for_actor(etab, dir, "direction", ep).await.unwrap()[0].id;
    ent.examens_salle_retirer_for_actor(etab, dir, "direction", salle_epreuve).await.unwrap();
    assert_eq!(vivantes().await, 0);
    ent.examens_salle_ajouter_for_actor(etab, dir, "direction", ep, NouvelleSalle { salle_id: salle, capacite_utile: Some(20), a_part: false, responsable_user_id: None }).await.unwrap();
    assert_eq!(ent.examens_salles_requisitionner_for_actor(etab, dir, "direction", ep, false).await.unwrap().salles, 1);
    // Déplacer l'épreuve déplace la fin de salle et rend l'ancienne réservation.
    let vue = ent.examens_session_for_actor(etab, dir, "direction", sid).await.unwrap().epreuves.into_iter().find(|e| e.id == ep).unwrap();
    ent.examens_epreuve_modifier_for_actor(etab, dir, "direction", ep, ModifEpreuve { version: vue.version, matiere_id: None, libelle: vue.libelle, nature: vue.nature, debut: debut + Duration::hours(3), duree_minutes: 120, materiel: None, anonymat: false }).await.unwrap();
    assert_eq!(vivantes().await, 0);
    assert_eq!(ent.examens_salles_requisitionner_for_actor(etab, dir, "direction", ep, false).await.unwrap().salles, 1);
    ent.examens_epreuve_annuler_for_actor(etab, dir, "direction", ep, crate::examens_ex2::Motif { motif: "Reportée".into() }).await.unwrap();
    assert_eq!(vivantes().await, 0);
}
