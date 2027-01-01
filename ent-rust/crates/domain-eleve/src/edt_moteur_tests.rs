use super::*;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

/// Grille de 4 créneaux le matin et 4 l'après-midi, lundi à vendredi.
fn entree() -> Entree {
    Entree {
        jours: vec![1, 2, 3, 4, 5],
        demi_journees: (0..8).map(|i| if i < 4 { "matin" } else { "apres_midi" }.to_string()).collect(),
        ..Default::default()
    }
}

fn cours(n: u128, classe: u128, profs: &[u128]) -> Cours {
    Cours {
        id: id(n),
        classe_id: Some(id(1000 + classe)),
        intervenants: profs.iter().map(|p| id(2000 + p)).collect(),
        ..Default::default()
    }
}

fn pieces(e: &mut Entree, cours_n: u128, combien: usize, duree: usize) {
    for _ in 0..combien {
        let n = 10_000 + e.pieces.len() as u128;
        e.pieces.push(Piece {
            id: id(n),
            cours_id: id(cours_n),
            duree,
            semaine: "toutes".into(),
            type_lieu: None,
            lieu_impose: None,
            actuelle: None,
            verrouillee: false,
        });
    }
}

/// Aucune double occupation de personne ni de salle, aucune plage fermée.
fn verifier(e: &Entree, r: &Resultat) {
    let piece = |i: Uuid| e.pieces.iter().find(|p| p.id == i).unwrap();
    let cours = |i: Uuid| e.cours.iter().find(|c| c.id == i).unwrap();
    for (i, (a, pa)) in r.placements.iter().enumerate() {
        let (da, ca) = (piece(*a), cours(piece(*a).cours_id));
        for k in pa.debut..pa.debut + da.duree {
            assert!(!e.interdits.contains(&(pa.jour, k)), "plage fermée");
            assert_eq!(e.demi_journees[k], e.demi_journees[pa.debut], "bloc coupé par midi");
            assert!(ca.intervenants.iter().all(|x| !e.indispos.get(x).is_some_and(|s| s.contains(&(pa.jour, k)))));
        }
        for (b, pb) in &r.placements[i + 1..] {
            let (db, cb) = (piece(*b), cours(piece(*b).cours_id));
            let meme_moment = pa.jour == pb.jour
                && pa.debut < pb.debut + db.duree
                && pb.debut < pa.debut + da.duree
                && semaines_se_recoupent(&da.semaine, &db.semaine);
            if !meme_moment {
                continue;
            }
            assert!(ca.classe_id != cb.classe_id, "classe en double");
            assert!(ca.intervenants.iter().all(|x| !cb.intervenants.contains(x)), "professeur en double");
            assert!(pa.lieux.iter().all(|x| !pb.lieux.contains(x)), "salle en double");
        }
    }
}

/// Un petit collège : 4 classes, 6 matières, 1 professeur par matière.
fn college() -> Entree {
    let mut e = entree();
    let mut n = 1;
    for classe in 1..=4 {
        for (matiere, heures) in [(1, 4), (2, 4), (3, 3), (4, 3), (5, 2), (6, 2)] {
            e.cours.push(cours(n, classe, &[matiere]));
            pieces(&mut e, n, heures, 1);
            n += 1;
        }
    }
    e
}

#[test]
fn un_college_est_place_en_entier_sans_conflit() {
    let e = college();
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.is_empty(), "{:?}", r.non_placees);
    assert_eq!(r.placements.len(), e.pieces.len());
    verifier(&e, &r);
}

#[test]
fn meme_graine_meme_resultat() {
    let e = college();
    let a = generer(&e, Reglage { graine: 7, ..Default::default() });
    let b = generer(&e, Reglage { graine: 7, ..Default::default() });
    assert_eq!(a, b);
}

#[test]
fn les_contraintes_dures_sont_respectees() {
    let mut e = college();
    // Mercredi après-midi fermé, professeur 1 absent le lundi.
    e.interdits.extend((4..8).map(|k| (3, k)));
    e.indispos.insert(id(2001), (0..8).map(|k| (1, k)).collect());
    let r = generer(&e, Reglage::default());
    verifier(&e, &r);
    assert!(r.non_placees.is_empty(), "{:?}", r.non_placees);
}

