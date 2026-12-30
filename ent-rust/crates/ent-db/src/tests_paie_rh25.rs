//! Socle 49 (paie), lot RH25 : contrats de l'EPLE, AED, AESH, PEC, vacation (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | autorisation du CA exigée (AED, PEC), cadre cohérent avec l'engagement, droits | `declaration_et_garde_du_cadre` |
//! | cap des six ans calculé, caps proches, CDI proposé | `cap_des_six_ans` |
//! | AESH : élèves accompagnés sans chevauchement, aucune colonne médicale | `aesh_par_eleve` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh23::engagement;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

fn aed(debut: NaiveDate) -> DeclarerSuiviPublicBody {
    DeclarerSuiviPublicBody {
        cadre: "aed".into(),
        debut_cumul_le: debut,
        anciennete_anterieure_jours: 0,
        heures_annuelles_ref: None,
        credit_formation_heures: Some(200),
        autorisation_ca_ref: Some("CA-2026-09-17".into()),
        autorisation_ca_le: Some(jour(2026, 9, 17)),
        tuteur_agent_id: None,
    }
}

#[tokio::test]
async fn declaration_et_garde_du_cadre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let eng = engagement(&ent, c.etab, agent, "aed", "etat", jour(2026, 9, 1)).await;
    interdit(
        ent.rh_declarer_suivi_public_a(c.etab, c.gest, SEC, eng, &aed(jour(2026, 9, 1)), t(7, 9))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.public.gerer"]).await;
    // Un AED ne se recrute pas sans l'autorisation du CA ; référence et date vont ensemble.
    invalide(
        ent.rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &DeclarerSuiviPublicBody {
                autorisation_ca_ref: None,
                autorisation_ca_le: None,
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &DeclarerSuiviPublicBody {
                autorisation_ca_le: None,
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &DeclarerSuiviPublicBody {
                autorisation_ca_ref: Some("<script>".into()),
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await,
    );
    // Le cadre doit correspondre à la nature de l'engagement ; seul un PEC a un tuteur ; heures dans les bornes.
    invalide(
        ent.rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &DeclarerSuiviPublicBody {
                cadre: "aesh".into(),
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &DeclarerSuiviPublicBody {
                tuteur_agent_id: Some(agent),
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &DeclarerSuiviPublicBody {
                heures_annuelles_ref: Some(5000),
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await,
    );
    let s = ent
        .rh_declarer_suivi_public_a(c.etab, c.gest, SEC, eng, &aed(jour(2026, 9, 1)), t(7, 9))
        .await
        .unwrap();
    assert_eq!(s.heures_annuelles_ref, 1607, "service annuel par défaut");
    assert_eq!(s.cap_legal_le, Some(jour(2032, 9, 1)));
    en_conflit(
        ent.rh_declarer_suivi_public_a(c.etab, c.gest, SEC, eng, &aed(jour(2026, 9, 1)), t(7, 9))
            .await,
    );
    // Engagement inconnu.
    assert!(ent
        .rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &aed(jour(2026, 9, 1)),
            t(7, 9)
        )
        .await
        .is_err());
    // PEC : tuteur et bilan de sortie ; le bilan ne concerne que le PEC.
    let a2 = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let pec = engagement(
        &ent,
        c.etab,
        a2,
        "contractuel",
        "organisme_gestion",
        jour(2026, 9, 1),
    )
    .await;
    let sp = ent
        .rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            pec,
            &DeclarerSuiviPublicBody {
                cadre: "pec".into(),
                tuteur_agent_id: Some(agent),
                credit_formation_heures: None,
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        sp.cap_legal_le, None,
        "le cap de six ans ne vaut que pour AED et AESH"
    );
    ent.rh_maj_suivi_public_a(
        c.etab,
        c.gest,
        SEC,
        sp.id,
        &MajSuiviPublicBody {
            bilan_sortie_le: Some(jour(2027, 6, 30)),
            ..Default::default()
        },
        t(7, 10),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_maj_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &MajSuiviPublicBody {
                bilan_sortie_le: Some(jour(2027, 6, 30)),
                ..Default::default()
            },
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_maj_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            sp.id,
            &MajSuiviPublicBody {
                cdi_propose_le: Some(jour(2027, 6, 30)),
                ..Default::default()
            },
            t(7, 10),
        )
        .await,
    );
    // PV d'installation : objet et date ensemble.
    invalide(
        ent.rh_maj_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &MajSuiviPublicBody {
                pv_installation_le: Some(jour(2026, 9, 2)),
                ..Default::default()
            },
            t(7, 10),
        )
        .await,
    );
    let m = ent
        .rh_maj_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &MajSuiviPublicBody {
                pv_installation_objet_id: Some(Uuid::new_v4()),
                pv_installation_le: Some(jour(2026, 9, 2)),
                ..Default::default()
            },
            t(7, 10),
        )
        .await
        .unwrap();
    assert_eq!(m.pv_installation_le, Some(jour(2026, 9, 2)));
    // Lecture : gestion ou lecteur de dossier ; un compte sans droit est refusé.
    interdit(
        ent.rh_suivis_publics_a(c.etab, cast.prof.user_id, "enseignant", None)
            .await,
    );
    assert_eq!(
        ent.rh_suivis_publics_a(c.etab, c.gest, SEC, None)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        ent.rh_suivis_publics_a(c.etab, c.gest, SEC, Some("pec"))
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn cap_des_six_ans() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.public.gerer"]).await;
    let a1 = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let a2 = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let e1 = engagement(&ent, c.etab, a1, "aed", "etat", jour(2021, 9, 1)).await;
    let e2 = engagement(&ent, c.etab, a2, "aesh", "etat", jour(2024, 9, 1)).await;
    // AED recruté en 2021 : cap le 1er septembre 2027 ; AESH recruté en 2024 avec 2 ans antérieurs : cap vers septembre 2028.
    let s1 = ent
        .rh_declarer_suivi_public_a(c.etab, c.gest, SEC, e1, &aed(jour(2021, 9, 1)), t(7, 9))
        .await
        .unwrap();
    assert_eq!(s1.cap_legal_le, Some(jour(2027, 9, 1)));
    let s2 = ent
        .rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            e2,
            &DeclarerSuiviPublicBody {
                cadre: "aesh".into(),
                anciennete_anterieure_jours: 730,
                autorisation_ca_ref: None,
                autorisation_ca_le: None,
                ..aed(jour(2024, 9, 1))
            },
            t(7, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        s2.cap_legal_le,
        Some(jour(2030, 9, 1) - chrono::Duration::days(730))
    );
    // À 6 mois de l'échéance : seul l'AED est proche ; horizon borné.
    let proches = ent
        .rh_caps_proches_a(c.etab, c.gest, SEC, jour(2027, 3, 1), 200)
        .await
        .unwrap();
    assert_eq!(
        proches.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![s1.id]
    );
    invalide(
        ent.rh_caps_proches_a(c.etab, c.gest, SEC, jour(2027, 3, 1), 5000)
            .await,
    );
    // Une fois le CDI proposé, l'AED sort de la liste ; l'AESH n'y entre qu'avec un horizon plus long.
    ent.rh_maj_suivi_public_a(
        c.etab,
        c.gest,
        SEC,
        s1.id,
        &MajSuiviPublicBody {
            cdi_propose_le: Some(jour(2027, 3, 2)),
            ..Default::default()
        },
        t(7, 10),
    )
    .await
    .unwrap();
    assert!(ent
        .rh_caps_proches_a(c.etab, c.gest, SEC, jour(2027, 3, 1), 200)
        .await
        .unwrap()
        .is_empty());
    let lointain = ent
        .rh_caps_proches_a(c.etab, c.gest, SEC, jour(2027, 3, 1), 1000)
        .await
        .unwrap();
    assert_eq!(
        lointain.iter().map(|p| p.id).collect::<Vec<_>>(),
        vec![s2.id]
    );
    // Un engagement terminé n'est plus à surveiller.
    sqlx::query("UPDATE ent_agent_engagement SET au = '2026-01-01', motif_fin = 'fin_contrat' WHERE id = $1").bind(e2).execute(ent.pool_verif()).await.unwrap();
    assert!(ent
        .rh_caps_proches_a(c.etab, c.gest, SEC, jour(2027, 3, 1), 1000)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn aesh_par_eleve() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.public.gerer"]).await;
    let a = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let e = engagement(&ent, c.etab, a, "aesh", "etat", jour(2026, 9, 1)).await;
    let s = ent
        .rh_declarer_suivi_public_a(
            c.etab,
            c.gest,
            SEC,
            e,
            &DeclarerSuiviPublicBody {
                cadre: "aesh".into(),
                autorisation_ca_ref: None,
                autorisation_ca_le: None,
                ..aed(jour(2026, 9, 1))
            },
            t(7, 9),
        )
        .await
        .unwrap();
    let corps = |eleve: Uuid, du: NaiveDate, au: Option<NaiveDate>| AffecterAeshBody {
        eleve_id: eleve,
        du,
        au,
        heures_hebdo_minutes: 600,
    };
    let harry = cast.eleve_lea_id;
    ent.rh_affecter_aesh_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        &corps(harry, jour(2026, 9, 1), Some(jour(2026, 12, 20))),
        t(7, 9),
    )
    .await
    .unwrap();
    // Chevauchement pour le même élève : conflit ; période suivante : accepté ; élève inconnu : refus.
    en_conflit(
        ent.rh_affecter_aesh_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(harry, jour(2026, 12, 1), None),
            t(7, 9),
        )
        .await,
    );
    ent.rh_affecter_aesh_a(
        c.etab,
        c.gest,
        SEC,
        s.id,
        &corps(harry, jour(2026, 12, 21), None),
        t(7, 9),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_affecter_aesh_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(Uuid::new_v4(), jour(2026, 9, 1), None),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_affecter_aesh_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &AffecterAeshBody {
                heures_hebdo_minutes: 0,
                ..corps(harry, jour(2027, 1, 1), None)
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_affecter_aesh_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &corps(cast.eleve_tom_id, jour(2026, 9, 10), Some(jour(2026, 9, 1))),
            t(7, 9),
        )
        .await,
    );
    let l = ent
        .rh_aesh_eleves_a(c.etab, c.gest, SEC, s.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    // Seul un AESH accompagne des élèves.
    let a2 = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let e2 = engagement(&ent, c.etab, a2, "aed", "etat", jour(2026, 9, 1)).await;
    let sa = ent
        .rh_declarer_suivi_public_a(c.etab, c.gest, SEC, e2, &aed(jour(2026, 9, 1)), t(7, 9))
        .await
        .unwrap();
    invalide(
        ent.rh_affecter_aesh_a(
            c.etab,
            c.gest,
            SEC,
            sa.id,
            &corps(harry, jour(2026, 9, 1), None),
            t(7, 9),
        )
        .await,
    );
    // Aucune colonne médicale ni motif de notification (schéma).
    let colonnes: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns WHERE table_name IN ('ent_rh_aesh_eleve', 'ent_rh_contrat_public_suivi')",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    for col in &colonnes {
        assert!(
            ![
                "medic",
                "sante",
                "handicap",
                "mdph",
                "diagnost",
                "pathologie",
                "notification"
            ]
            .iter()
            .any(|m| col.contains(m)),
            "{col}"
        );
    }
}
