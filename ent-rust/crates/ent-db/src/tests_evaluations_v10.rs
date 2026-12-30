//! Socle 21, lot V10 « pilotage et statistiques » : tests sur base (feature `labo`).
//! Aucune horloge réelle : jour fixe 2031-10-20 (monde V1 : année 2031-2032), dates d'évaluation fixes.

use super::*;
use crate::tests_evaluations::labo;
use crate::tests_evaluations_v1::{
    affecter, creer_eleve, d, dt, evaluation, exec, monde_v1, note, statut, t, u, DIR, PROF, W,
};
use chrono::NaiveDate;
use domain_eleve::evaluation_moteur::{Comptage, StatutCalcul};
use ent_types::evaluations_v10::*;
use uuid::Uuid;

fn jour() -> NaiveDate {
    d(2031, 10, 20)
}

async fn ecrire(ent: &PgEnt, w: &W, prof: Uuid, ev: Uuid, eleve: Uuid, valeur_m: i64) {
    ent.eva_v1_ecrire_resultat_for_actor(w.etab, prof, PROF, &note(ev, eleve, valeur_m))
        .await
        .unwrap();
}

async fn eval20(ent: &PgEnt, w: &W, cours: Uuid, date: NaiveDate, titre: &str) -> Uuid {
    evaluation(
        ent,
        w,
        cours,
        date,
        titre,
        20.0,
        1.0,
        Comptage::Normal,
        false,
    )
    .await
}

/// Le second professeur du labo (celui du cours de français de la classe A).
fn autre_prof(cast: &crate::seed::LaboCast) -> Uuid {
    cast.profs
        .iter()
        .map(|p| p.user_id)
        .find(|x| *x != cast.prof.user_id)
        .expect("second professeur")
}

