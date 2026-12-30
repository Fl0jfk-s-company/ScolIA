//! Socle 38 examens, lot EX10 : oraux, jurys, planning, tirage, notes versionnées et verrou, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex10::{
    CritereNote, NouveauJury, NouveauPassage, NouveauSujetOral, NouvelleNoteOral,
};
use crate::examens_ex2::{CiblePublic, NouvelleEpreuve, NouvelleSession};
use crate::service::{EntDbError, RefusMetier};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn note(n: f64) -> NouvelleNoteOral {
    NouvelleNoteOral {
        note: Some(n),
        criteres: vec![],
        appreciation: None,
        motif_correction: None,
    }
}

#[tokio::test]
async fn ex10_oraux_jurys_passages_notes_verrou() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, prof) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.prof.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let t0 = DateTime::<Utc>::from_naive_utc_and_offset(jour.and_hms_opt(8, 0, 0).unwrap(), Utc);
    let sid = ent
        .examens_session_creer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleSession {
                annee_id: None,
                nature: "interne".into(),
                gabarit_code: None,
                titre: format!("OR-{}", &Uuid::new_v4().simple().to_string()[..8]),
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
                libelle: "Oral blanc".into(),
                nature: "oral".into(),
                debut: t0,
                duree_minutes: 30,
                materiel: None,
                anonymat: None,
            },
        )
        .await
        .unwrap();
    for e in [lea, tom] {
        ent.examens_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            CiblePublic {
                niveau_id: None,
                classe_id: None,
                groupe_id: None,
                eleve_id: Some(e),
            },
        )
        .await
        .unwrap();
    }
    let cands = ent
        .examens_candidats_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    let c_lea = cands.iter().find(|c| c.eleve_id == lea).unwrap().id;
    let c_tom = cands.iter().find(|c| c.eleve_id == tom).unwrap().id;

    // Jurys : gestion seule, deux membres du personnel au moins.
    let jury = |l: &str, m: Vec<Uuid>| NouveauJury {
        libelle: l.into(),
        membres: m,
    };
    assert!(interdit(
        ent.examens_oral_jury_creer_for_actor(etab, prof, "prof", ep, jury("J", vec![prof, cpe]))
            .await
    ));
    assert!(refus(
        ent.examens_oral_jury_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            jury("J", vec![prof])
        )
        .await
    ));
    assert!(
        refus(
            ent.examens_oral_jury_creer_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                jury("J", vec![prof, par])
            )
            .await
        ),
        "un parent ne siège pas"
    );
    let j1 = ent
        .examens_oral_jury_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            jury("Jury 1", vec![prof, cpe]),
        )
        .await
        .unwrap();
    let j2 = ent
        .examens_oral_jury_creer_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            jury("Jury 2", vec![prof, adm]),
        )
        .await
        .unwrap();

    // Sujets et questions : la famille ne déclare pas à la place de l'élève ; un refus porte un motif.
    let sj = |t: &str| NouveauSujetOral {
        intitule: t.into(),
        groupe_ref: None,
    };
    assert!(interdit(
        ent.examens_oral_sujet_declarer_for_actor(etab, par, "parent", c_lea, sj("Le volcanisme"))
            .await
    ));
    let s1 = ent
        .examens_oral_sujet_declarer_for_actor(
            etab,
            adm,
            "administratif",
            c_lea,
            sj("Le volcanisme"),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_oral_sujet_declarer_for_actor(
                etab,
                adm,
                "administratif",
                c_lea,
                sj("Autre")
            )
            .await
        ),
        "un seul sujet actif"
    );
    assert!(refus(
        ent.examens_oral_sujet_decider_for_actor(etab, adm, "administratif", s1, false, None)
            .await
    ));
    ent.examens_oral_sujet_decider_for_actor(etab, adm, "administratif", s1, true, None)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_oral_sujet_decider_for_actor(etab, adm, "administratif", s1, true, None)
            .await
    ));
    assert!(interdit(
        ent.examens_oral_sujets_for_actor(etab, par, "parent", ep)
            .await
    ));
    for q in [
        "Pourquoi les volcans explosent-ils ?",
        "Qu'est-ce qu'une dorsale ?",
    ] {
        ent.examens_oral_question_deposer_for_actor(etab, adm, "administratif", c_lea, q.into())
            .await
            .unwrap();
    }
    assert!(interdit(
        ent.examens_oral_question_deposer_for_actor(etab, par, "parent", c_lea, "x".into())
            .await
    ));

    // Passages : pas de chevauchement (jury, candidat) ; jury de deux membres.
    let p = |c: Uuid, j: Uuid, d: i64, f: i64| NouveauPassage {
        candidat_id: c,
        jury_id: j,
        salle_epreuve_id: None,
        debut: t0 + Duration::minutes(d),
        fin: t0 + Duration::minutes(f),
    };
    assert!(interdit(
        ent.examens_oral_passage_planifier_for_actor(etab, par, "parent", ep, p(c_lea, j1, 0, 15))
            .await
    ));
    let pa = ent
        .examens_oral_passage_planifier_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            p(c_lea, j1, 0, 15),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_oral_passage_planifier_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                p(c_tom, j1, 10, 25)
            )
            .await
        ),
        "jury déjà pris"
    );
    assert!(
        conflit(
            ent.examens_oral_passage_planifier_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                p(c_lea, j2, 20, 35)
            )
            .await
        ),
        "un passage actif par candidat, deux jurys refusés"
    );
    assert!(
        conflit(
            ent.examens_oral_passage_planifier_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                p(c_tom, j1, 30, 20)
            )
            .await
        ) || refus(
            ent.examens_oral_passage_planifier_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                p(c_tom, j1, 30, 20)
            )
            .await
        )
    );
    let pt = ent
        .examens_oral_passage_planifier_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            p(c_tom, j1, 20, 35),
        )
        .await
        .unwrap();
    let plan = ent
        .examens_oral_planning_proposer_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            crate::examens_ex10::DemandePlanning {
                jury_id: j1,
                salle_epreuve_id: None,
                debut: t0 + Duration::minutes(60),
                duree_minutes: 15,
                pause_minutes: 5,
            },
            false,
        )
        .await
        .unwrap();
    assert!(
        plan.passages.is_empty(),
        "tous les candidats ont un passage"
    );

    // Tirage : un membre du jury ; une seule fois ; jamais la famille.
    assert!(interdit(
        ent.examens_oral_question_tirer_for_actor(etab, par, "parent", pa)
            .await
    ));
    let q = ent
        .examens_oral_question_tirer_for_actor(etab, prof, "prof", pa)
        .await
        .unwrap();
    assert!(q.contains('?'));
    assert!(
        conflit(
            ent.examens_oral_question_tirer_for_actor(etab, prof, "prof", pa)
                .await
        ),
        "sujet tiré non rejouable"
    );
    assert!(
        conflit(
            ent.examens_oral_question_tirer_for_actor(etab, prof, "prof", pt)
                .await
        ),
        "Tom n'a déposé aucune question"
    );

    // Notes : seulement après le passage, par un membre du jury ; la grille calcule ; versions ajoutées seulement.
    assert!(
        conflit(
            ent.examens_oral_note_saisir_for_actor(etab, prof, "prof", pa, note(12.0))
                .await
        ),
        "passage non tenu"
    );
    ent.examens_oral_passage_marquer_for_actor(etab, prof, "prof", pa, false)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_oral_passage_marquer_for_actor(etab, prof, "prof", pa, true)
            .await
    ));
    assert!(interdit(
        ent.examens_oral_note_saisir_for_actor(etab, par, "parent", pa, note(12.0))
            .await
    ));
    assert!(refus(
        ent.examens_oral_note_saisir_for_actor(etab, prof, "prof", pa, note(21.0))
            .await
    ));
    assert!(refus(
        ent.examens_oral_note_saisir_for_actor(
            etab,
            prof,
            "prof",
            pa,
            NouvelleNoteOral {
                note: None,
                criteres: vec![],
                appreciation: None,
                motif_correction: None
            }
        )
        .await
    ));
    let grille = vec![
        CritereNote {
            libelle: "Expression".into(),
            points: 6.0,
            maximum: 10.0,
        },
        CritereNote {
            libelle: "Contenu".into(),
            points: 12.0,
            maximum: 20.0,
        },
    ];
    assert_eq!(
        ent.examens_oral_note_saisir_for_actor(
            etab,
            prof,
            "prof",
            pa,
            NouvelleNoteOral {
                note: None,
                criteres: grille,
                appreciation: Some("Solide".into()),
                motif_correction: None
            }
        )
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        ent.examens_oral_note_saisir_for_actor(etab, cpe, "cpe", pa, note(13.5))
            .await
            .unwrap(),
        2,
        "autre membre du jury : nouvelle version"
    );
    let h = ent
        .examens_oral_notes_for_actor(etab, adm, "administratif", pa)
        .await
        .unwrap();
    assert!((h[0].note - 12.0).abs() < 1e-9 && (h[1].note - 13.5).abs() < 1e-9 && h.len() == 2);
    assert!(
        sqlx::query("UPDATE ent_exa_oral_note SET note = 20 WHERE passage_id = $1")
            .bind(pa)
            .execute(pool)
            .await
            .is_err(),
        "notes en ajout seul"
    );

    // Verrou : ensuite plus de saisie du jury ; la gestion corrige par version motivée.
    assert!(interdit(
        ent.examens_oral_verrouiller_for_actor(etab, prof, "prof", ep)
            .await
    ));
    assert_eq!(
        ent.examens_oral_verrouiller_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.examens_oral_verrouiller_for_actor(etab, adm, "administratif", ep)
            .await
            .unwrap(),
        0
    );
    assert!(
        conflit(
            ent.examens_oral_note_saisir_for_actor(etab, prof, "prof", pa, note(18.0))
                .await
        ),
        "note modifiée après verrou refusée"
    );
    assert!(
        refus(
            ent.examens_oral_note_saisir_for_actor(etab, adm, "administratif", pa, note(14.0))
                .await
        ),
        "correction sans motif"
    );
    let corr = NouvelleNoteOral {
        motif_correction: Some("Erreur de report".into()),
        ..note(14.0)
    };
    assert_eq!(
        ent.examens_oral_note_saisir_for_actor(etab, adm, "administratif", pa, corr)
            .await
            .unwrap(),
        3
    );
    assert!(
        sqlx::query(
            "UPDATE ent_exa_oral_passage SET debut = debut + interval '1 hour' WHERE id = $1"
        )
        .bind(pa)
        .execute(pool)
        .await
        .is_err(),
        "passage verrouillé"
    );

    // Absence et rattrapage.
    ent.examens_oral_passage_marquer_for_actor(etab, cpe, "cpe", pt, true)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_oral_rattrapage_for_actor(
            etab,
            adm,
            "administratif",
            pa,
            j1,
            None,
            t0 + Duration::hours(3),
            t0 + Duration::hours(3) + Duration::minutes(15)
        )
        .await
    ));
    let pr = ent
        .examens_oral_rattrapage_for_actor(
            etab,
            adm,
            "administratif",
            pt,
            j2,
            None,
            t0 + Duration::hours(3),
            t0 + Duration::hours(3) + Duration::minutes(15),
        )
        .await
        .unwrap();
    let liste = ent
        .examens_oral_passages_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert!(
        liste
            .iter()
            .any(|x| x.id == pr && x.rattrape_de == Some(pt))
            && liste.iter().any(|x| x.id == pt && x.etat == "absent")
    );
    assert!(interdit(
        ent.examens_oral_passages_for_actor(etab, par, "parent", ep)
            .await
    ));
    // La famille voit le créneau et le jury, jamais la note ni la question tirée.
    let mes = ent
        .examens_oral_mes_passages_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert!(mes
        .iter()
        .any(|m| m.candidat_id == c_lea && m.jury == "Jury 1"));
    assert!(interdit(
        ent.examens_oral_mes_passages_for_actor(etab, prof, "prof")
            .await
    ));
}
