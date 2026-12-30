//! Socle 46, lot DEM1 : élection des délégués de classe. Tests contre la base locale (feature `labo`). Sans
//! `ENT_DATABASE_URL`, scénarios ignorés.
//!
//! Parcours complet à deux tours (majorité absolue, second tour, égalité à âge égal, tirage au sort, proclamation, mandats,
//! port des délégués), double saisie (R-IVD10 : écart bloquant, deux personnes), droits, refus d'irrégularités.

use super::*;
use crate::elections_dem1::{OuvrirScrutin, SaisieResultats, VoixCandidat};
use crate::instances_dem0::CreerInstance;
use crate::tests_evaluations::labo;
use chrono::NaiveDate;
use uuid::Uuid;

fn j(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

struct Decor {
    annee: Uuid,
    classe: Uuid,
    ag: Uuid,
    eleves: Vec<Uuid>,
}

/// Une année, une classe de 6 élèves (naissances connues), l'assemblée des délégués de l'année.
async fn decor(ent: &PgEnt, etab: Uuid, dir: Uuid, naissances: [NaiveDate; 6]) -> Decor {
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, DATE '2026-09-01', DATE '2027-08-31')")
        .bind(annee)
        .bind(etab)
        .bind(format!("DEM1-{annee}"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau) VALUES ($1, $2, $3, $4, '6A', '6EME')")
        .bind(classe)
        .bind(etab)
        .bind(annee)
        .bind(format!("6A{}", &classe.simple().to_string()[..6]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut eleves = Vec::new();
    for (i, n) in naissances.iter().enumerate() {
        let e = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, created_at, updated_at) VALUES ($1, $2, $3, 'Élève', 'actif', $4, now(), now())")
            .bind(e)
            .bind(etab)
            .bind(format!("Candidat{}", (b'A' + i as u8) as char))
            .bind(n)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES (gen_random_uuid(), $1, $2, $3, $4, DATE '2026-09-01')")
            .bind(etab)
            .bind(annee)
            .bind(e)
            .bind(classe)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        eleves.push(e);
    }
    let ag = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("ag_delegues".into()),
                libelle: None,
                annee_id: annee,
                du: j(2026, 9, 1),
                au: None,
            },
        )
        .await
        .unwrap()
        .id;
    Decor {
        annee,
        classe,
        ag,
        eleves,
    }
}

fn saisie(
    inscrits: i32,
    votants: i32,
    blancs: i32,
    nuls: i32,
    voix: &[(Uuid, i32)],
) -> SaisieResultats {
    SaisieResultats {
        inscrits,
        votants,
        blancs,
        nuls,
        voix: voix
            .iter()
            .map(|(c, v)| VoixCandidat {
                candidat_id: *c,
                voix: *v,
            })
            .collect(),
    }
}

