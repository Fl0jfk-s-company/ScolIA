//! Socle 38 examens, lot EX1 : référentiels, calendrier daté, règles, certifications, éprouvés contre PostgreSQL
//! (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex1::{MajRegles, NouvelleCertification, NouvelleDate, NouvelleMesureRef};
use crate::service::EntDbError;
use chrono::NaiveDate;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn date(nature: &str, le: &str, source: &str) -> NouvelleDate {
    NouvelleDate {
        annee_id: None,
        nature: nature.into(),
        le: NaiveDate::parse_from_str(le, "%Y-%m-%d").unwrap(),
        heure: None,
        libelle: format!("Date {nature}"),
        source: source.into(),
        remplace: None,
    }
}

#[tokio::test]
async fn ex1_droits_mesures_calendrier_regles_certifications() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, prof, par, admin) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
        cast.admin.user_id,
    );
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();

    // Droits : direction et secrétariat organisent ; la direction seule paramètre ; les autres rôles n'ont rien.
    for (u, r) in [
        (cpe, "cpe"),
        (prof, "prof"),
        (par, "parent"),
        (admin, "admin"),
    ] {
        assert!(
            interdit(ent.examens_mesures_for_actor(etab, u, r, false).await),
            "{r}"
        );
        assert!(
            interdit(ent.examens_calendrier_for_actor(etab, u, r, None).await),
            "{r}"
        );
        assert!(
            interdit(ent.examens_regles_for_actor(etab, u, r).await),
            "{r}"
        );
    }
    assert!(
        interdit(
            ent.examens_regles_for_actor(etab, adm, "administratif")
                .await
        ),
        "le secrétariat ne paramètre pas"
    );
    assert!(interdit(
        ent.examens_certifications_for_actor(etab, adm, "administratif")
            .await
    ));

    // Mesures : préréglages chargés une fois (idempotent), ajout, doublon, code invalide, archivage sans suppression.
    let n = ent
        .examens_mesures_charger_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert!(
        n > 0
            || !ent
                .examens_mesures_for_actor(etab, dir, "direction", false)
                .await
                .unwrap()
                .is_empty()
    );
    assert_eq!(
        ent.examens_mesures_charger_for_actor(etab, dir, "direction")
            .await
            .unwrap(),
        0,
        "idempotent"
    );
    let l = ent
        .examens_mesures_for_actor(etab, dir, "direction", false)
        .await
        .unwrap();
    assert!(l.iter().any(|m| m.code == "tiers_temps"
        && m.famille == "temps"
        && m.parametre_unite == "fraction"));
    let code = format!("mesure_{}", &Uuid::new_v4().simple().to_string()[..8]);
    let nouvelle = |c: &str, f: &str| NouvelleMesureRef {
        code: c.into(),
        libelle: "Mesure d'essai".into(),
        famille: f.into(),
        parametre_unite: "aucun".into(),
    };
    assert!(refus(
        ent.examens_mesure_ajouter_for_actor(
            etab,
            dir,
            "direction",
            nouvelle("Mauvais Code", "salle")
        )
        .await
    ));
    assert!(refus(
        ent.examens_mesure_ajouter_for_actor(etab, dir, "direction", nouvelle(&code, "inconnue"))
            .await
    ));
    let id = ent
        .examens_mesure_ajouter_for_actor(etab, adm, "administratif", nouvelle(&code, "salle"))
        .await
        .unwrap();
    assert!(
        refus(
            ent.examens_mesure_ajouter_for_actor(etab, dir, "direction", nouvelle(&code, "salle"))
                .await
        ),
        "doublon"
    );
    ent.examens_mesure_archiver_for_actor(etab, dir, "direction", id, true)
        .await
        .unwrap();
    assert!(!ent
        .examens_mesures_for_actor(etab, dir, "direction", false)
        .await
        .unwrap()
        .iter()
        .any(|m| m.id == id));
    assert!(ent
        .examens_mesures_for_actor(etab, dir, "direction", true)
        .await
        .unwrap()
        .iter()
        .any(|m| m.id == id && m.archive));
    ent.examens_mesure_archiver_for_actor(etab, dir, "direction", id, false)
        .await
        .unwrap();
    assert!(introuvable(
        ent.examens_mesure_archiver_for_actor(etab, dir, "direction", Uuid::new_v4(), true)
            .await
    ));
    // Garde en base : suppression et changement de code refusés.
    assert!(sqlx::query("DELETE FROM ent_exa_mesure_ref WHERE id = $1")
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_exa_mesure_ref SET code = 'autre_code' WHERE id = $1")
            .bind(id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Calendrier : source obligatoire (R-EX2), nature contrôlée, correction = nouvelle ligne + ancienne retirée.
    assert!(refus(
        ent.examens_date_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            date("resultats_dnb", "2027-07-02", "  ")
        )
        .await
    ));
    assert!(refus(
        ent.examens_date_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            date("inconnue", "2027-07-02", "BO")
        )
        .await
    ));
    let d1 = ent
        .examens_date_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            date("resultats_dnb", "2027-07-02", "BO spécial n° 4 de 2026"),
        )
        .await
        .unwrap();
    let mut corr = date("resultats_dnb", "2027-07-03", "Note de service corrigée");
    corr.remplace = Some(d1);
    let d2 = ent
        .examens_date_ajouter_for_actor(etab, dir, "direction", corr)
        .await
        .unwrap();
    let cal = ent
        .examens_calendrier_for_actor(etab, adm, "administratif", None)
        .await
        .unwrap();
    assert!(
        cal.iter().any(|d| d.id == d2) && !cal.iter().any(|d| d.id == d1),
        "l'ancienne date est retirée"
    );
    let mut mauvaise = date("autre", "2027-07-04", "BO");
    mauvaise.remplace = Some(Uuid::new_v4());
    assert!(introuvable(
        ent.examens_date_ajouter_for_actor(etab, dir, "direction", mauvaise)
            .await
    ));
    ent.examens_date_retirer_for_actor(etab, dir, "direction", d2)
        .await
        .unwrap();
    assert!(
        introuvable(
            ent.examens_date_retirer_for_actor(etab, dir, "direction", d2)
                .await
        ),
        "retrait une seule fois"
    );
    assert!(
        sqlx::query("UPDATE ent_exa_calendrier_date SET le = le + 1 WHERE id = $1")
            .bind(d2)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "date figée"
    );
    assert!(
        sqlx::query("DELETE FROM ent_exa_calendrier_date WHERE id = $1")
            .bind(d2)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Règles : préréglages S38-01 à S38-07, version optimiste, bornes.
    let r = ent
        .examens_regles_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        (
            r.retard_admission_minutes,
            r.gel_sujet_jours,
            r.simulation_dnb_familles,
            r.copie_convocation_majeur,
            r.correction_propres_eleves
        ),
        (60, 2, false, true, true)
    );
    let maj = |v: i32| MajRegles {
        version: v,
        retard_admission_minutes: 30,
        correction_propres_eleves: false,
        anonymat_defaut: true,
        gel_sujet_jours: 3,
        simulation_dnb_familles: false,
        copie_convocation_majeur: true,
        rappel_signature_j1: 10,
        rappel_signature_j2: 3,
    };
    let apres = ent
        .examens_regles_maj_for_actor(etab, dir, "direction", maj(r.version))
        .await
        .unwrap();
    assert_eq!(
        (
            apres.version,
            apres.retard_admission_minutes,
            apres.anonymat_defaut
        ),
        (r.version + 1, 30, true)
    );
    assert!(
        matches!(
            ent.examens_regles_maj_for_actor(etab, dir, "direction", maj(r.version))
                .await,
            Err(EntDbError::Refus(crate::service::RefusMetier::Conflit, _))
        ),
        "version périmée"
    );
    let mut hors = maj(apres.version);
    hors.rappel_signature_j1 = 2;
    assert!(refus(
        ent.examens_regles_maj_for_actor(etab, dir, "direction", hors)
            .await
    ));
    let mut hors = maj(apres.version);
    hors.retard_admission_minutes = 500;
    assert!(refus(
        ent.examens_regles_maj_for_actor(etab, dir, "direction", hors)
            .await
    ));
    assert!(interdit(
        ent.examens_regles_maj_for_actor(etab, adm, "administratif", maj(apres.version))
            .await
    ));

    // Certifications.
    ent.examens_certifications_charger_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        ent.examens_certifications_charger_for_actor(etab, dir, "direction")
            .await
            .unwrap(),
        0
    );
    let c = ent
        .examens_certifications_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(["pix", "assr1", "assr2", "asns", "psc1"]
        .iter()
        .all(|k| c.iter().any(|x| x.code == *k)));
    let nc = |code: &str, nat: &str| NouvelleCertification {
        code: code.into(),
        libelle: "Certification d'essai".into(),
        nature: nat.into(),
    };
    assert!(
        refus(
            ent.examens_certification_ajouter_for_actor(etab, dir, "direction", nc("pix", "pix"))
                .await
        ),
        "doublon"
    );
    assert!(refus(
        ent.examens_certification_ajouter_for_actor(etab, dir, "direction", nc("libre_x", "autre"))
            .await
    ));
    let cid = ent
        .examens_certification_ajouter_for_actor(
            etab,
            dir,
            "direction",
            nc(
                &format!("libre_{}", &Uuid::new_v4().simple().to_string()[..6]),
                "libre",
            ),
        )
        .await
        .unwrap();
    ent.examens_certification_archiver_for_actor(etab, dir, "direction", cid, true)
        .await
        .unwrap();
    assert!(ent
        .examens_certifications_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == cid && x.archive));
}