/// Un cours de maths pour la classe D, tenu par `prof`.
async fn cours_maths_d(ent: &PgEnt, w: &W, prof: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    exec(
        ent,
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle, classe_id)
         VALUES ($1, $2, $3, $4, $5, '', $6)",
        vec![u(id), u(w.etab), u(w.annee), u(prof), u(w.maths), u(w.classe_d)],
    )
    .await;
    sqlx::query_scalar(
        "SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn consultations(ent: &PgEnt, w: &W, acteur: Uuid, vue: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM eva_consultation_pilotage WHERE etablissement_id = $1 AND acteur_id = $2 AND vue = $3")
        .bind(w.etab)
        .bind(acteur)
        .bind(vue)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn v10_evaluation_commune_regles_de_rattachement_et_comparaison_r_v44() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let autre = autre_prof(&cast);
    let cours_d = cours_maths_d(&ent, &w, autre).await;
    let jour_examen = d(2031, 10, 14);
    let ex_a = eval20(&ent, &w, w.cours_maths, jour_examen, "Examen commun A").await;
    let ex_d = eval20(&ent, &w, cours_d, jour_examen, "Examen commun D").await;
    let mauvaise_date = eval20(&ent, &w, cours_d, d(2031, 10, 15), "Autre jour").await;
    let sur_dix = evaluation(
        &ent,
        &w,
        cours_d,
        jour_examen,
        "Sur 10",
        10.0,
        1.0,
        Comptage::Normal,
        false,
    )
    .await;
    let doublon = eval20(
        &ent,
        &w,
        w.cours_maths,
        jour_examen,
        "Deuxième du même cours",
    )
    .await;
    let notes_a = [8_000, 12_000, 16_000];
    for (e, v) in w.eleves_a.iter().zip(notes_a) {
        ecrire(&ent, &w, w.prof, ex_a, *e, v).await;
    }
    ecrire(&ent, &w, autre, ex_d, w.eleves_d[0], 10_000).await;
    ent.eva_v1_ecrire_resultat_for_actor(
        w.etab,
        autre,
        PROF,
        &statut(ex_d, w.eleves_d[1], StatutCalcul::Absent),
    )
    .await
    .unwrap();

    // Un professeur ne crée pas d'évaluation commune.
    let corps = CreerCommuneBody {
        libelle: "Examen commun de maths".into(),
        date_eval: jour_examen,
        bareme_m: 20_000,
        examen_blanc: true,
        evaluations: vec![ex_a, ex_d],
    };
    assert!(matches!(
        ent.eva_v10_creer_commune_for_actor(w.etab, w.prof, PROF, &corps)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Date, barème, une par cours : refusés, tout ou rien.
    for mauvais in [mauvaise_date, sur_dix, doublon] {
        let r = ent
            .eva_v10_creer_commune_for_actor(
                w.etab,
                w.direction,
                DIR,
                &CreerCommuneBody {
                    evaluations: vec![ex_a, mauvais],
                    ..corps.clone()
                },
            )
            .await;
        assert!(r.is_err(), "{mauvais} devait être refusée");
    }
    let rattachees: i64 = sqlx::query_scalar("SELECT count(*) FROM eva_evaluation WHERE etablissement_id = $1 AND id = ANY($2) AND commune_id IS NOT NULL")
        .bind(w.etab)
        .bind(vec![ex_a, ex_d, mauvaise_date, sur_dix, doublon])
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(rattachees, 0, "un refus n'a rien rattaché");

    let c = ent
        .eva_v10_creer_commune_for_actor(w.etab, w.direction, DIR, &corps)
        .await
        .unwrap();
    assert_eq!(c.evaluations.len(), 2);
    assert!(c.examen_blanc);
    // Une évaluation d'une commune ne passe pas dans une autre.
    let autre_commune = ent
        .eva_v10_creer_commune_for_actor(
            w.etab,
            w.direction,
            DIR,
            &CreerCommuneBody {
                libelle: "Autre".into(),
                evaluations: vec![],
                examen_blanc: false,
                ..corps.clone()
            },
        )
        .await
        .unwrap();
    assert!(ent
        .eva_v10_rattacher_for_actor(
            w.etab,
            w.direction,
            DIR,
            autre_commune.id,
            &EvaluationsBody {
                evaluations: vec![ex_a]
            }
        )
        .await
        .is_err());

    // Direction : tous les groupes, l'ensemble ; rangés par libellé.
    let vue = ent
        .eva_v10_comparer_commune_for_actor(w.etab, w.direction, DIR, jour(), c.id)
        .await
        .unwrap();
    assert_eq!(vue.vue, "direction");
    assert_eq!(vue.groupes.len(), 2);
    let ensemble = vue.ensemble.unwrap();
    assert_eq!(ensemble.effectif, 4, "l'absent ne compte pas");
    assert_eq!(ensemble.moyenne_m, 11_500);
    let g_d = vue
        .groupes
        .iter()
        .find(|g| g.evaluation_id == ex_d)
        .unwrap();
    assert_eq!(g_d.non_comptes, 1);
    assert_eq!(g_d.stats.unwrap().moyenne_m, 10_000);
    assert!(vue.autres_groupes.is_none());

    // Professeur concerné : son groupe, et les autres sans détail ; sous le seuil, pas même la moyenne.
    let vue_p = ent
        .eva_v10_comparer_commune_for_actor(w.etab, w.prof, PROF, jour(), c.id)
        .await
        .unwrap();
    assert_eq!(vue_p.vue, "professeur");
    assert!(vue_p.ensemble.is_none());
    assert_eq!(vue_p.groupes.len(), 1);
    assert_eq!(vue_p.groupes[0].evaluation_id, ex_a);
    assert_eq!(vue_p.groupes[0].stats.unwrap().moyenne_m, 12_000);
    let autres = vue_p.autres_groupes.unwrap();
    // C2 : l'évaluation du collègue n'est pas publiée, elle n'entre pas dans « autres ».
    assert_eq!(
        (autres.groupes, autres.effectif, autres.moyenne_m),
        (0, None, None)
    );
    // Les deux lectures sont journalisées.
    assert_eq!(consultations(&ent, &w, w.direction, "commune").await, 1);
    assert_eq!(consultations(&ent, &w, w.prof, "commune").await, 1);

    // Un professeur sans groupe dans la commune ne la voit pas ; la liste du professeur ne la montre qu'à lui.
    let prof_fr = sqlx::query_scalar::<_, Uuid>(
        "SELECT prof_user_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND cours_id = $2",
    )
    .bind(w.etab)
    .bind(w.cours_fr)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(prof_fr, autre);
    let liste = ent
        .eva_v10_communes_for_actor(w.etab, w.prof, PROF, jour())
        .await
        .unwrap();
    let vue_liste = liste
        .iter()
        .find(|x| x.id == c.id)
        .expect("commune visible du professeur concerné");
    assert_eq!(
        vue_liste.evaluations.iter().filter(|e| e.mon_cours).count(),
        1
    );
    assert!(
        liste.iter().all(|x| x.id != autre_commune.id),
        "commune sans son groupe : absente"
    );

    // Détacher : l'évaluation redevient ordinaire.
    let apres = ent
        .eva_v10_detacher_for_actor(
            w.etab,
            w.direction,
            DIR,
            c.id,
            &EvaluationsBody {
                evaluations: vec![ex_d],
            },
        )
        .await
        .unwrap();
    assert_eq!(apres.evaluations.len(), 1);
    assert!(ent
        .eva_v10_detacher_for_actor(
            w.etab,
            w.direction,
            DIR,
            c.id,
            &EvaluationsBody {
                evaluations: vec![ex_d]
            }
        )
        .await
        .is_err());
    // Le journal ne se réécrit pas.
    assert!(
        sqlx::query("DELETE FROM eva_consultation_pilotage WHERE etablissement_id = $1")
            .bind(w.etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn v10_ecarts_entre_examen_blanc_et_controle_continu() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let examen = eval20(&ent, &w, w.cours_maths, d(2031, 10, 14), "Bac blanc").await;
    let cc1 = eval20(&ent, &w, w.cours_maths, d(2031, 9, 20), "DS 1").await;
    let cc2 = eval20(&ent, &w, w.cours_maths, d(2031, 10, 5), "DS 2").await;
    let [a, b, c] = [w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]];
    // a : examen 10, contrôle continu 14 ; b : examen 12, contrôle continu 12 ; c : examen seul (pas comparé).
    for (e, v) in [(a, 10_000), (b, 12_000), (c, 18_000)] {
        ecrire(&ent, &w, w.prof, examen, e, v).await;
    }
    for (ev, e, v) in [(cc1, a, 12_000), (cc2, a, 16_000), (cc1, b, 12_000)] {
        ecrire(&ent, &w, w.prof, ev, e, v).await;
    }
    let pas_blanc = ent
        .eva_v10_creer_commune_for_actor(
            w.etab,
            w.direction,
            DIR,
            &CreerCommuneBody {
                libelle: "Commune ordinaire".into(),
                date_eval: d(2031, 10, 14),
                bareme_m: 20_000,
                examen_blanc: false,
                evaluations: vec![],
            },
        )
        .await
        .unwrap();
    assert!(ent
        .eva_v10_ecarts_examen_for_actor(w.etab, w.direction, DIR, pas_blanc.id)
        .await
        .is_err());
    let blanc = ent
        .eva_v10_creer_commune_for_actor(
            w.etab,
            w.direction,
            DIR,
            &CreerCommuneBody {
                libelle: "Bac blanc".into(),
                date_eval: d(2031, 10, 14),
                bareme_m: 20_000,
                examen_blanc: true,
                evaluations: vec![examen],
            },
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.eva_v10_ecarts_examen_for_actor(w.etab, w.prof, PROF, blanc.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let e = ent
        .eva_v10_ecarts_examen_for_actor(w.etab, w.direction, DIR, blanc.id)
        .await
        .unwrap();
    assert_eq!(e.groupes.len(), 1);
    let g = &e.groupes[0];
    assert_eq!(
        g.effectif, 2,
        "l'élève sans contrôle continu n'est pas comparé"
    );
    assert_eq!(g.moyenne_examen_m, Some(11_000));
    assert_eq!(g.moyenne_controle_continu_m, Some(13_000));
    assert_eq!(g.ecart_m, Some(-2_000));
    assert_eq!(e.ensemble.ecart_m, Some(-2_000));
    assert_eq!(
        consultations(&ent, &w, w.direction, "ecarts_examen").await,
        1
    );
}

#[tokio::test]
async fn v10_statistiques_de_periode_natures_harmonisation_et_droits() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let autre = autre_prof(&cast);
    let cours_d = cours_maths_d(&ent, &w, autre).await;
    // Niveau commun aux classes A et D.
    let niveau = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Seconde')",
        vec![u(niveau), u(w.etab), t(&format!("2NDE{}", &niveau.simple().to_string()[..6]))],
    )
    .await;
    exec(
        &ent,
        "UPDATE ent_classe SET niveau_id = $1 WHERE etablissement_id = $2 AND id = ANY(ARRAY[$3, $4]::uuid[])",
        vec![u(niveau), u(w.etab), u(w.classe_a), u(w.classe_d)],
    )
    .await;
    let nature = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO eva_nature (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Devoir surveillé')",
        vec![u(nature), u(w.etab), t(&format!("ds_{}", &nature.simple().to_string()[..6]))],
    )
    .await;
    let m_a = eval20(&ent, &w, w.cours_maths, d(2031, 10, 6), "DS maths A").await;
    exec(
        &ent,
        "UPDATE eva_evaluation SET nature_id = $1 WHERE id = $2",
        vec![u(nature), u(m_a)],
    )
    .await;
    let f_a = eval20(&ent, &w, w.cours_fr, d(2031, 10, 7), "Rédaction").await;
    let m_d = eval20(&ent, &w, cours_d, d(2031, 10, 8), "DS maths D").await;
    // Hors période (T2) : ne compte pas pour T1.
    let hors = eval20(&ent, &w, w.cours_maths, d(2032, 1, 10), "DS de janvier").await;
    for (e, v) in w.eleves_a.iter().zip([10_000, 12_000, 14_000]) {
        ecrire(&ent, &w, w.prof, m_a, *e, v).await;
        ecrire(&ent, &w, autre, f_a, *e, v + 2_000).await;
    }
    for (e, v) in w.eleves_d.iter().zip([8_000, 10_000]) {
        ecrire(&ent, &w, autre, m_d, *e, v).await;
    }
    let _ = hors;

    // Direction, par matière : maths (5 moyennes) et français (3).
    let s = ent
        .eva_v10_statistiques_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            AxeStatistiques::Matiere,
        )
        .await
        .unwrap();
    assert_eq!(s.lignes.len(), 2);
    let maths = s.lignes.iter().find(|l| l.cle == Some(w.maths)).unwrap();
    assert_eq!((maths.cours, maths.evaluations), (2, 2));
    assert_eq!(maths.stats.unwrap().effectif, 5);
    assert_eq!(maths.stats.unwrap().moyenne_m, 10_800);
    let fr = s.lignes.iter().find(|l| l.cle == Some(w.francais)).unwrap();
    assert_eq!(fr.stats.unwrap().moyenne_m, 14_000);
    // Rangées par libellé, jamais par valeur.
    assert_eq!(s.lignes[0].libelle, "Français");

    // L'écran choisit une période **de notes** : elle donne la période de l'année que les statistiques attendent.
    let np = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO ent_note_periode (id, etablissement_id, code, libelle, date_debut, date_fin, statut, periode_id)
         VALUES ($1, $2, $3, 'Trimestre 1', '2031-09-01', '2031-12-20', 'ouverte', $4)",
        vec![u(np), u(w.etab), t(&format!("T1-{}", &np.simple().to_string()[..6])), u(w.t1)],
    )
    .await;
    let proposees = ent.periodes_notes(w.etab).await.unwrap();
    let choisie = proposees.iter().find(|p| p.id == np).unwrap();
    assert_eq!(
        choisie.periode_annee_id,
        Some(w.t1),
        "période de l'année de la période de notes"
    );
    ent.eva_v10_natures_for_actor(w.etab, w.direction, DIR, choisie.periode_annee_id.unwrap())
        .await
        .unwrap();

    // Par classe, par professeur.
    let s = ent
        .eva_v10_statistiques_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            AxeStatistiques::Classe,
        )
        .await
        .unwrap();
    let a = s.lignes.iter().find(|l| l.cle == Some(w.classe_a)).unwrap();
    assert_eq!(a.stats.unwrap().effectif, 6);
    let s = ent
        .eva_v10_statistiques_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            AxeStatistiques::Professeur,
        )
        .await
        .unwrap();
    let l_autre = s.lignes.iter().find(|l| l.cle == Some(autre)).unwrap();
    assert_eq!(l_autre.cours, 2);
    assert_eq!(l_autre.stats.unwrap().effectif, 5);

    // Le professeur : ses cours seulement, quel que soit l'axe demandé.
    let s = ent
        .eva_v10_statistiques_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            w.t1,
            AxeStatistiques::Professeur,
        )
        .await
        .unwrap();
    assert_eq!(s.axe, AxeStatistiques::Cours);
    assert_eq!(s.lignes.len(), 1);
    assert_eq!(s.lignes[0].cle, Some(w.cours_maths));
    assert_eq!(s.lignes[0].stats.unwrap().moyenne_m, 12_000);
    assert_eq!(
        consultations(&ent, &w, w.direction, "statistiques").await,
        3
    );
    assert_eq!(consultations(&ent, &w, w.prof, "statistiques").await, 1);

    // Natures : direction seulement.
    assert!(matches!(
        ent.eva_v10_natures_for_actor(w.etab, w.prof, PROF, w.t1)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let n = ent
        .eva_v10_natures_for_actor(w.etab, w.direction, DIR, w.t1)
        .await
        .unwrap();
    let ds = n
        .lignes
        .iter()
        .find(|l| l.nature_id == Some(nature))
        .unwrap();
    assert_eq!(
        (
            ds.evaluations,
            ds.notes,
            ds.coefficients_m,
            ds.part_coefficients_m
        ),
        (1, 3, 1_000, 333)
    );
    let sans = n.lignes.iter().find(|l| l.nature_id.is_none()).unwrap();
    assert_eq!((sans.evaluations, sans.notes), (2, 5));
    assert_eq!(sans.moyennes_evaluations.unwrap().effectif, 2);

    // Harmonisation du niveau : maths, A à 12, D à 9, niveau à 10,8.
    assert!(matches!(
        ent.eva_v10_harmonisation_for_actor(w.etab, w.prof, PROF, w.t1, niveau)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let h = ent
        .eva_v10_harmonisation_for_actor(w.etab, w.direction, DIR, w.t1, niveau)
        .await
        .unwrap();
    assert_eq!(h.niveau_libelle, "Seconde");
    let hm = h
        .matieres
        .iter()
        .find(|m| m.matiere_id == Some(w.maths))
        .unwrap();
    assert_eq!(hm.niveau.unwrap().moyenne_m, 10_800);
    let ca = hm
        .classes
        .iter()
        .find(|c| c.classe_id == w.classe_a)
        .unwrap();
    let cd = hm
        .classes
        .iter()
        .find(|c| c.classe_id == w.classe_d)
        .unwrap();
    assert_eq!(ca.ecart_m, Some(1_200));
    assert_eq!(cd.ecart_m, Some(-1_800));
    assert_eq!(
        consultations(&ent, &w, w.direction, "harmonisation").await,
        1
    );
}

#[tokio::test]
async fn v10_charge_de_classe_et_evaluations_non_publiees() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let lundi = d(2031, 10, 13);
    let e1 = eval20(&ent, &w, w.cours_maths, lundi, "DS maths").await;
    let e2 = eval20(&ent, &w, w.cours_fr, lundi, "Dictée").await;
    let e3 = eval20(&ent, &w, w.cours_fr, d(2031, 10, 22), "Rédaction").await;
    let vieille = eval20(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 9, 15),
        "Interro de septembre",
    )
    .await;
    ecrire(&ent, &w, w.prof, vieille, w.eleves_a[0], 12_000).await;
    let publiee = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 9, 16),
        "Publiée",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;

    // Charge : le professeur de la classe la lit, sans note.
    let ch = ent
        .eva_v10_charge_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            w.classe_a,
            d(2031, 10, 13),
            d(2031, 10, 26),
        )
        .await
        .unwrap();
    let ids: Vec<Uuid> = ch.evaluations.iter().map(|e| e.evaluation_id).collect();
    assert!(ids.contains(&e1) && ids.contains(&e2) && ids.contains(&e3));
    assert_eq!(ch.semaines.len(), 2);
    assert_eq!(ch.semaines[0].lundi, lundi);
    assert_eq!(ch.semaines[0].jours_charges, vec![lundi]);
    // Classe D : aucune évaluation ; fenêtre trop longue refusée.
    let ch_d = ent
        .eva_v10_charge_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.classe_d,
            d(2031, 10, 13),
            d(2031, 10, 26),
        )
        .await
        .unwrap();
    assert!(ch_d.evaluations.is_empty());
    assert!(ent
        .eva_v10_charge_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.classe_a,
            d(2031, 9, 1),
            d(2032, 3, 1)
        )
        .await
        .is_err());
    // Un professeur sans cours dans la classe D ne lit pas sa charge.
    assert!(matches!(
        ent.eva_v10_charge_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            w.classe_d,
            d(2031, 10, 13),
            d(2031, 10, 26)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // Non publiées depuis plus de 15 jours (défaut) : celle de septembre seulement.
    assert!(matches!(
        ent.eva_v10_non_publiees_for_actor(w.etab, w.prof, PROF, jour(), None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let np = ent
        .eva_v10_non_publiees_for_actor(w.etab, w.direction, DIR, jour(), None)
        .await
        .unwrap();
    assert_eq!(np.delai_jours, NON_PUBLIEE_JOURS_DEFAUT);
    let v = np
        .evaluations
        .iter()
        .find(|e| e.evaluation_id == vieille)
        .expect("évaluation de septembre signalée");
    assert_eq!((v.jours, v.resultats_saisis), (35, 1));
    assert_eq!(v.professeurs, vec![w.prof]);
    assert!(np
        .evaluations
        .iter()
        .all(|e| e.evaluation_id != publiee && e.evaluation_id != e1));
    // Délai explicite : 5 jours fait apparaître celle du 13 octobre ; hors bornes refusé.
    let np5 = ent
        .eva_v10_non_publiees_for_actor(w.etab, w.direction, DIR, jour(), Some(5))
        .await
        .unwrap();
    assert!(np5.evaluations.iter().any(|e| e.evaluation_id == e1));
    assert!(ent
        .eva_v10_non_publiees_for_actor(w.etab, w.direction, DIR, jour(), Some(0))
        .await
        .is_err());

    // Journal : la direction le lit, pas le professeur.
    assert!(matches!(
        ent.eva_v10_consultations_for_actor(w.etab, w.prof, PROF, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.eva_v10_consultations_for_actor(w.etab, w.direction, DIR, Some(w.prof))
        .await
        .unwrap();
}

// ───────────────────────── Contre-revue V10 : correctifs C1 à C6 ─────────────────────────

/// Publie une évaluation (le geste de publication est celui d'un autre lot : ici, le fait en base).
async fn publier(ent: &PgEnt, w: &W, ev: Uuid) {
    exec(
        ent,
        "UPDATE eva_evaluation SET publiee_le = now(), publiee_par = cree_par WHERE etablissement_id = $1 AND id = $2",
        vec![u(w.etab), u(ev)],
    )
    .await;
}

/// Restreint le public d'une évaluation (demi-groupe) aux élèves donnés, après la saisie.
async fn restreindre(ent: &PgEnt, w: &W, ev: Uuid, eleves: &[Uuid]) {
    for e in eleves {
        exec(
            ent,
            "INSERT INTO eva_evaluation_restriction (evaluation_id, eleve_id, etablissement_id, motif_code)
             VALUES ($1, $2, $3, 'demi_groupe')",
            vec![u(ev), u(*e), u(w.etab)],
        )
        .await;
    }
}

/// Trois évaluations du 14 octobre sur 20 : maths A (professeur du labo : 10, 12, 14), maths D (autre professeur,
/// cinq élèves : 8, 10, 12, 14, 16, moyenne 12) et français A (autre professeur : 6, 10, 12). Les deux groupes des
/// autres réunis : 8 notes, moyenne 11. Seule celle de français est publiée.
async fn trois_groupes(ent: &PgEnt, cast: &crate::seed::LaboCast, w: &W) -> (Uuid, Uuid, Uuid) {
    let autre = autre_prof(cast);
    let mut eleves_d = w.eleves_d.clone();
    for nom in ["Finch", "Goldstein", "Hopkins"] {
        let e = creer_eleve(ent, w.etab, nom).await;
        affecter(ent, w.etab, w.annee, e, w.classe_d, d(2031, 9, 1)).await;
        eleves_d.push(e);
    }
    let cours_d = cours_maths_d(ent, w, autre).await;
    let jour_examen = d(2031, 10, 14);
    let ex_a = eval20(ent, w, w.cours_maths, jour_examen, "Examen commun A").await;
    let ex_d = eval20(ent, w, cours_d, jour_examen, "Examen commun D").await;
    let ex_f = eval20(ent, w, w.cours_fr, jour_examen, "Examen commun A, français").await;
    for (e, v) in w.eleves_a.iter().zip([10_000, 12_000, 14_000]) {
        ecrire(ent, w, w.prof, ex_a, *e, v).await;
    }
    for (e, v) in eleves_d.iter().zip([8_000, 10_000, 12_000, 14_000, 16_000]) {
        ecrire(ent, w, autre, ex_d, *e, v).await;
    }
    for (e, v) in w.eleves_a.iter().zip([6_000, 10_000, 12_000]) {
        ecrire(ent, w, autre, ex_f, *e, v).await;
    }
    publier(ent, w, ex_f).await;
    (ex_a, ex_d, ex_f)
}

async fn creer_commune(ent: &PgEnt, w: &W, evaluations: Vec<Uuid>) -> Uuid {
    ent.eva_v10_creer_commune_for_actor(
        w.etab,
        w.direction,
        DIR,
        &CreerCommuneBody {
            libelle: "Examen commun".into(),
            date_eval: d(2031, 10, 14),
            bareme_m: 20_000,
            examen_blanc: false,
            evaluations,
        },
    )
    .await
    .unwrap()
    .id
}

async fn autres_du_prof(ent: &PgEnt, w: &W, commune: Uuid) -> (i64, Option<i64>, Option<i64>) {
    let a = ent
        .eva_v10_comparer_commune_for_actor(w.etab, w.prof, PROF, jour(), commune)
        .await
        .unwrap()
        .autres_groupes
        .expect("vue professeur");
    (a.groupes, a.effectif, a.moyenne_m)
}

/// C1 (E1.1, R-V44) : un seul autre groupe, même au-dessus du seuil, ne donne jamais sa moyenne au professeur.
#[tokio::test]
async fn v10_c1_moyenne_des_autres_seulement_a_partir_de_deux_groupes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (ex_a, ex_d, ex_f) = trois_groupes(&ent, &cast, &w).await;
    publier(&ent, &w, ex_d).await;
    let commune = creer_commune(&ent, &w, vec![ex_a, ex_d, ex_f]).await;
    // Deux autres groupes, 8 notes (seuil 5) : la moyenne anonyme est montrée.
    assert_eq!(
        autres_du_prof(&ent, &w, commune).await,
        (2, Some(8), Some(11_000))
    );
    // Un seul autre groupe, 5 notes, au seuil : ce serait la moyenne nommée du groupe d'un collègue.
    ent.eva_v10_detacher_for_actor(
        w.etab,
        w.direction,
        DIR,
        commune,
        &EvaluationsBody {
            evaluations: vec![ex_f],
        },
    )
    .await
    .unwrap();
    assert_eq!(autres_du_prof(&ent, &w, commune).await, (1, None, None));
    // La direction, elle, voit toujours chaque groupe.
    let vue = ent
        .eva_v10_comparer_commune_for_actor(w.etab, w.direction, DIR, jour(), commune)
        .await
        .unwrap();
    assert_eq!(vue.groupes.len(), 2);
    assert_eq!(
        vue.groupes
            .iter()
            .find(|g| g.evaluation_id == ex_d)
            .unwrap()
            .stats
            .unwrap()
            .moyenne_m,
        12_000
    );
}

/// C2 (E1.3, R-V44) : une évaluation non publiée d'un collègue n'entre pas dans « autres » ; elle y entre à sa
/// publication. La vue de la direction la compte toujours.
#[tokio::test]
async fn v10_c2_autres_groupes_seulement_publies() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (ex_a, ex_d, ex_f) = trois_groupes(&ent, &cast, &w).await;
    let commune = creer_commune(&ent, &w, vec![ex_a, ex_d, ex_f]).await;
    // Maths D non publiée : seul le groupe de français (publié) compte, un seul groupe, pas de moyenne.
    assert_eq!(autres_du_prof(&ent, &w, commune).await, (1, None, None));
    let vue = ent
        .eva_v10_comparer_commune_for_actor(w.etab, w.direction, DIR, jour(), commune)
        .await
        .unwrap();
    assert_eq!(vue.groupes.len(), 3);
    assert_eq!(vue.ensemble.unwrap().effectif, 11);
    publier(&ent, &w, ex_d).await;
    assert_eq!(
        autres_du_prof(&ent, &w, commune).await,
        (2, Some(8), Some(11_000))
    );
}

async fn modifie_par(ent: &PgEnt, w: &W, ids: &[Uuid]) -> Vec<Option<Uuid>> {
    sqlx::query_scalar::<_, Option<Uuid>>(
        "SELECT modifie_par FROM eva_evaluation WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY id",
    )
    .bind(w.etab)
    .bind(ids)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

/// C3 (M3) : rattacher ou détacher ne réécrit pas `modifie_par` ; les événements nomment les évaluations déplacées.
#[tokio::test]
async fn v10_c3_rattachement_garde_modifie_par_et_nomme_les_evaluations() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let (ex_a, ex_d, ex_f) = trois_groupes(&ent, &cast, &w).await;
    let ids = vec![ex_a, ex_d, ex_f];
    let avant = modifie_par(&ent, &w, &ids).await;
    let commune = creer_commune(&ent, &w, vec![ex_a, ex_d]).await;
    ent.eva_v10_rattacher_for_actor(
        w.etab,
        w.direction,
        DIR,
        commune,
        &EvaluationsBody {
            evaluations: vec![ex_f],
        },
    )
    .await
    .unwrap();
    ent.eva_v10_detacher_for_actor(
        w.etab,
        w.direction,
        DIR,
        commune,
        &EvaluationsBody {
            evaluations: vec![ex_d],
        },
    )
    .await
    .unwrap();
    let apres = modifie_par(&ent, &w, &ids).await;
    assert_eq!(
        avant, apres,
        "le rattachement ne change aucun champ de calcul"
    );
    assert!(apres.iter().all(|m| *m != Some(w.direction)));

    let evenements: Vec<(String, String)> = sqlx::query_as(
        "SELECT type, payload::text FROM ent_metier_event
          WHERE etablissement_id = $1 AND type LIKE 'evaluations.commune%' ORDER BY created_at, id",
    )
    .bind(w.etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    let charges: Vec<(String, serde_json::Value)> = evenements
        .into_iter()
        .map(|(t, p)| (t, serde_json::from_str(&p).unwrap()))
        .collect();
    assert_eq!(charges.len(), 3);
    assert_eq!(
        charges[0].0,
        crate::evaluations_v10::types_v10::COMMUNE_CREEE
    );
    assert_eq!(charges[0].1["evaluations"], serde_json::json!([ex_a, ex_d]));
    assert_eq!(
        charges[1].0,
        crate::evaluations_v10::types_v10::COMMUNE_MODIFIEE
    );
    assert_eq!(
        (
            charges[1].1["rattachees"].as_i64(),
            charges[1].1["detachees"].as_i64()
        ),
        (Some(1), Some(0))
    );
    assert_eq!(charges[1].1["evaluations"], serde_json::json!([ex_f]));
    assert_eq!(
        (
            charges[2].1["rattachees"].as_i64(),
            charges[2].1["detachees"].as_i64()
        ),
        (Some(0), Some(1))
    );
    assert_eq!(charges[2].1["evaluations"], serde_json::json!([ex_d]));
    // R-V17 : aucun élève dans ces événements.
    for (_, p) in &charges {
        assert!(p.get("eleve_id").is_none());
    }
}

/// C4 (M2, première moitié) : un service annulé n'attribue le cours à personne (axe professeur, non publiées)
/// et n'ouvre pas la charge de la classe.
#[tokio::test]
async fn v10_c4_service_annule_ne_compte_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let autre = autre_prof(&cast);
    // Service annulé de l'autre professeur sur le cours de maths de la classe A (même classe, même matière).
    let annule = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle, classe_id, etat)
         VALUES ($1, $2, $3, $4, $5, '', $6, 'ouvert')",
        vec![u(annule), u(w.etab), u(w.annee), u(autre), u(w.maths), u(w.classe_a)],
    )
    .await;
    // Inséré ouvert puis annulé : le déclencheur qui pose le titulaire refuse un service déjà annulé.
    exec(
        &ent,
        "UPDATE ent_service_enseignement SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2",
        vec![u(w.etab), u(annule)],
    )
    .await;
    let cours: Uuid = sqlx::query_scalar(
        "SELECT cours_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(annule)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(cours, w.cours_maths);
    // Service annulé du professeur du labo dans la classe D.
    let annule_d = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle, classe_id, etat)
         VALUES ($1, $2, $3, $4, $5, '', $6, 'ouvert')",
        vec![u(annule_d), u(w.etab), u(w.annee), u(w.prof), u(w.maths), u(w.classe_d)],
    )
    .await;
    exec(
        &ent,
        "UPDATE ent_service_enseignement SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2",
        vec![u(w.etab), u(annule_d)],
    )
    .await;
    let m_a = eval20(&ent, &w, w.cours_maths, d(2031, 10, 6), "DS maths A").await;
    for (e, v) in w.eleves_a.iter().zip([10_000, 12_000, 14_000]) {
        ecrire(&ent, &w, w.prof, m_a, *e, v).await;
    }
    let vieille = eval20(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 9, 15),
        "Interro de septembre",
    )
    .await;

    let s = ent
        .eva_v10_statistiques_for_actor(
            w.etab,
            w.direction,
            DIR,
            jour(),
            w.t1,
            AxeStatistiques::Professeur,
        )
        .await
        .unwrap();
    assert!(s.lignes.iter().any(|l| l.cle == Some(w.prof)));
    assert!(
        s.lignes.iter().all(|l| l.cle != Some(autre)),
        "service annulé : pas d'attribution"
    );
    let np = ent
        .eva_v10_non_publiees_for_actor(w.etab, w.direction, DIR, jour(), None)
        .await
        .unwrap();
    let v = np
        .evaluations
        .iter()
        .find(|e| e.evaluation_id == vieille)
        .expect("évaluation de septembre signalée");
    assert_eq!(v.professeurs, vec![w.prof]);
    assert!(matches!(
        ent.eva_v10_charge_for_actor(
            w.etab,
            w.prof,
            PROF,
            jour(),
            w.classe_d,
            d(2031, 10, 13),
            d(2031, 10, 26)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// C5 (M1.2, R-V3) : un résultat resté sur un élève sorti d'une restriction de demi-groupe ne compte pas dans les
/// statistiques de période, comme dans la grille.
#[tokio::test]
async fn v10_c5_statistiques_ignorent_les_eleves_non_concernes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let m_a = eval20(&ent, &w, w.cours_maths, d(2031, 10, 6), "DS maths A").await;
    for (e, v) in w.eleves_a.iter().zip([10_000, 12_000, 14_000]) {
        ecrire(&ent, &w, w.prof, m_a, *e, v).await;
    }
    // Demi-groupe posé après la saisie : le troisième élève (14) n'est plus concerné.
    restreindre(&ent, &w, m_a, &w.eleves_a[..2]).await;
    let s = ent
        .eva_v10_statistiques_for_actor(w.etab, w.prof, PROF, jour(), w.t1, AxeStatistiques::Cours)
        .await
        .unwrap();
    assert_eq!(s.lignes.len(), 1);
    let stats = s.lignes[0].stats.unwrap();
    assert_eq!((stats.effectif, stats.moyenne_m), (2, 11_000));
}

/// C5 (M1.2) : les écarts à l'examen blanc ne gardent, à l'examen comme au contrôle continu, que les élèves
/// concernés.
#[tokio::test]
async fn v10_c5_ecarts_ignorent_les_eleves_non_concernes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let examen = eval20(&ent, &w, w.cours_maths, d(2031, 10, 14), "Bac blanc").await;
    let cc1 = eval20(&ent, &w, w.cours_maths, d(2031, 9, 20), "DS 1").await;
    let cc2 = eval20(&ent, &w, w.cours_maths, d(2031, 10, 5), "DS 2").await;
    let [a, b, c] = [w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]];
    for (e, v) in [(a, 10_000), (b, 12_000), (c, 18_000)] {
        ecrire(&ent, &w, w.prof, examen, e, v).await;
    }
    for (ev, e, v) in [
        (cc1, a, 12_000),
        (cc2, a, 16_000),
        (cc1, b, 12_000),
        (cc2, c, 18_000),
    ] {
        ecrire(&ent, &w, w.prof, ev, e, v).await;
    }
    // Après la saisie : c n'est plus concerné par l'examen, a n'est plus concerné par le DS 1.
    restreindre(&ent, &w, examen, &[a, b]).await;
    restreindre(&ent, &w, cc1, &[b]).await;
    let blanc = ent
        .eva_v10_creer_commune_for_actor(
            w.etab,
            w.direction,
            DIR,
            &CreerCommuneBody {
                libelle: "Bac blanc".into(),
                date_eval: d(2031, 10, 14),
                bareme_m: 20_000,
                examen_blanc: true,
                evaluations: vec![examen],
            },
        )
        .await
        .unwrap();
    let e = ent
        .eva_v10_ecarts_examen_for_actor(w.etab, w.direction, DIR, blanc.id)
        .await
        .unwrap();
    assert_eq!(e.groupes.len(), 1);
    let g = &e.groupes[0];
    // a : examen 10, contrôle continu 16 (DS 2 seul) ; b : 12 et 12 ; c écarté.
    assert_eq!(g.effectif, 2);
    assert_eq!(g.moyenne_examen_m, Some(11_000));
    assert_eq!(g.moyenne_controle_continu_m, Some(14_000));
    assert_eq!(g.ecart_m, Some(-3_000));
}

/// C6 (F4) : « non publiées » ne remonte que les évaluations de l'année du jour.
#[tokio::test]
async fn v10_c6_non_publiees_bornees_a_l_annee_du_jour() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let annee_passee = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante)
         VALUES ($1, $2, '2030-2031', '2030-09-01', '2031-06-30', false)",
        vec![u(annee_passee), u(w.etab)],
    )
    .await;
    let ancienne = Uuid::new_v4();
    exec(
        &ent,
        "INSERT INTO eva_evaluation (id, etablissement_id, annee_id, cours_id, date_eval, titre, bareme, coef, comptage,
                                     publication, cree_par)
         VALUES ($1, $2, $3, $4, $5, 'Interro de l''an dernier', 20, 1, 'normal', 'explicite', $6)",
        vec![u(ancienne), u(w.etab), u(annee_passee), u(w.cours_maths), dt(d(2031, 5, 10)), u(w.prof)],
    )
    .await;
    let vieille = eval20(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 9, 15),
        "Interro de septembre",
    )
    .await;
    let np = ent
        .eva_v10_non_publiees_for_actor(w.etab, w.direction, DIR, jour(), None)
        .await
        .unwrap();
    assert!(np.evaluations.iter().any(|e| e.evaluation_id == vieille));
    assert!(
        np.evaluations.iter().all(|e| e.evaluation_id != ancienne),
        "année passée : hors de la liste"
    );
}