#[test]
fn un_verrou_ne_bouge_jamais() {
    let mut e = college();
    let place = Position { jour: 4, debut: 6, lieux: vec![] };
    e.pieces[0].actuelle = Some(place.clone());
    e.pieces[0].verrouillee = true;
    for mode in [Mode::Completer, Mode::Recalculer, Mode::Reparer] {
        let r = generer(&e, Reglage { mode, ..Default::default() });
        assert!(r.placements.contains(&(e.pieces[0].id, place.clone())), "{mode:?}");
        verifier(&e, &r);
    }
}

#[test]
fn l_impossible_est_explique() {
    let mut e = entree();
    e.jours = vec![1];
    e.cours.push(cours(1, 1, &[1]));
    e.cours.push(cours(2, 2, &[1]));
    pieces(&mut e, 1, 8, 1);
    pieces(&mut e, 2, 1, 1);
    let r = generer(&e, Reglage::default());
    assert_eq!(r.non_placees.len(), 1);
    let x = &r.non_placees[0].raison;
    assert_eq!((x.cases, x.intervenant_pris), (8, 8));
    verifier(&e, &r);
}

#[test]
fn un_bloc_trop_long_et_une_salle_introuvable_sont_dits() {
    let mut e = entree();
    e.cours.push(cours(1, 1, &[1]));
    pieces(&mut e, 1, 1, 5);
    pieces(&mut e, 1, 1, 1);
    e.pieces[1].type_lieu = Some("gymnase".into());
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.iter().any(|x| x.raison.trop_long));
    assert!(r.non_placees.iter().any(|x| x.raison.aucune_salle_du_type));
}

#[test]
fn une_salle_specialisee_n_est_jamais_partagee() {
    let mut e = entree();
    e.salles = vec![(id(50), "labo".into())];
    for n in 1..=3 {
        e.cours.push(cours(n, n, &[n]));
        pieces(&mut e, n, 4, 2);
    }
    for p in &mut e.pieces {
        p.type_lieu = Some("labo".into());
    }
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.is_empty(), "{:?}", r.non_placees);
    assert!(r.placements.iter().all(|(_, p)| p.lieux == vec![id(50)]));
    verifier(&e, &r);
}

#[test]
fn la_reparation_ne_deplace_que_le_necessaire() {
    let mut e = college();
    let r = generer(&e, Reglage::default());
    for p in &mut e.pieces {
        p.actuelle = r.placements.iter().find(|(i, _)| *i == p.id).map(|(_, x)| x.clone());
    }
    // Le professeur 1 devient indisponible le mardi.
    e.indispos.insert(id(2001), (0..8).map(|k| (2, k)).collect());
    let touchees = e
        .pieces
        .iter()
        .filter(|p| {
            let c = e.cours.iter().find(|c| c.id == p.cours_id).unwrap();
            c.intervenants.contains(&id(2001)) && p.actuelle.as_ref().is_some_and(|a| a.jour == 2)
        })
        .count() as u32;
    assert!(touchees > 0);
    let r2 = generer(&e, Reglage { mode: Mode::Reparer, ..Default::default() });
    verifier(&e, &r2);
    assert!(r2.non_placees.is_empty(), "{:?}", r2.non_placees);
    assert!(r2.deplacees >= touchees && r2.deplacees <= touchees * 3, "{} pour {touchees}", r2.deplacees);
}

#[test]
fn les_semaines_a_et_b_partagent_une_case() {
    let mut e = entree();
    e.jours = vec![1];
    e.demi_journees = vec!["matin".into()];
    e.cours.push(cours(1, 1, &[1]));
    pieces(&mut e, 1, 2, 1);
    e.pieces[0].semaine = "A".into();
    e.pieces[1].semaine = "B".into();
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.is_empty());
}

#[test]
fn le_budget_borne_le_calcul() {
    let e = college();
    let r = generer(&e, Reglage { budget: 50, ..Default::default() });
    assert!(r.budget_epuise);
    verifier(&e, &r);
}