#[tokio::test]
async fn parcours_deux_tours_double_saisie_tirage_proclamation_et_delegues() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    // B et C ont exactement le même âge : leur égalité du second tour exigera un tirage.
    let d = decor(
        &ent,
        etab,
        dir,
        [
            j(2014, 2, 1),
            j(2014, 3, 1),
            j(2014, 3, 1),
            j(2014, 4, 1),
            j(2014, 5, 1),
            j(2014, 6, 1),
        ],
    )
    .await;
    let ouvrir = || OuvrirScrutin {
        instance_id: d.ag,
        classe_id: d.classe,
        sieges_titulaires: 2,
        sieges_suppleants: 2,
        date_scrutin: j(2026, 10, 2),
    };

    // Droits et irrégularités à l'ouverture.
    assert!(matches!(
        ent.scrutin_ouvrir_for_actor(etab, cast.prof.user_id, "prof", ouvrir())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let libre = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: None,
                libelle: Some("Libre".into()),
                annee_id: d.annee,
                du: j(2026, 9, 1),
                au: None,
            },
        )
        .await
        .unwrap();
    assert!(
        ent.scrutin_ouvrir_for_actor(
            etab,
            cpe,
            "cpe",
            OuvrirScrutin {
                instance_id: libre.id,
                ..ouvrir()
            }
        )
        .await
        .is_err(),
        "pas l'assemblée des délégués"
    );
    let s1 = ent
        .scrutin_ouvrir_for_actor(etab, cpe, "cpe", ouvrir())
        .await
        .unwrap();
    assert!(
        ent.scrutin_ouvrir_for_actor(etab, cpe, "cpe", ouvrir())
            .await
            .is_err(),
        "un seul scrutin par classe et par tour"
    );

    // Candidatures : élève de la classe seulement, jamais deux fois ; retrait puis nouveau dépôt.
    let etranger = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1, $2, 'Autre', 'Classe', 'actif', now(), now())")
        .bind(etranger)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s1.id, etranger)
            .await
            .is_err(),
        "élève d'une autre classe"
    );
    let mut cand = Vec::new();
    for e in &d.eleves[..5] {
        cand.push(
            ent.scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s1.id, *e)
                .await
                .unwrap()
                .id,
        );
    }
    assert!(
        ent.scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s1.id, d.eleves[0])
            .await
            .is_err(),
        "déjà candidat"
    );
    ent.scrutin_candidat_retirer_for_actor(etab, cpe, "cpe", s1.id, cand[4])
        .await
        .unwrap();
    let revenu = ent
        .scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s1.id, d.eleves[4])
        .await
        .unwrap();
    assert_eq!(revenu.id, cand[4], "la candidature retirée reprend");
    // Pas de saisie avant la clôture ; clôture une seule fois.
    let ok1 = saisie(
        26,
        24,
        1,
        1,
        &[
            (cand[0], 12),
            (cand[1], 5),
            (cand[2], 3),
            (cand[3], 2),
            (cand[4], 0),
        ],
    );
    assert!(ent
        .scrutin_saisir_for_actor(etab, dir, "direction", s1.id, 1, ok1.clone())
        .await
        .is_err());
    ent.scrutin_clore_for_actor(etab, cpe, "cpe", s1.id)
        .await
        .unwrap();
    assert!(ent
        .scrutin_clore_for_actor(etab, cpe, "cpe", s1.id)
        .await
        .is_err());
    assert!(
        ent.scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s1.id, d.eleves[5])
            .await
            .is_err(),
        "candidatures closes"
    );

    // Saisies incohérentes refusées ; double saisie par deux personnes ; un écart bloque le calcul.
    assert!(
        ent.scrutin_saisir_for_actor(
            etab,
            dir,
            "direction",
            s1.id,
            1,
            saisie(26, 24, 1, 1, &[(cand[0], 12)])
        )
        .await
        .is_err(),
        "voix ≠ exprimés"
    );
    assert!(
        ent.scrutin_saisir_for_actor(
            etab,
            dir,
            "direction",
            s1.id,
            1,
            saisie(20, 24, 0, 0, &[(cand[0], 24)])
        )
        .await
        .is_err(),
        "votants > inscrits"
    );
    assert!(matches!(
        ent.scrutin_saisir_for_actor(etab, cast.prof.user_id, "prof", s1.id, 1, ok1.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.scrutin_saisir_for_actor(etab, dir, "direction", s1.id, 1, ok1.clone())
        .await
        .unwrap();
    assert!(
        ent.scrutin_saisir_for_actor(etab, dir, "direction", s1.id, 2, ok1.clone())
            .await
            .is_err(),
        "la seconde saisie est d'une autre personne"
    );
    assert!(
        ent.scrutin_calculer_for_actor(etab, dir, "direction", s1.id)
            .await
            .is_err(),
        "une seule saisie"
    );
    let ecart = saisie(
        26,
        24,
        1,
        1,
        &[
            (cand[0], 11),
            (cand[1], 6),
            (cand[2], 3),
            (cand[3], 2),
            (cand[4], 0),
        ],
    );
    assert_eq!(
        ent.scrutin_saisir_for_actor(etab, cpe, "cpe", s1.id, 2, ecart)
            .await
            .unwrap()
            .etat,
        "ecart"
    );
    assert!(
        ent.scrutin_calculer_for_actor(etab, dir, "direction", s1.id)
            .await
            .is_err(),
        "écart bloquant (R-IVD10)"
    );
    assert_eq!(
        ent.scrutin_saisir_for_actor(etab, cpe, "cpe", s1.id, 2, ok1)
            .await
            .unwrap()
            .etat,
        "saisi"
    );

    // Premier tour : le candidat A a 12 voix sur 22 exprimés, majorité absolue ; il reste 3 sièges, second tour.
    let c1 = ent
        .scrutin_calculer_for_actor(etab, dir, "direction", s1.id)
        .await
        .unwrap();
    assert_eq!(c1.etat, "second_tour");
    assert!(
        c1.explication.as_deref().unwrap().contains("CandidatA"),
        "l'explication cite les noms : {:?}",
        c1.explication
    );
    assert!(
        ent.scrutin_proclamer_for_actor(etab, dir, "direction", s1.id)
            .await
            .is_err(),
        "on ne proclame pas un premier tour incomplet"
    );
    let s2 = ent
        .scrutin_second_tour_for_actor(etab, cpe, "cpe", s1.id, j(2026, 10, 9))
        .await
        .unwrap();
    assert_eq!(
        (s2.tour, s2.sieges_titulaires, s2.sieges_suppleants),
        (2, 1, 2)
    );
    let det2 = ent
        .scrutin_detail_for_actor(etab, dir, "direction", s2.id)
        .await
        .unwrap();
    assert_eq!(
        det2.candidats.len(),
        4,
        "les quatre non élus se représentent"
    );
    assert!(
        ent.scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s2.id, d.eleves[0])
            .await
            .is_err(),
        "déjà élu au premier tour"
    );
    let id_de = |nom: &str| {
        det2.candidats
            .iter()
            .find(|c| c.nom.starts_with(nom))
            .unwrap()
            .id
    };
    let (b, c, dd, e) = (
        id_de("CandidatB"),
        id_de("CandidatC"),
        id_de("CandidatD"),
        id_de("CandidatE"),
    );
    ent.scrutin_clore_for_actor(etab, cpe, "cpe", s2.id)
        .await
        .unwrap();
    // Second tour : B et C à égalité de voix et d'âge, D 3, E 1 ; 20 exprimés.
    let t2 = saisie(26, 21, 1, 0, &[(b, 8), (c, 8), (dd, 3), (e, 1)]);
    ent.scrutin_saisir_for_actor(etab, dir, "direction", s2.id, 1, t2.clone())
        .await
        .unwrap();
    ent.scrutin_saisir_for_actor(etab, cpe, "cpe", s2.id, 2, t2)
        .await
        .unwrap();
    let c2 = ent
        .scrutin_calculer_for_actor(etab, dir, "direction", s2.id)
        .await
        .unwrap();
    assert_eq!(c2.etat, "tirage_requis");
    assert!(ent
        .scrutin_proclamer_for_actor(etab, dir, "direction", s2.id)
        .await
        .is_err());
    assert!(
        ent.scrutin_tirer_for_actor(etab, dir, "direction", s2.id, "  ")
            .await
            .is_err(),
        "graine vide"
    );
    let c2 = ent
        .scrutin_tirer_for_actor(etab, dir, "direction", s2.id, "tirage du 9 octobre 2026")
        .await
        .unwrap();
    assert_eq!(c2.etat, "calcule");
    let det = ent
        .scrutin_detail_for_actor(etab, dir, "direction", s2.id)
        .await
        .unwrap();
    let gagnant = det
        .resultats
        .iter()
        .find(|r| r.qualite == "titulaire")
        .unwrap();
    assert!(gagnant.nom.starts_with("CandidatB") || gagnant.nom.starts_with("CandidatC"));
    assert_eq!(
        det.resultats
            .iter()
            .filter(|r| r.qualite == "suppleant")
            .count(),
        2
    );
    // Le tirage est conservé, rejouable et ne se réécrit pas.
    let (nb, graine): (i64, String) = sqlx::query_as(
        "SELECT count(*), min(graine) FROM ent_scrutin_tirage WHERE scrutin_id = $1",
    )
    .bind(s2.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((nb, graine.as_str()), (2, "tirage du 9 octobre 2026"));
    assert!(
        sqlx::query("UPDATE ent_scrutin_tirage SET rang = 9 WHERE scrutin_id = $1")
            .bind(s2.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_scrutin_resultat WHERE scrutin_id = $1")
            .bind(s2.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Proclamation : sièges et mandats créés ; A et le gagnant du tirage titulaires ; l'autre ex æquo suppléant n° 1.
    let p = ent
        .scrutin_proclamer_for_actor(etab, cpe, "cpe", s2.id)
        .await
        .unwrap();
    let pv = ent
        .scrutin_pv_for_actor(etab, cpe, "cpe", s2.id)
        .await
        .unwrap();
    assert!(
        pv.contains("PROCÈS-VERBAL") && pv.contains("Titulaire"),
        "{pv}"
    );
    assert_eq!(p.etat, "proclame");
    assert!(
        ent.scrutin_proclamer_for_actor(etab, cpe, "cpe", s2.id)
            .await
            .is_err(),
        "une seule proclamation"
    );
    assert!(
        sqlx::query("UPDATE ent_scrutin SET etat = 'calcule' WHERE id = $1")
            .bind(s2.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "proclamé = figé"
    );
    let del = ent
        .instances_delegues(etab, d.classe, domain_eleve::horloge::jour_paris())
        .await
        .unwrap();
    let vue: Vec<(String, i32, String)> = del
        .iter()
        .map(|x| (x.qualite.clone(), x.rang, x.nom.clone()))
        .collect();
    assert_eq!(vue.len(), 4, "{vue:?}");
    assert_eq!((vue[0].0.as_str(), vue[0].1), ("titulaire", 1));
    assert!(vue[0].2.starts_with("CandidatA"));
    assert_eq!((vue[1].0.as_str(), vue[1].1), ("titulaire", 2));
    assert_eq!(
        (vue[2].0.as_str(), vue[2].1, vue[3].0.as_str(), vue[3].1),
        ("suppleant", 1, "suppleant", 2)
    );
    assert!(
        vue[3].2.starts_with("CandidatD"),
        "suppléant n° 2 : D (3 voix) : {vue:?}"
    );
    let noms_bc: Vec<&str> = vec![&vue[1].2, &vue[2].2];
    assert!(
        noms_bc.iter().any(|n| n.starts_with("CandidatB"))
            && noms_bc.iter().any(|n| n.starts_with("CandidatC"))
    );
    // Les mandats portent leur scrutin ; la composition de l'assemblée les voit.
    let lies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_mandat WHERE scrutin_id = $1 AND fondement = 'election'",
    )
    .bind(s2.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lies, 4);
    let bornes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_mandat WHERE scrutin_id = $1 AND au_prevu IS NOT NULL",
    )
    .bind(s2.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(bornes, 4, "le mandat s'arrête avec l'année scolaire");
    let compo = ent
        .instance_composition_for_actor(
            etab,
            dir,
            "direction",
            d.ag,
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .unwrap();
    assert!(compo.complete, "quatre sièges, quatre mandats");
    assert_eq!(
        ent.delegues_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            d.classe,
            domain_eleve::horloge::jour_paris()
        )
        .await
        .unwrap()
        .len(),
        4
    );
    assert!(matches!(
        ent.delegues_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            d.classe,
            domain_eleve::horloge::jour_paris()
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Campagne (grille des classes) : les deux tours de la classe, dans l'ordre, avec le libellé de la classe ; fermée aux familles.
    let camp = ent
        .scrutins_liste_for_actor(etab, cast.prof.user_id, "prof", d.ag)
        .await
        .unwrap();
    assert_eq!(
        camp.iter().map(|l| l.scrutin.tour).collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert!(camp
        .iter()
        .all(|l| l.classe_libelle == "6A" && l.scrutin.classe_id == d.classe));
    assert!(camp.iter().all(|l| l.candidats > 0));
    assert!(ent
        .scrutins_liste_for_actor(etab, cast.prof.user_id, "prof", Uuid::new_v4())
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        ent.scrutins_liste_for_actor(etab, cast.parent_lea.user_id, "parent", d.ag)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn aucun_candidat_est_une_carence_et_un_candidat_unique_est_elu_s_il_a_la_majorite() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let d = decor(
        &ent,
        etab,
        dir,
        [
            j(2014, 2, 1),
            j(2014, 3, 1),
            j(2014, 4, 1),
            j(2014, 5, 1),
            j(2014, 6, 1),
            j(2014, 7, 1),
        ],
    )
    .await;
    // Candidat unique (CIV-34), 1 titulaire et pas de suppléant : majorité absolue, élu au premier tour, scrutin pourvu.
    let s = ent
        .scrutin_ouvrir_for_actor(
            etab,
            cpe,
            "cpe",
            OuvrirScrutin {
                instance_id: d.ag,
                classe_id: d.classe,
                sieges_titulaires: 1,
                sieges_suppleants: 0,
                date_scrutin: j(2026, 10, 2),
            },
        )
        .await
        .unwrap();
    let c = ent
        .scrutin_candidat_deposer_for_actor(etab, cpe, "cpe", s.id, d.eleves[0])
        .await
        .unwrap()
        .id;
    ent.scrutin_clore_for_actor(etab, cpe, "cpe", s.id)
        .await
        .unwrap();
    let r = saisie(26, 20, 4, 0, &[(c, 16)]);
    ent.scrutin_saisir_for_actor(etab, dir, "direction", s.id, 1, r.clone())
        .await
        .unwrap();
    ent.scrutin_saisir_for_actor(etab, cpe, "cpe", s.id, 2, r)
        .await
        .unwrap();
    assert_eq!(
        ent.scrutin_calculer_for_actor(etab, dir, "direction", s.id)
            .await
            .unwrap()
            .etat,
        "calcule"
    );
    ent.scrutin_proclamer_for_actor(etab, dir, "direction", s.id)
        .await
        .unwrap();
    assert_eq!(
        ent.instances_delegues(etab, d.classe, domain_eleve::horloge::jour_paris())
            .await
            .unwrap()
            .len(),
        1
    );

    // Autre classe sans aucun candidat : carence, sièges vacants visibles dans la composition.
    let d2 = decor(
        &ent,
        etab,
        dir,
        [
            j(2014, 2, 1),
            j(2014, 3, 1),
            j(2014, 4, 1),
            j(2014, 5, 1),
            j(2014, 6, 1),
            j(2014, 7, 1),
        ],
    )
    .await;
    let s = ent
        .scrutin_ouvrir_for_actor(
            etab,
            cpe,
            "cpe",
            OuvrirScrutin {
                instance_id: d2.ag,
                classe_id: d2.classe,
                sieges_titulaires: 2,
                sieges_suppleants: 1,
                date_scrutin: j(2026, 10, 2),
            },
        )
        .await
        .unwrap();
    ent.scrutin_clore_for_actor(etab, cpe, "cpe", s.id)
        .await
        .unwrap();
    let r = saisie(26, 0, 0, 0, &[]);
    ent.scrutin_saisir_for_actor(etab, dir, "direction", s.id, 1, r.clone())
        .await
        .unwrap();
    ent.scrutin_saisir_for_actor(etab, cpe, "cpe", s.id, 2, r)
        .await
        .unwrap();
    assert_eq!(
        ent.scrutin_calculer_for_actor(etab, dir, "direction", s.id)
            .await
            .unwrap()
            .etat,
        "calcule"
    );
    ent.scrutin_proclamer_for_actor(etab, dir, "direction", s.id)
        .await
        .unwrap();
    let compo = ent
        .instance_composition_for_actor(
            etab,
            dir,
            "direction",
            d2.ag,
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .unwrap();
    assert_eq!(
        (compo.vacants, compo.complete),
        (2, false),
        "deux sièges de titulaire vacants"
    );
}

#[tokio::test]
async fn la_campagne_ouvre_en_un_geste_les_classes_sans_scrutin() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let d = decor(&ent, etab, dir, [j(2014, 2, 1); 6]).await;
    let campagne = || crate::elections_dem1::OuvrirCampagne {
        instance_id: d.ag,
        sieges_titulaires: 2,
        sieges_suppleants: 2,
        date_scrutin: j(2026, 10, 2),
    };
    assert!(matches!(
        ent.scrutins_campagne_ouvrir_for_actor(etab, cast.prof.user_id, "prof", campagne())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.scrutins_campagne_ouvrir_for_actor(etab, cpe, "cpe", campagne())
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.scrutins_campagne_ouvrir_for_actor(etab, cpe, "cpe", campagne())
            .await
            .unwrap(),
        0,
        "rien à rouvrir"
    );
}
