//! Socle 46, lot DEM0 : référentiel des types, instances, sièges, mandats saisis. Tests contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.
//!
//! IVD-100 (référentiel en lecture seule, règles non vérifiées jamais déduites), IVD-101 (un exemplaire par année),
//! IVD-103 et IVD-115 (composition et vacances), IVD-104 (élu sans PV refusé, siège occupé refusé), IVD-105 et IVD-106
//! (clôture unique, remplacement atomique, aucun mandat supprimé ni réécrit), `mandats.saisir` réservé aux élèves.

use super::*;
use crate::instances_dem0::{
    AjouterSiege, CloreMandat, CreerInstance, RemplacerMandat, SaisirMandat,
};
use crate::tests_evaluations::labo;
use chrono::NaiveDate;
use uuid::Uuid;

fn j(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// Une année neuve (libellé unique) : une instance de type réglementaire n'a qu'un exemplaire par année, un test rejoué
/// sur la même base ne doit donc pas entrer en conflit avec le précédent.
async fn annee_neuve(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, DATE '2026-09-01', DATE '2027-08-31')")
        .bind(id)
        .bind(etab)
        .bind(format!("DEM0-{id}"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

async fn personne(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1, $2, $3, 'Test')",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

/// La personne qui représente un élève (élève majeur ou délégué) : celle du labo si elle existe, sinon créée.
async fn personne_eleve(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    if let Some((id,)) = sqlx::query_as::<_, (Uuid,)>(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap()
    {
        return id;
    }
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id) VALUES ($1, $2, 'Délégué', $3)")
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

fn siege(college: &str) -> AjouterSiege {
    AjouterSiege {
        college_code: Some(college.into()),
        qualite: None,
        titulaire_siege_id: None,
        voix: None,
        libelle: None,
    }
}

fn mandat(
    siege: Uuid,
    personne: Uuid,
    fondement: &str,
    du: NaiveDate,
    piece: Option<Uuid>,
) -> SaisirMandat {
    SaisirMandat {
        siege_id: siege,
        personne_id: personne,
        fondement: fondement.into(),
        du,
        au_prevu: None,
        designant: None,
        piece_id: piece,
    }
}

#[tokio::test]
async fn le_referentiel_se_lit_ne_se_reecrit_pas_et_ne_devine_aucune_regle() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    for (user, role) in [(dir, "direction"), (prof, "prof")] {
        let t = ent
            .instances_types_for_actor(etab, user, role)
            .await
            .unwrap_or_else(|e| panic!("{role} : {e:?}"));
        let ca = t
            .iter()
            .find(|x| x.code == "ca")
            .expect("le CA est au référentiel");
        let r = ca.regle.as_ref().unwrap();
        assert_eq!(
            (
                r.quorum_mode.as_str(),
                r.delai_convocation_jours,
                r.delai_urgence_jours
            ),
            ("majorite_en_exercice", Some(8), Some(1))
        );
        assert_eq!(
            (
                r.seconde_conv_min_jours,
                r.seconde_conv_max_jours,
                r.seances_min_par_an
            ),
            (Some(5), Some(8), Some(3))
        );
        assert_eq!(r.vote_secret_sur_demande, Some(true));
        assert_eq!(
            r.distance_autorisee, None,
            "visioconférence du CA non confirmée : jamais déduite"
        );
        assert!(ca
            .colleges
            .iter()
            .any(|c| c.code == "parents" && c.voix == "deliberative"));
        assert!(ca
            .colleges
            .iter()
            .any(|c| c.code == "invite" && c.voix == "consultative"));
        // Une règle non vérifiée reste « non définie » : la conseil d'établissement du privé n'a pas de quorum codé.
        let ce = t
            .iter()
            .find(|x| x.code == "conseil_etablissement")
            .unwrap();
        assert_eq!(ce.regle.as_ref().unwrap().quorum_mode, "non_defini");
        assert!(!ce.verifie);
    }
    for (user, role) in [(cast.parent_lea.user_id, "parent")] {
        let r = ent.instances_types_for_actor(etab, user, role).await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
    }
    for sql in [
        "UPDATE ref_instance_type SET libelle = 'x'",
        "DELETE FROM ref_instance_college",
        "UPDATE ref_instance_regle SET quorum_mode = 'aucun'",
        "DELETE FROM ref_scrutin_mode",
    ] {
        assert!(
            sqlx::query(sql).execute(ent.pool_verif()).await.is_err(),
            "{sql}"
        );
    }
}

#[tokio::test]
async fn parcours_instance_sieges_mandats_composition_et_quorum() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let annee = annee_neuve(&ent, etab).await;
    let creer = |type_code: Option<&str>, libelle: Option<&str>| CreerInstance {
        type_code: type_code.map(str::to_string),
        libelle: libelle.map(str::to_string),
        annee_id: annee,
        du: j(2026, 9, 1),
        au: None,
    };

    // Seule la gestion crée une instance ; un type inconnu et une libre sans libellé sont refusés.
    assert!(matches!(
        ent.instance_creer_for_actor(etab, prof, "prof", creer(Some("ca"), None))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .instance_creer_for_actor(etab, dir, "direction", creer(Some("inconnu"), None))
        .await
        .is_err());
    assert!(ent
        .instance_creer_for_actor(etab, dir, "direction", creer(None, None))
        .await
        .is_err());
    let ca = ent
        .instance_creer_for_actor(etab, dir, "direction", creer(Some("ca"), None))
        .await
        .unwrap();
    assert_eq!(ca.libelle, "Conseil d'administration de l'EPLE");
    // Un seul CA par année.
    assert!(ent
        .instance_creer_for_actor(etab, dir, "direction", creer(Some("ca"), None))
        .await
        .is_err());
    // Une instance libre n'a pas de collège.
    let libre = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            creer(None, Some("Commission des menus")),
        )
        .await
        .unwrap();
    assert!(libre.type_code.is_none());
    assert!(ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", libre.id, siege("parents"))
        .await
        .is_err());

    // Sièges : collège du type obligatoire ; suppléant lié à un titulaire.
    assert!(ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", ca.id, siege("inexistant"))
        .await
        .is_err());
    let s1 = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", ca.id, siege("parents"))
        .await
        .unwrap();
    let s2 = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", ca.id, siege("parents"))
        .await
        .unwrap();
    let s3 = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", ca.id, siege("personnels_atss"))
        .await
        .unwrap();
    let inv = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", ca.id, siege("invite"))
        .await
        .unwrap();
    assert_eq!(
        (s1.rang, s2.rang, s3.rang, inv.voix.as_str()),
        (1, 2, 1, "consultative")
    );
    let supp = AjouterSiege {
        qualite: Some("suppleant".into()),
        titulaire_siege_id: Some(s1.id),
        ..siege("parents")
    };
    let sp1 = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", ca.id, supp.clone())
        .await
        .unwrap();
    assert_eq!(sp1.titulaire_siege_id, Some(s1.id));
    assert!(
        ent.instance_siege_ajouter_for_actor(
            etab,
            dir,
            "direction",
            ca.id,
            AjouterSiege {
                titulaire_siege_id: None,
                ..supp
            }
        )
        .await
        .is_err(),
        "suppléant sans titulaire"
    );

    // Mandats : un élu sans PV est refusé ; avec PV il est accepté ; le siège occupé est refusé.
    let (p1, p2, p3) = (
        personne(&ent, etab, "Parent A").await,
        personne(&ent, etab, "Parent B").await,
        personne(&ent, etab, "Agent C").await,
    );
    let rejet = ent
        .mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            mandat(s1.id, p1, "election", j(2026, 10, 15), None),
        )
        .await;
    assert!(rejet.is_err(), "élu sans procès-verbal");
    let m1 = ent
        .mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            mandat(s1.id, p1, "election", j(2026, 10, 15), Some(Uuid::new_v4())),
        )
        .await
        .unwrap();
    assert_eq!(
        (m1.fondement.as_str(), m1.qualite.as_str()),
        ("election", "titulaire")
    );
    let conflit = ent
        .mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            mandat(s1.id, p2, "designation", j(2026, 11, 1), None),
        )
        .await;
    assert!(conflit.is_err(), "siège déjà occupé");
    ent.mandat_saisir_for_actor(
        etab,
        dir,
        "direction",
        mandat(s3.id, p3, "de_droit", j(2026, 9, 1), None),
    )
    .await
    .unwrap();

    // Composition : 3 titulaires délibératifs (parents ×2, atss ×1) + 1 invité ; 2 pourvus parmi les délibératifs.
    let c = ent
        .instance_composition_for_actor(etab, prof, "prof", ca.id, j(2026, 11, 2))
        .await
        .unwrap();
    assert_eq!(c.en_exercice_deliberatif, 2);
    assert_eq!(
        c.vacants, 2,
        "un parent et l'invité ; le suppléant vacant n'est pas une vacance"
    );
    assert!(!c.complete);
    let parents = c
        .par_college
        .iter()
        .find(|x| x.college_code.as_deref() == Some("parents"))
        .unwrap();
    assert_eq!(
        (parents.sieges, parents.pourvus, parents.vacants),
        (2, 1, 1)
    );
    assert!(c
        .lignes
        .iter()
        .any(|l| l.personne_nom.as_deref() == Some("Parent A Test")));
    // Avant le début du mandat d'élu, le siège est vacant.
    let avant = ent
        .instance_composition_for_actor(etab, dir, "direction", ca.id, j(2026, 10, 1))
        .await
        .unwrap();
    assert_eq!(avant.en_exercice_deliberatif, 1);

    // Quorum : majorité des membres en exercice ; une instance libre n'a aucun quorum déduit.
    let q = ent
        .instances_regle_quorum(etab, ca.id, j(2026, 11, 2))
        .await
        .unwrap();
    assert_eq!(
        (q.quorum_mode.as_str(), q.en_exercice, q.quorum_requis),
        ("majorite_en_exercice", 2, Some(2))
    );
    let ql = ent
        .instances_regle_quorum(etab, libre.id, j(2026, 11, 2))
        .await
        .unwrap();
    assert_eq!(
        (ql.quorum_mode.as_str(), ql.quorum_requis),
        ("non_defini", None)
    );

    // Remplacement : l'ancien est clos « remplacement » la veille, le nouveau ouvre le même jour, atomiquement.
    let m2 = ent
        .mandat_remplacer_for_actor(
            etab,
            dir,
            "direction",
            m1.id,
            RemplacerMandat {
                personne_id: p2,
                fondement: "election".into(),
                a_partir_du: j(2027, 1, 10),
                au_prevu: None,
                designant: None,
                piece_id: Some(Uuid::new_v4()),
            },
        )
        .await
        .unwrap();
    assert_eq!(m2.siege_id, s1.id);
    let anciens = ent
        .instances_mandats_de(etab, p1, j(2027, 1, 9))
        .await
        .unwrap();
    assert_eq!(anciens.len(), 1, "encore en cours la veille");
    assert!(
        ent.instances_mandats_de(etab, p1, j(2027, 1, 10))
            .await
            .unwrap()
            .is_empty(),
        "clos à la date du remplacement"
    );
    assert_eq!(
        ent.instances_mandats_de(etab, p2, j(2027, 1, 10))
            .await
            .unwrap()
            .len(),
        1
    );
    let cl: (Option<String>, Option<Uuid>) = sqlx::query_as("SELECT motif_cloture, remplace_mandat_id FROM ent_mandat WHERE id = $1 OR id = $2 ORDER BY du LIMIT 1")
        .bind(m1.id)
        .bind(m2.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(cl.0.as_deref(), Some("remplacement"));
    // Un mandat clos ne se clôt pas deux fois ; le remplacement n'est pas un motif manuel.
    let deux = ent
        .mandat_clore_for_actor(
            etab,
            dir,
            "direction",
            m1.id,
            CloreMandat {
                clos_le: j(2027, 2, 1),
                motif: "fin".into(),
            },
        )
        .await;
    assert!(deux.is_err());
    let motif = ent
        .mandat_clore_for_actor(
            etab,
            dir,
            "direction",
            m2.id,
            CloreMandat {
                clos_le: j(2027, 2, 1),
                motif: "remplacement".into(),
            },
        )
        .await;
    assert!(motif.is_err());
    let clos = ent
        .mandat_clore_for_actor(
            etab,
            dir,
            "direction",
            m2.id,
            CloreMandat {
                clos_le: j(2027, 2, 1),
                motif: "demission".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(clos.motif_cloture.as_deref(), Some("demission"));

    // Jamais supprimé ni réécrit.
    for sql in [
        "DELETE FROM ent_mandat WHERE id = $1",
        "UPDATE ent_mandat SET personne_id = personne_id, fondement = 'designation' WHERE id = $1",
        "UPDATE ent_mandat SET clos_le = DATE '2030-01-01' WHERE id = $1",
    ] {
        assert!(
            sqlx::query(sql)
                .bind(m2.id)
                .execute(ent.pool_verif())
                .await
                .is_err(),
            "{sql}"
        );
    }
    // Le chevauchement est refusé par la base elle-même, hors de l'application.
    let direct = sqlx::query(
        "INSERT INTO ent_mandat (id, etablissement_id, instance_id, siege_id, personne_id, fondement, du, saisi_par)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'designation', DATE '2026-12-01', $5)",
    )
    .bind(etab)
    .bind(ca.id)
    .bind(s3.id)
    .bind(p1)
    .bind(dir)
    .execute(ent.pool_verif())
    .await;
    assert!(direct.is_err(), "deux mandats sur un siège pris");

    // Les instances de l'année se listent (lecture seule du personnel).
    let liste = ent
        .instances_liste_for_actor(etab, prof, "prof", annee)
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    // L'année courante est lisible du personnel (point d'entrée des écrans) ; aucune écriture ni fuite vers les familles.
    assert!(ent
        .instances_annee_courante_for_actor(etab, prof, "prof")
        .await
        .is_ok());
    assert!(matches!(
        ent.instances_annee_courante_for_actor(etab, Uuid::new_v4(), "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn la_vie_scolaire_ne_saisit_que_les_mandats_d_eleves() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let annee = annee_neuve(&ent, etab).await;
    let cvl = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("cvl".into()),
                libelle: None,
                annee_id: annee,
                du: j(2026, 9, 1),
                au: None,
            },
        )
        .await
        .unwrap();
    let s_eleve = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", cvl.id, siege("eleves"))
        .await
        .unwrap();
    let s_adulte = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", cvl.id, siege("adultes"))
        .await
        .unwrap();
    let delegue = personne_eleve(&ent, etab, cast.eleve_lea_id).await;
    let adulte = personne(&ent, etab, "Adulte").await;

    // La CPE saisit et clôt le mandat d'un élève, jamais celui d'un adulte ; elle ne crée pas d'instance.
    let m = ent
        .mandat_saisir_for_actor(
            etab,
            cpe,
            "cpe",
            mandat(
                s_eleve.id,
                delegue,
                "election",
                j(2026, 10, 1),
                Some(Uuid::new_v4()),
            ),
        )
        .await
        .unwrap();
    assert_eq!(m.college_code.as_deref(), Some("eleves"));
    assert!(matches!(
        ent.mandat_saisir_for_actor(
            etab,
            cpe,
            "cpe",
            mandat(s_adulte.id, adulte, "designation", j(2026, 10, 1), None)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.mandat_clore_for_actor(
        etab,
        cpe,
        "cpe",
        m.id,
        CloreMandat {
            clos_le: j(2026, 12, 1),
            motif: "perte_qualite".into(),
        },
    )
    .await
    .unwrap();
    let adulte_m = ent
        .mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            mandat(s_adulte.id, adulte, "designation", j(2026, 10, 1), None),
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.mandat_clore_for_actor(
            etab,
            cpe,
            "cpe",
            adulte_m.id,
            CloreMandat {
                clos_le: j(2026, 12, 1),
                motif: "fin".into()
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.instance_creer_for_actor(
            etab,
            cpe,
            "cpe",
            CreerInstance {
                type_code: None,
                libelle: Some("x".into()),
                annee_id: annee,
                du: j(2026, 9, 1),
                au: None
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Les mandats d'un élu connecté : l'élève lit les siens sans droit de personnel (aucune donnée d'autrui).
    assert!(ent
        .mes_mandats_for_actor(etab, cast.parent_lea.user_id, j(2026, 10, 2))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn une_personne_se_cherche_et_ne_cumule_pas_deux_sieges_d_une_instance() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let annee = annee_neuve(&ent, etab).await;
    let inst = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("ca".into()),
                libelle: None,
                annee_id: annee,
                du: j(2026, 9, 1),
                au: None,
            },
        )
        .await
        .unwrap();
    let a = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", inst.id, siege("parents"))
        .await
        .unwrap();
    let b = ent
        .instance_siege_ajouter_for_actor(etab, dir, "direction", inst.id, siege("parents"))
        .await
        .unwrap();
    let marque = format!("Zed{}", &Uuid::new_v4().simple().to_string()[..8]);
    let p = personne(&ent, etab, &marque).await;
    let trouves = ent
        .instances_personnes_chercher_for_actor(etab, dir, "direction", &marque)
        .await
        .unwrap();
    assert_eq!(trouves.len(), 1);
    assert_eq!(
        (trouves[0].personne_id, trouves[0].sorte.as_str()),
        (Some(p), "adulte")
    );
    assert!(
        ent.instances_personnes_chercher_for_actor(etab, dir, "direction", "%")
            .await
            .is_err(),
        "un joker seul ne liste pas tout le monde"
    );
    assert!(ent
        .instances_personnes_chercher_for_actor(etab, prof, "prof", &marque)
        .await
        .is_err());

    let du = j(2026, 10, 1);
    ent.mandat_saisir_for_actor(
        etab,
        dir,
        "direction",
        mandat(a.id, p, "designation", du, None),
    )
    .await
    .unwrap();
    let e = ent
        .mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            mandat(b.id, p, "designation", du, None),
        )
        .await;
    assert!(
        e.is_err(),
        "deux sièges de la même instance pour une personne : refusé"
    );
}