/// Taille d'un collège de 600 élèves (§11.4) : 24 classes, environ 600 séances.
#[test]
fn un_grand_college_reste_rapide() {
    let mut e = entree();
    let mut n = 1;
    for classe in 1..=24u128 {
        for (matiere, heures) in [(1, 4), (2, 4), (3, 4), (4, 3), (5, 3), (6, 3), (7, 2), (8, 2)] {
            // Un professeur pour quatre classes dans chaque matière.
            let prof = matiere * 100 + (classe - 1) / 4;
            e.cours.push(cours(n, classe, &[prof]));
            pieces(&mut e, n, heures, 1);
            n += 1;
        }
    }
    let debut = std::time::Instant::now();
    let r = generer(&e, Reglage::default());
    println!(
        "{} pièces, {} non placées, {:?}, {:?}",
        e.pieces.len(),
        r.non_placees.len(),
        r.qualite,
        debut.elapsed()
    );
    verifier(&e, &r);
    assert!(r.non_placees.len() * 50 < e.pieces.len(), "{}", r.non_placees.len());
}

/// Des séances de trop pour la semaine : l'essai échoue sans faire perdre leur place aux autres.
#[test]
fn un_ajout_impossible_ne_deloge_personne() {
    for graine in 1..=8 {
        let mut e = college();
        let r = generer(&e, Reglage::default());
        for p in &mut e.pieces {
            p.actuelle = r.placements.iter().find(|(i, _)| *i == p.id).map(|(_, x)| x.clone());
        }
        let avant = e.pieces.len();
        // La classe 1 a 18 heures : 30 de plus ne tiennent pas dans 40 créneaux.
        e.cours.push(cours(900, 1, &[9]));
        pieces(&mut e, 900, 30, 1);
        let r2 = generer(&e, Reglage { mode: Mode::Reparer, graine, ..Default::default() });
        verifier(&e, &r2);
        assert_eq!(r2.placements.len(), avant + 22, "graine {graine}");
    }
}

/// Un verrou posé un samedi depuis refermé reste où il est.
#[test]
fn un_verrou_hors_des_jours_ouvres_reste() {
    let mut e = college();
    let place = Position { jour: 6, debut: 1, lieux: vec![] };
    e.pieces[0].actuelle = Some(place.clone());
    e.pieces[0].verrouillee = true;
    let r = generer(&e, Reglage { mode: Mode::Recalculer, ..Default::default() });
    assert!(r.placements.iter().any(|(i, p)| *i == e.pieces[0].id && *p == place));
}


/// Matin 8 h-13 h (le dernier créneau déborde sur midi), après-midi à partir de 13 h.
fn avec_horaires(e: &mut Entree) {
    e.demi_journees = ["matin", "matin", "matin", "matin", "matin", "apres_midi", "apres_midi", "apres_midi"]
        .map(String::from)
        .to_vec();
    e.horaires = (0..8).map(|i| (480 + 60 * i, 540 + 60 * i)).collect();
}

fn seuil(minutes: u16, obligatoire: bool) -> Option<Seuil> {
    Some(Seuil { minutes, obligatoire, poids: 30 })
}

#[test]
fn la_pause_de_midi_et_l_amplitude_obligatoires_sont_tenues() {
    let mut e = college();
    avec_horaires(&mut e);
    let l = Limite { pause: seuil(60, true), amplitude: seuil(540, true) };
    e.limites_cours = e.cours.iter().map(|c| (c.id, l)).collect();
    e.limite_profs = l;
    let r = generer(&e, Reglage::default());
    verifier(&e, &r);
    assert!(r.non_placees.is_empty(), "{:?}", r.non_placees);
    assert_eq!((r.qualite.pauses_courtes, r.qualite.journees_longues), (0, 0));
}

#[test]
fn une_limite_impossible_est_dite_et_une_limite_souhaitee_ne_bloque_pas() {
    let mut e = entree();
    avec_horaires(&mut e);
    e.jours = vec![1];
    e.cours.push(cours(1, 1, &[1]));
    pieces(&mut e, 1, 4, 1);
    e.limites_cours.insert(id(1), Limite { pause: None, amplitude: seuil(120, true) });
    let r = generer(&e, Reglage::default());
    assert_eq!(r.placements.len(), 2);
    assert!(r.non_placees[0].raison.journee_hors_limite > 0);
    e.limites_cours.insert(id(1), Limite { pause: None, amplitude: seuil(120, false) });
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.is_empty());
    assert_eq!(r.qualite.journees_longues, 1);
}

