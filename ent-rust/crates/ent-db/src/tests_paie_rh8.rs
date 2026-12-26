//! Socle 49 (paie), lot RH8 : entretiens professionnels et formation (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | échéances de parcours et de bilan ; retour d'absence longue sans lire la nature | `echeances_et_retour_d_absence` |
//! | compte rendu en deux parties, jamais signable seul, parties signées figées, lecture du salarié | `compte_rendu_en_deux_parties` |
//! | demande, décision ★ motivée, jamais sa propre demande, plan, historique, droits | `formation_de_la_demande_a_l_attestation` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

const PROF: &str = "prof";

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// Un salarié en CDI depuis 2018 (ancienneté connue), ses droits de gestion donnés à la gestionnaire.
async fn monde(ent: &crate::service::PgEnt, cast: &crate::seed::LaboCast) -> (Cadre, SalarieDto) {
    let c = cadre(ent, cast).await;
    droits_contrat(ent, cast).await;
    donner(
        ent,
        c.etab,
        c.gest,
        &["rh.entretiens.gerer", "rh.formation.gerer"],
    )
    .await;
    let agent = agent_de(ent, c.etab, cast.prof.user_id).await;
    let s = salarie(ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(2018, 9, 1)), t(7, 9))
        .await
        .unwrap();
    let sig = SignerBody {
        signe_salarie_le: jour(2018, 8, 28),
        signe_employeur_le: jour(2018, 8, 29),
    };
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &sig,
        t(7, 10),
        jour(2026, 12, 7),
    )
    .await
    .unwrap();
    (c, s)
}

#[tokio::test]
async fn echeances_et_retour_d_absence() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = monde(&ent, &cast).await;
    let au = jour(2026, 12, 12);
    interdit(
        ent.rh_echeances_entretiens_a(c.etab, cast.prof.user_id, PROF, au, 0)
            .await,
    );
    invalide(
        ent.rh_echeances_entretiens_a(c.etab, c.gest, SEC, au, 5000)
            .await,
    );
    // Ancienneté 2018 : l'entretien de parcours (2019) et le bilan à 8 ans (2026-09-01) sont dus.
    let e = ent
        .rh_echeances_entretiens_a(c.etab, c.gest, SEC, au, 0)
        .await
        .unwrap();
    let siens: Vec<_> = e.iter().filter(|x| x.salarie_id == s.id).collect();
    assert!(siens
        .iter()
        .any(|x| x.type_entretien == "parcours" && x.en_retard));
    assert!(siens.iter().any(|x| x.type_entretien == "bilan_8_ans"
        && x.echeance_le == jour(2026, 9, 1)
        && x.en_retard));
    // Retour d'absence longue : deux absences, l'une de 274 jours finie le 1er décembre, l'autre courte ; seule la durée compte.
    let agent = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let s2 = salarie(&ent, &c, agent).await;
    let eng = crate::tests_paie_rh23::engagement(
        &ent,
        c.etab,
        agent,
        "contractuel",
        "organisme_gestion",
        jour(2026, 1, 5),
    )
    .await;
    for (d, f) in [
        ("2026-03-02 08:00+00", "2026-12-01 08:00+00"),
        ("2026-12-02 08:00+00", "2026-12-04 17:00+00"),
    ] {
        sqlx::query(
            "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, engagement_id, nature_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
             VALUES (gen_random_uuid(), $1, $2, $3, (SELECT id FROM ent_absp_nature WHERE code = 'maladie' AND etablissement_id IS NULL), 'rh', 'validee', $4::timestamptz, $5::timestamptz, $6, 'agent')",
        )
        .bind(c.etab)
        .bind(agent)
        .bind(eng)
        .bind(d)
        .bind(f)
        .bind(cast.cpe.user_id)
        .execute(ent.pool_verif())
        .await
        .expect("absence de test");
    }
    let e = ent
        .rh_echeances_entretiens_a(c.etab, c.gest, SEC, au, 60)
        .await
        .unwrap();
    let retours: Vec<_> = e
        .iter()
        .filter(|x| x.salarie_id == s2.id && x.type_entretien == "retour_absence")
        .collect();
    assert_eq!(
        retours.len(),
        1,
        "seule l'absence d'au moins 180 jours ouvre un entretien de retour"
    );
    assert_eq!(retours[0].echeance_le, jour(2026, 12, 31));
    assert!(!retours[0].en_retard);
    // Une fois planifié (avec la reprise), il ne ressort plus.
    invalide(
        ent.rh_planifier_entretien_a(
            c.etab,
            c.gest,
            SEC,
            s2.id,
            &PlanifierEntretienBody {
                type_entretien: "retour_absence".into(),
                prevu_le: jour(2026, 12, 20),
                reprise_le: None,
            },
            t(7, 9),
        )
        .await,
    );
    ent.rh_planifier_entretien_a(
        c.etab,
        c.gest,
        SEC,
        s2.id,
        &PlanifierEntretienBody {
            type_entretien: "retour_absence".into(),
            prevu_le: jour(2026, 12, 20),
            reprise_le: Some(jour(2026, 12, 1)),
        },
        t(7, 9),
    )
    .await
    .unwrap();
    let e = ent
        .rh_echeances_entretiens_a(c.etab, c.gest, SEC, au, 60)
        .await
        .unwrap();
    assert!(!e
        .iter()
        .any(|x| x.salarie_id == s2.id && x.type_entretien == "retour_absence"));
}

