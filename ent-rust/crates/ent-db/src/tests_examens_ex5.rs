//! Socle 38 examens, lot EX5 : décisions d'aménagement et mesures appliquées, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::examens_ex5::{MesureDecision, NouvelleDecision, Recours};
use chrono::{DateTime, NaiveDate, Utc};
use uuid::Uuid;

fn md(code: &str, valeur: Option<f64>, statut: &str) -> MesureDecision {
    MesureDecision {
        code: code.into(),
        valeur,
        statut: statut.into(),
    }
}

#[tokio::test]
async fn ex5_decisions_et_mesures_appliquees() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
    );
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    ent.examens_mesures_charger_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let midi = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(11, 0, 0).unwrap(), Utc);
    let lea = cast.eleve_lea_id;

    let nouvelle = |mesures: Vec<MesureDecision>, remplace: Option<Uuid>| NouvelleDecision {
        eleve_id: lea,
        examen_code: "brevet".into(),
        session_libelle: None,
        autorite: "MDPH".into(),
        decide_le: jour,
        valable_jusqu_au: None,
        mesures,
        remplace,
    };

    // Droits : seuls les gestionnaires enregistrent ; les autres sont refusés.
    for (u, r) in [(cpe, "cpe"), (par, "parent")] {
        assert!(
            interdit(
                ent.examens_decision_enregistrer_for_actor(
                    etab,
                    u,
                    r,
                    nouvelle(vec![md("tiers_temps", Some(0.3333), "accordee")], None)
                )
                .await
            ),
            "{r}"
        );
    }
    // Gardes : majoration au-delà du tiers, mesure inconnue, valeur sur une mesure sans paramètre, décision vide.
    assert!(refus(
        ent.examens_decision_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            nouvelle(vec![md("tiers_temps", Some(0.5), "accordee")], None)
        )
        .await
    ));
    assert!(refus(
        ent.examens_decision_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            nouvelle(vec![md("inconnue_xx", None, "accordee")], None)
        )
        .await
    ));
    assert!(refus(
        ent.examens_decision_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            nouvelle(vec![], None)
        )
        .await
    ));

    // Décision valide, puis remplacement par une plus récente.
    let d1 = ent
        .examens_decision_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            nouvelle(vec![md("tiers_temps", Some(0.3333), "accordee")], None),
        )
        .await
        .unwrap();
    let d2 = ent
        .examens_decision_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            nouvelle(vec![md("tiers_temps", Some(0.25), "accordee")], Some(d1)),
        )
        .await
        .unwrap();
    let l = ent
        .examens_decisions_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert!(
        l.iter().any(|d| d.id == d1 && d.remplacee) && l.iter().any(|d| d.id == d2 && !d.remplacee)
    );

    // Recours : déposé puis issue ; une issue exige le dépôt.
    ent.examens_decision_recours_for_actor(
        etab,
        adm,
        "administratif",
        d2,
        Recours {
            depose_le: jour,
            issue: None,
        },
    )
    .await
    .unwrap();
    ent.examens_decision_recours_for_actor(
        etab,
        adm,
        "administratif",
        d2,
        Recours {
            depose_le: jour,
            issue: Some("maintenue".into()),
        },
    )
    .await
    .unwrap();

    // Épreuve avec Léa comme candidate ; application des mesures.
    let t = format!("MS-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: t,
                du: jour.max(debut_an),
                au: jour.min(fin_an).max(jour.max(debut_an)),
                responsable_user_id: None,
                regle_notes: None,
            },
        )
        .await
        .unwrap();
    let ep = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            NouvelleEpreuve {
                matiere_id: None,
                libelle: "Français".into(),
                nature: "ecrit".into(),
                debut: midi,
                duree_minutes: 90,
                materiel: None,
                anonymat: None,
            },
        )
        .await
        .unwrap();
    ent.examens_public_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ep,
        CiblePublic {
            niveau_id: None,
            classe_id: None,
            groupe_id: None,
            eleve_id: Some(lea),
        },
    )
    .await
    .unwrap();
    assert!(interdit(
        ent.examens_mesures_appliquer_for_actor(etab, cpe, "cpe", ep)
            .await
    ));
    let n = ent
        .examens_mesures_appliquer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(n >= 0);
    // Idempotent : un second calcul remplace le premier.
    assert_eq!(
        ent.examens_mesures_appliquer_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        n
    );
    let v = ent
        .examens_mesures_appliquees_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let ligne = v
        .iter()
        .find(|a| a.eleve_id == lea)
        .expect("Léa candidate avec la décision en vigueur");
    let tt = ligne
        .mesures
        .iter()
        .find(|m| m.code == "tiers_temps")
        .expect("majoration appliquée");
    assert_eq!(tt.source, "decision");
    assert!(
        (tt.valeur.unwrap() - 0.25).abs() < 1e-6,
        "la décision la plus récente prévaut"
    );
}