/// Deux groupes d'une même classe (LV2) alignés : même case, deux salles différentes, professeurs réservés.
#[test]
fn une_barrette_place_ses_cours_au_meme_moment() {
    let (mut e, a, b) = barrette_lv2(&[1], &[2]);
    for p in &mut e.pieces {
        p.type_lieu = Some("banalisee".into());
    }
    e.salles = vec![(id(1), "banalisee".into()), (id(2), "banalisee".into())];
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.is_empty(), "{:?}", r.non_placees);
    let place = |c: u128| -> Vec<(i16, usize, Vec<Uuid>)> {
        let mut v: Vec<_> = r
            .placements
            .iter()
            .filter(|(p, _)| e.pieces.iter().any(|x| x.id == *p && x.cours_id == id(c)))
            .map(|(_, x)| (x.jour, x.debut, x.lieux.clone()))
            .collect();
        v.sort();
        v
    };
    let (pa, pb) = (place(a), place(b));
    assert_eq!(pa.len(), 2);
    for (x, y) in pa.iter().zip(&pb) {
        assert_eq!((x.0, x.1), (y.0, y.1), "même case");
        assert_ne!(x.2, y.2, "salles différentes");
    }
}

#[test]
fn une_barrette_suit_la_seance_verrouillee() {
    let (mut e, a, b) = barrette_lv2(&[1], &[2]);
    let fixe = e.pieces.iter().position(|p| p.cours_id == id(a)).unwrap();
    e.pieces[fixe].actuelle = Some(Position { jour: 2, debut: 3, lieux: vec![] });
    e.pieces[fixe].verrouillee = true;
    let r = generer(&e, Reglage::default());
    assert!(r.non_placees.is_empty(), "{:?}", r.non_placees);
    assert!(
        r.placements
            .iter()
            .any(|(p, x)| e.pieces.iter().any(|q| q.id == *p && q.cours_id == id(b)) && (x.jour, x.debut) == (2, 3)),
        "une séance de l'autre cours rejoint la case verrouillée"
    );
}

#[test]
fn deux_cours_alignes_du_meme_professeur_ne_se_superposent_pas() {
    let (e, a, b) = barrette_lv2(&[1], &[1]);
    let r = generer(&e, Reglage::default());
    let cases: Vec<_> = r.placements.iter().map(|(_, x)| (x.jour, x.debut)).collect();
    let distinctes: std::collections::HashSet<_> = cases.iter().collect();
    assert_eq!(cases.len(), distinctes.len(), "cours {a} et {b}");
}

fn barrette_lv2(profs_a: &[u128], profs_b: &[u128]) -> (Entree, u128, u128) {
    let mut e = entree();
    for (n, profs) in [(1u128, profs_a), (2, profs_b)] {
        let mut c = cours(n, 1, profs);
        c.classe_id = None;
        c.groupe_id = Some(id(5000 + n));
        c.barrette = Some(id(9000));
        e.cours.push(c);
        pieces(&mut e, n, 2, 1);
    }
    (e, 1, 2)
}

/// Équité : deux professeurs évitent les deux mêmes créneaux et la classe n'en a que quatre ; chacun en subit un.
#[test]
fn les_voeux_non_suivis_se_partagent() {
    let mut e = Entree { jours: vec![1], demi_journees: vec!["matin".to_string(); 4], ..Default::default() };
    for (n, prof) in [(1, 1), (2, 2)] {
        e.cours.push(cours(n, 1, &[prof]));
        pieces(&mut e, n, 2, 1);
        e.evites.insert(id(2000 + prof), [(1, 2), (1, 3)].into_iter().collect());
    }
    for graine in 1..=8 {
        let r = generer(&e, Reglage { mode: Mode::Recalculer, graine, budget: 200_000 });
        assert_eq!(r.placements.len(), 4, "graine {graine}");
        for prof in [1u128, 2] {
            let subis = r
                .placements
                .iter()
                .filter(|(p, pos)| {
                    let c = e.pieces.iter().find(|x| x.id == *p).unwrap().cours_id;
                    c == id(prof) && pos.debut >= 2
                })
                .count();
            assert_eq!(subis, 1, "graine {graine}, professeur {prof}");
        }
    }
}