#[tokio::test]
async fn compte_rendu_en_deux_parties() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = monde(&ent, &cast).await;
    let prof = cast.prof.user_id;
    let plan = PlanifierEntretienBody {
        type_entretien: "parcours".into(),
        prevu_le: jour(2026, 12, 15),
        reprise_le: None,
    };
    interdit(
        ent.rh_planifier_entretien_a(c.etab, prof, PROF, s.id, &plan, t(7, 9))
            .await,
    );
    invalide(
        ent.rh_planifier_entretien_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &PlanifierEntretienBody {
                type_entretien: "autre".into(),
                ..plan.clone()
            },
            t(7, 9),
        )
        .await,
    );
    let e = ent
        .rh_planifier_entretien_a(c.etab, c.gest, SEC, s.id, &plan, t(7, 9))
        .await
        .unwrap();
    en_conflit(
        ent.rh_planifier_entretien_a(c.etab, c.gest, SEC, s.id, &plan, t(7, 9))
            .await,
    );
    let partie = |p: &str, txt: &str| EcrirePartieBody {
        partie: p.into(),
        texte: txt.into(),
    };
    // Chacun écrit sa partie, et seulement la sienne.
    interdit(
        ent.rh_ecrire_partie_entretien_a(
            c.etab,
            prof,
            PROF,
            e.id,
            &partie("employeur", "Faux"),
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.rh_ecrire_partie_entretien_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &partie("salarie", "Faux"),
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.rh_ecrire_partie_entretien_a(
            c.etab,
            cast.cpe.user_id,
            "cpe",
            e.id,
            &partie("salarie", "Faux"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_ecrire_partie_entretien_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &partie("employeur", "   "),
            t(7, 9),
        )
        .await,
    );
    ent.rh_ecrire_partie_entretien_a(
        c.etab,
        c.gest,
        SEC,
        e.id,
        &partie("employeur", "Objectifs tenus, formation conseillée."),
        t(7, 9),
    )
    .await
    .unwrap();
    let vu = ent
        .rh_ecrire_partie_entretien_a(
            c.etab,
            prof,
            PROF,
            e.id,
            &partie("salarie", "Je souhaite une formation."),
            t(7, 10),
        )
        .await
        .unwrap();
    assert_eq!(
        vu.parties.len(),
        1,
        "le salarié ne voit pas la partie de l'employeur avant sa signature"
    );
    // Jamais signable avant l'entretien, ni sans texte.
    en_conflit(
        ent.rh_signer_partie_entretien_a(c.etab, c.gest, SEC, e.id, "employeur", t(7, 11))
            .await,
    );
    ent.rh_tenir_entretien_a(c.etab, c.gest, SEC, e.id, jour(2026, 12, 10), t(7, 11))
        .await
        .unwrap();
    // Le salarié ne signe pas pour l'employeur, ni l'inverse.
    interdit(
        ent.rh_signer_partie_entretien_a(c.etab, prof, PROF, e.id, "employeur", t(7, 11))
            .await,
    );
    interdit(
        ent.rh_signer_partie_entretien_a(c.etab, c.gest, SEC, e.id, "salarie", t(7, 11))
            .await,
    );
    let apres = ent
        .rh_signer_partie_entretien_a(c.etab, c.gest, SEC, e.id, "employeur", t(7, 12))
        .await
        .unwrap();
    assert_eq!(
        apres.etat, "tenu",
        "une seule signature ne clôt pas l'entretien"
    );
    // Partie signée : figée.
    en_conflit(
        ent.rh_ecrire_partie_entretien_a(
            c.etab,
            c.gest,
            SEC,
            e.id,
            &partie("employeur", "Réécriture"),
            t(7, 12),
        )
        .await,
    );
    // Désormais le salarié lit la partie de l'employeur ; un tiers ne lit rien.
    let vu = ent.rh_entretien_a(c.etab, prof, PROF, e.id).await.unwrap();
    assert_eq!(vu.parties.len(), 2);
    interdit(
        ent.rh_entretien_a(c.etab, cast.cpe.user_id, "cpe", e.id)
            .await,
    );
    interdit(
        ent.rh_entretiens_du_salarie_a(c.etab, cast.cpe.user_id, "cpe", s.id)
            .await,
    );
    let clos = ent
        .rh_signer_partie_entretien_a(c.etab, prof, PROF, e.id, "salarie", t(7, 13))
        .await
        .unwrap();
    assert_eq!(clos.etat, "clos");
    en_conflit(
        ent.rh_annuler_entretien_a(c.etab, c.gest, SEC, e.id, t(7, 14))
            .await,
    );
    assert_eq!(
        ent.rh_entretiens_du_salarie_a(c.etab, prof, PROF, s.id)
            .await
            .unwrap()
            .len(),
        1
    );
    // Le parcours tenu repousse la prochaine échéance de quatre ans.
    let e = ent
        .rh_echeances_entretiens_a(c.etab, c.gest, SEC, jour(2026, 12, 12), 0)
        .await
        .unwrap();
    assert!(!e
        .iter()
        .any(|x| x.salarie_id == s.id && x.type_entretien == "parcours"));
}

fn demande(annee: i32) -> DemanderFormationBody {
    DemanderFormationBody {
        intitule: "Sauveteur secouriste du travail".into(),
        organisme: Some("Croix-Rouge".into()),
        heures: 14,
        cout_centimes: 25_000,
        souhaitee_du: None,
        annee_plan: annee,
        entretien_id: None,
    }
}

#[tokio::test]
async fn formation_de_la_demande_a_l_attestation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = monde(&ent, &cast).await;
    let prof = cast.prof.user_id;
    let autre = cast.cpe.user_id;
    invalide(
        ent.rh_demander_formation_a(
            c.etab,
            prof,
            PROF,
            s.id,
            &DemanderFormationBody {
                heures: 0,
                ..demande(2027)
            },
            t(7, 9),
        )
        .await,
    );
    interdit(
        ent.rh_demander_formation_a(c.etab, autre, "cpe", s.id, &demande(2027), t(7, 9))
            .await,
    );
    let f = ent
        .rh_demander_formation_a(c.etab, prof, PROF, s.id, &demande(2027), t(7, 9))
        .await
        .unwrap();
    assert_eq!(
        (f.etat.as_str(), f.origine.as_str()),
        ("demandee", "salarie")
    );
    // Décision ★ : droit requis, refus motivé, acceptation sans motif.
    interdit(
        ent.rh_decider_formation_a(
            c.etab,
            prof,
            PROF,
            f.id,
            &DeciderFormationBody {
                accepter: true,
                motif_refus: None,
            },
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_decider_formation_a(
            c.etab,
            c.gest,
            SEC,
            f.id,
            &DeciderFormationBody {
                accepter: false,
                motif_refus: None,
            },
            t(7, 10),
        )
        .await,
    );
    invalide(
        ent.rh_decider_formation_a(
            c.etab,
            c.gest,
            SEC,
            f.id,
            &DeciderFormationBody {
                accepter: true,
                motif_refus: Some("non".into()),
            },
            t(7, 10),
        )
        .await,
    );
    // Jamais sa propre demande.
    donner(&ent, c.etab, prof, &["rh.formation.gerer"]).await;
    invalide(
        ent.rh_decider_formation_a(
            c.etab,
            prof,
            PROF,
            f.id,
            &DeciderFormationBody {
                accepter: true,
                motif_refus: None,
            },
            t(7, 10),
        )
        .await,
    );
    let f = ent
        .rh_decider_formation_a(
            c.etab,
            c.gest,
            SEC,
            f.id,
            &DeciderFormationBody {
                accepter: true,
                motif_refus: None,
            },
            t(7, 10),
        )
        .await
        .unwrap();
    assert_eq!(f.etat, "acceptee");
    en_conflit(
        ent.rh_decider_formation_a(
            c.etab,
            c.gest,
            SEC,
            f.id,
            &DeciderFormationBody {
                accepter: true,
                motif_refus: None,
            },
            t(7, 10),
        )
        .await,
    );
    // L'attestation suit l'inscription.
    en_conflit(
        ent.rh_attester_formation_a(c.etab, c.gest, SEC, f.id, jour(2027, 3, 3), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_inscrire_formation_a(
            c.etab,
            c.gest,
            SEC,
            f.id,
            &InscrireFormationBody {
                du: jour(2027, 3, 2),
                au: jour(2027, 3, 1),
            },
            t(7, 11),
        )
        .await,
    );
    ent.rh_inscrire_formation_a(
        c.etab,
        c.gest,
        SEC,
        f.id,
        &InscrireFormationBody {
            du: jour(2027, 3, 2),
            au: jour(2027, 3, 3),
        },
        t(7, 11),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_opco_formation_a(
            c.etab,
            c.gest,
            SEC,
            f.id,
            &OpcoFormationBody {
                opco_etat: "peut-etre".into(),
            },
            t(7, 11),
        )
        .await,
    );
    ent.rh_opco_formation_a(
        c.etab,
        c.gest,
        SEC,
        f.id,
        &OpcoFormationBody {
            opco_etat: "accordee".into(),
        },
        t(7, 11),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_attester_formation_a(c.etab, c.gest, SEC, f.id, jour(2027, 3, 1), t(7, 12))
            .await,
    );
    let f = ent
        .rh_attester_formation_a(c.etab, c.gest, SEC, f.id, jour(2027, 3, 3), t(7, 12))
        .await
        .unwrap();
    assert_eq!(
        (f.etat.as_str(), f.opco_etat.as_str()),
        ("realisee", "accordee")
    );
    // Une demande refusée ne compte pas dans le plan ; une demande non décidée s'annule par le salarié.
    let g = ent
        .rh_demander_formation_a(c.etab, c.gest, SEC, s.id, &demande(2027), t(7, 13))
        .await
        .unwrap();
    assert_eq!(g.origine, "responsable");
    ent.rh_decider_formation_a(
        c.etab,
        c.gest,
        SEC,
        g.id,
        &DeciderFormationBody {
            accepter: false,
            motif_refus: Some("budget épuisé".into()),
        },
        t(7, 13),
    )
    .await
    .unwrap();
    let h = ent
        .rh_demander_formation_a(c.etab, prof, PROF, s.id, &demande(2027), t(7, 14))
        .await
        .unwrap();
    ent.rh_annuler_formation_a(c.etab, prof, PROF, h.id, t(7, 14))
        .await
        .unwrap();
    en_conflit(
        ent.rh_annuler_formation_a(c.etab, prof, PROF, f.id, t(7, 14))
            .await,
    );
    let plan = ent
        .rh_plan_formation_a(c.etab, c.gest, SEC, 2027)
        .await
        .unwrap();
    assert_eq!(plan.demandes.len(), 3);
    assert_eq!(
        (plan.budget_accepte_centimes, plan.heures_acceptees),
        (25_000, 14)
    );
    interdit(ent.rh_plan_formation_a(c.etab, autre, "cpe", 2027).await);
    // Historique : le sien, pas celui d'un autre.
    assert_eq!(
        ent.rh_historique_formation_a(c.etab, prof, PROF, s.id)
            .await
            .unwrap()
            .len(),
        3
    );
    interdit(
        ent.rh_historique_formation_a(c.etab, autre, "cpe", s.id)
            .await,
    );
    assert!(ent
        .rh_historique_formation_a(c.etab, c.gest, SEC, Uuid::new_v4())
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn reglages_listes_et_mon_suivi() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (c, s) = monde(&ent, &cast).await;
    let prof = cast.prof.user_id;
    let defaut = ReglagesSuiviDto::default();
    assert_eq!(
        ent.rh_reglages_suivi_a(c.etab, c.gest, SEC).await.unwrap(),
        defaut
    );
    let nouveau = ReglagesSuiviDto {
        parcours_mois: 24,
        demande_par_salarie: false,
        ..defaut.clone()
    };
    interdit(
        ent.rh_fixer_reglages_suivi_a(c.etab, prof, PROF, &nouveau, t(7, 9))
            .await,
    );
    interdit(ent.rh_reglages_suivi_a(c.etab, prof, PROF).await);
    donner(&ent, c.etab, c.gest, &["rh.parametrer"]).await;
    invalide(
        ent.rh_fixer_reglages_suivi_a(
            c.etab,
            c.gest,
            SEC,
            &ReglagesSuiviDto {
                parcours_mois: 60,
                ..defaut
            },
            t(7, 9),
        )
        .await,
    );
    ent.rh_fixer_reglages_suivi_a(c.etab, c.gest, SEC, &nouveau, t(7, 9))
        .await
        .unwrap();
    // La demande par le salarié est fermée ; la direction peut toujours la saisir.
    invalide(
        ent.rh_demander_formation_a(c.etab, prof, PROF, s.id, &demande(2027), t(7, 9))
            .await,
    );
    ent.rh_demander_formation_a(c.etab, c.gest, SEC, s.id, &demande(2027), t(7, 9))
        .await
        .unwrap();
    let plan = PlanifierEntretienBody {
        type_entretien: "annuel".into(),
        prevu_le: jour(2026, 12, 15),
        reprise_le: None,
    };
    let e = ent
        .rh_planifier_entretien_a(c.etab, c.gest, SEC, s.id, &plan, t(7, 9))
        .await
        .unwrap();
    ent.rh_ecrire_partie_entretien_a(
        c.etab,
        c.gest,
        SEC,
        e.id,
        &EcrirePartieBody {
            partie: "employeur".into(),
            texte: "Brouillon".into(),
        },
        t(7, 9),
    )
    .await
    .unwrap();
    let moi = ent.rh_mon_suivi_a(c.etab, prof).await.unwrap();
    assert_eq!(moi.salaries, vec![s.id]);
    assert_eq!(
        (
            moi.entretiens.len(),
            moi.formations.len(),
            moi.demande_ouverte
        ),
        (1, 1, false)
    );
    assert!(
        moi.entretiens[0].parties.is_empty(),
        "partie de l'employeur non signée masquée"
    );
    interdit(ent.rh_entretiens_a(c.etab, prof, PROF).await);
    interdit(ent.rh_suivi_salaries_a(c.etab, prof, PROF).await);
    assert_eq!(
        ent.rh_entretiens_a(c.etab, c.gest, SEC)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .rh_suivi_salaries_a(c.etab, c.gest, SEC)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == s.id));
}
