//! Socle 26, lot B5 : fonds social et fonds des cantines. Tests d'attaque contre la base locale de test (feature `labo`).

use super::*;
use crate::bourses_b5::{
    AccorderDemande, AjouterMembre, AjusterPlafond, CreerFonds, DeposerDemande,
    EnregistrerDeliberation, GesteVersion, MotiverDemande,
};
use crate::service::PgEnt;
use crate::tests_evaluations::labo;
use uuid::Uuid;

fn fonds(annee: &str, nature: &str, plafond: i64) -> CreerFonds {
    CreerFonds {
        annee_scolaire: annee.into(),
        nature: nature.into(),
        libelle: format!("Fonds {nature}"),
        plafond_annuel_centimes: plafond,
    }
}

fn annee_libre() -> String {
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000; // année valide : 1990..=2200 (annee_scolaire_valide)
    format!("{n}-{}", n + 1)
}

async fn deposer(
    ent: &PgEnt,
    etab: Uuid,
    acteur: Uuid,
    fonds_id: Uuid,
    eleve: Uuid,
    cible: &str,
    montant: i64,
) -> Result<crate::bourses_b5::DemandeVue, EntDbError> {
    ent.bourses_fonds_demande_deposer_for_actor(
        etab,
        acteur,
        "compta",
        DeposerDemande {
            fonds_id,
            eleve_id: eleve,
            cible: cible.into(),
            montant_demande_centimes: montant,
        },
    )
    .await
}

#[tokio::test]
async fn le_fonds_tient_son_plafond_la_commission_ne_voit_pas_l_eleve_et_chaque_geste_est_garde() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let annee = annee_libre();

    // Droit : ni la famille ni le professeur ne gèrent un fonds.
    assert!(matches!(
        ent.bourses_fonds_creer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            fonds(&annee, "social", 100_000)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Entrées invalides.
    for (a, n, p) in [
        ("2026/2027", "social", 1000),
        (annee.as_str(), "mystere", 1000),
        (annee.as_str(), "social", 0),
    ] {
        assert!(matches!(
            ent.bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(a, n, p))
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    let social = ent
        .bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "social", 100_000))
        .await
        .unwrap();
    assert_eq!(
        (social.reste_centimes, social.nature_libelle.as_str()),
        (100_000, "Fonds social")
    );
    assert!(matches!(
        ent.bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "social", 5))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let cantine = ent
        .bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "cantine", 50_000))
        .await
        .unwrap();

    // Le fonds des cantines ne finance que la restauration.
    assert!(matches!(
        deposer(
            &ent,
            etab,
            compta,
            cantine.id,
            cast.eleve_lea_id,
            "voyage",
            1000
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    deposer(
        &ent,
        etab,
        compta,
        cantine.id,
        cast.eleve_lea_id,
        "restauration",
        1000,
    )
    .await
    .unwrap();

    // Dépôt : cible et montant bornés ; une seule demande en attente par élève et par fonds.
    assert!(matches!(
        deposer(
            &ent,
            etab,
            compta,
            social.id,
            cast.eleve_lea_id,
            "yacht",
            1000
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        deposer(
            &ent,
            etab,
            compta,
            social.id,
            cast.eleve_lea_id,
            "internat",
            0
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let d1 = deposer(
        &ent,
        etab,
        compta,
        social.id,
        cast.eleve_lea_id,
        "internat",
        70_000,
    )
    .await
    .unwrap();
    assert!(d1.reference.starts_with("FS-") && d1.reference.len() == 13);
    assert!(matches!(
        deposer(
            &ent,
            etab,
            compta,
            social.id,
            cast.eleve_lea_id,
            "scolarite",
            100
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let d2 = deposer(
        &ent,
        etab,
        compta,
        social.id,
        cast.eleve_tom_id,
        "scolarite",
        60_000,
    )
    .await
    .unwrap();

    // Pas d'accord sans passage en commission ; version lue obligatoire.
    let accord = |version, m| AccorderDemande {
        version,
        montant_accorde_centimes: m,
    };
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(
            etab,
            compta,
            "compta",
            d1.id,
            accord(1, 1000)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            d1.id,
            GesteVersion { version: 9 }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let d1 = ent
        .bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            d1.id,
            GesteVersion { version: 1 },
        )
        .await
        .unwrap();
    let d2 = ent
        .bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            d2.id,
            GesteVersion { version: 1 },
        )
        .await
        .unwrap();

    // La commission ne lit ni l'élève ni son nom : la sérialisation ne contient aucune identité.
    let vue = ent
        .bourses_fonds_commission_for_actor(etab, compta, "compta", social.id, None)
        .await
        .unwrap();
    assert_eq!(vue.len(), 2);
    let texte = serde_json::to_string(&vue).unwrap();
    for interdit in [
        "eleve",
        "nom",
        "prenom",
        &cast.eleve_lea_id.to_string(),
        &cast.eleve_tom_id.to_string(),
    ] {
        assert!(
            !texte.contains(interdit),
            "la vue de la commission ne doit pas contenir « {interdit} »"
        );
    }
    // Droit de lecture de la commission : jamais la famille.
    assert!(matches!(
        ent.bourses_fonds_commission_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            social.id,
            None
        )
        .await,
        Err(EntDbError::Forbidden)
    ));

    // Accord : jamais plus que demandé ; plafond tenu (70 000 accordés, 60 000 demandés mais 30 000 de reste).
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(
            etab,
            compta,
            "compta",
            d1.id,
            accord(2, 70_001)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let d1 = ent
        .bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d1.id, accord(2, 70_000))
        .await
        .unwrap();
    assert_eq!(
        (d1.statut.as_str(), d1.montant_accorde_centimes),
        ("accordee", Some(70_000))
    );
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(
            etab,
            compta,
            "compta",
            d2.id,
            accord(2, 60_000)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // La base refuse aussi, sans passer par le service.
    assert!(sqlx::query("UPDATE brs_fonds_demande SET statut = 'accordee', montant_accorde_centimes = 60000, decide_par = $2, decide_le = now(), version = version + 1 WHERE id = $1")
        .bind(d2.id).bind(compta).execute(ent.pool_verif()).await.is_err());
    let d2 = ent
        .bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d2.id, accord(2, 30_000))
        .await
        .unwrap();
    assert_eq!(d2.montant_accorde_centimes, Some(30_000));
    let f = ent
        .bourses_fonds_for_actor(etab, compta, "compta")
        .await
        .unwrap()
        .into_iter()
        .find(|f| f.id == social.id)
        .unwrap();
    assert_eq!(
        (f.accorde_centimes, f.reste_centimes, f.en_attente_centimes),
        (100_000, 0, 0)
    );

    // Le plafond ne descend pas sous l'accordé, il peut monter.
    assert!(matches!(
        ent.bourses_fonds_plafond_for_actor(
            etab,
            compta,
            "compta",
            social.id,
            AjusterPlafond {
                plafond_annuel_centimes: 99_999
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(
        sqlx::query("UPDATE brs_fonds SET plafond_annuel_centimes = 1 WHERE id = $1")
            .bind(social.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert_eq!(
        ent.bourses_fonds_plafond_for_actor(
            etab,
            compta,
            "compta",
            social.id,
            AjusterPlafond {
                plafond_annuel_centimes: 120_000
            }
        )
        .await
        .unwrap()
        .reste_centimes,
        20_000
    );

    // Une demande décidée ne change plus ; refus et annulation exigent un motif codé connu.
    assert!(matches!(
        ent.bourses_fonds_demande_annuler_for_actor(
            etab,
            compta,
            "compta",
            d1.id,
            MotiverDemande {
                version: 3,
                motif_code: "doublon".into()
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let d3 = deposer(
        &ent,
        etab,
        compta,
        social.id,
        cast.eleve_lea_id,
        "autre",
        5_000,
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.bourses_fonds_demande_refuser_for_actor(
            etab,
            compta,
            "compta",
            d3.id,
            MotiverDemande {
                version: 1,
                motif_code: "trop riche".into()
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let d3 = ent
        .bourses_fonds_demande_refuser_for_actor(
            etab,
            compta,
            "compta",
            d3.id,
            MotiverDemande {
                version: 1,
                motif_code: "plafond_du_fonds".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (d3.statut.as_str(), d3.motif_libelle.as_deref()),
        ("refusee", Some("Plafond du fonds atteint"))
    );

    // Historique en ajout seul ; aucune suppression.
    let h = ent
        .bourses_fonds_demande_historique_for_actor(etab, compta, "compta", d1.id)
        .await
        .unwrap();
    assert_eq!(
        h.iter().map(|x| x.geste.as_str()).collect::<Vec<_>>(),
        ["depot", "commission", "accord"]
    );
    assert!(
        sqlx::query("DELETE FROM brs_fonds_historique WHERE demande_id = $1")
            .bind(d1.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM brs_fonds_demande WHERE id = $1")
        .bind(d1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query("DELETE FROM brs_fonds WHERE id = $1")
        .bind(social.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn le_fonds_des_cantines_n_accorde_rien_sans_deliberation_du_conseil_d_administration() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let annee = annee_libre();
    let cantine = ent
        .bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "cantine", 50_000))
        .await
        .unwrap();
    let social = ent
        .bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "social", 50_000))
        .await
        .unwrap();
    let delib = |numero: &str, vote: i64| EnregistrerDeliberation {
        numero: numero.into(),
        seance_le: chrono::NaiveDate::from_ymd_opt(2026, 11, 20).unwrap(),
        plafond_vote_centimes: vote,
    };

    // Droit : jamais la famille ; entrées invalides ; fonds inconnu.
    assert!(matches!(
        ent.bourses_fonds_deliberation_enregistrer_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            cantine.id,
            delib("CA-1", 50_000)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.bourses_fonds_deliberations_for_actor(
            etab,
            cast.parent_lea.user_id,
            "parent",
            cantine.id
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    for (n, v) in [("", 50_000), ("CA-1\nX", 50_000), ("CA-1", 0)] {
        assert!(matches!(
            ent.bourses_fonds_deliberation_enregistrer_for_actor(
                etab,
                compta,
                "compta",
                cantine.id,
                delib(n, v)
            )
            .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    assert!(matches!(
        ent.bourses_fonds_deliberation_enregistrer_for_actor(
            etab,
            compta,
            "compta",
            Uuid::new_v4(),
            delib("CA-1", 50_000)
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));

    // Sans délibération : demande déposée et passée en commission, mais accord refusé (service puis base).
    let d = deposer(
        &ent,
        etab,
        compta,
        cantine.id,
        cast.eleve_lea_id,
        "restauration",
        20_000,
    )
    .await
    .unwrap();
    let d = ent
        .bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            GesteVersion { version: 1 },
        )
        .await
        .unwrap();
    let accord = AccorderDemande {
        version: 2,
        montant_accorde_centimes: 20_000,
    };
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d.id, accord.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(sqlx::query("UPDATE brs_fonds_demande SET statut = 'accordee', montant_accorde_centimes = 20000, decide_par = $2, decide_le = now(), version = version + 1 WHERE id = $1")
        .bind(d.id).bind(compta).execute(ent.pool_verif()).await.is_err());

    // Une délibération trop basse ne couvre pas le plafond ; une délibération qui le couvre débloque l'accord.
    ent.bourses_fonds_deliberation_enregistrer_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        delib("CA-1", 30_000),
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d.id, accord.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(matches!(
        ent.bourses_fonds_deliberation_enregistrer_for_actor(
            etab,
            compta,
            "compta",
            cantine.id,
            delib("CA-1", 60_000)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    let v = ent
        .bourses_fonds_deliberation_enregistrer_for_actor(
            etab,
            compta,
            "compta",
            cantine.id,
            delib("CA-2", 50_000),
        )
        .await
        .unwrap();
    assert_eq!(
        (v.numero.as_str(), v.plafond_vote_centimes),
        ("CA-2", 50_000)
    );
    let d = ent
        .bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d.id, accord)
        .await
        .unwrap();
    assert_eq!(d.statut, "accordee");

    // Monter le plafond au-delà du vote bloque les accords suivants jusqu'à une nouvelle délibération.
    ent.bourses_fonds_plafond_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        AjusterPlafond {
            plafond_annuel_centimes: 80_000,
        },
    )
    .await
    .unwrap();
    let d2 = deposer(
        &ent,
        etab,
        compta,
        cantine.id,
        cast.eleve_tom_id,
        "restauration",
        5_000,
    )
    .await
    .unwrap();
    let d2 = ent
        .bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            d2.id,
            GesteVersion { version: 1 },
        )
        .await
        .unwrap();
    let a2 = AccorderDemande {
        version: 2,
        montant_accorde_centimes: 5_000,
    };
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d2.id, a2.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    ent.bourses_fonds_deliberation_enregistrer_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        delib("CA-3", 80_000),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d2.id, a2)
            .await
            .unwrap()
            .statut,
        "accordee"
    );

    // Lecture : trois délibérations, la plus récente d'abord ; ajout seul ; le fonds social n'est pas concerné.
    let l = ent
        .bourses_fonds_deliberations_for_actor(etab, compta, "compta", cantine.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 3);
    assert!(sqlx::query(
        "UPDATE brs_fonds_deliberation SET plafond_vote_centimes = 1 WHERE id = $1"
    )
    .bind(v.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM brs_fonds_deliberation WHERE id = $1")
            .bind(v.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    let s = deposer(
        &ent,
        etab,
        compta,
        social.id,
        cast.eleve_lea_id,
        "scolarite",
        1_000,
    )
    .await
    .unwrap();
    let s = ent
        .bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            s.id,
            GesteVersion { version: 1 },
        )
        .await
        .unwrap();
    assert_eq!(
        ent.bourses_fonds_demande_accorder_for_actor(
            etab,
            compta,
            "compta",
            s.id,
            AccorderDemande {
                version: 2,
                montant_accorde_centimes: 1_000
            }
        )
        .await
        .unwrap()
        .statut,
        "accordee"
    );
}

#[tokio::test]
async fn seule_la_derniere_deliberation_passee_compte_pour_le_fonds_des_cantines() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let cantine = ent
        .bourses_fonds_creer_for_actor(
            etab,
            compta,
            "compta",
            fonds(&annee_libre(), "cantine", 50_000),
        )
        .await
        .unwrap();
    let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let delib = |numero: &str, il_y_a: i64, vote: i64| EnregistrerDeliberation {
        numero: numero.into(),
        seance_le: jour - chrono::Duration::days(il_y_a),
        plafond_vote_centimes: vote,
    };
    let d = deposer(
        &ent,
        etab,
        compta,
        cantine.id,
        cast.eleve_lea_id,
        "restauration",
        20_000,
    )
    .await
    .unwrap();
    let d = ent
        .bourses_fonds_demande_commission_for_actor(
            etab,
            compta,
            "compta",
            d.id,
            GesteVersion { version: 1 },
        )
        .await
        .unwrap();
    let accord = AccorderDemande {
        version: 2,
        montant_accorde_centimes: 20_000,
    };
    let direct = "UPDATE brs_fonds_demande SET statut = 'accordee', montant_accorde_centimes = 20000, decide_par = $2, decide_le = now(), version = version + 1 WHERE id = $1";

    // Le conseil abaisse le plafond : l'ancien vote, plus haut, ne couvre plus rien (service puis base).
    // La plus ancienne séance est saisie en dernier : c'est la date de séance qui compte, pas l'ordre de saisie.
    ent.bourses_fonds_deliberation_enregistrer_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        delib("CA-2", 10, 10_000),
    )
    .await
    .unwrap();
    ent.bourses_fonds_deliberation_enregistrer_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        delib("CA-1", 40, 500_000),
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d.id, accord.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(sqlx::query(direct)
        .bind(d.id)
        .bind(compta)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Une séance future est refusée à la saisie ; écrite directement en base, elle ne compte pas.
    assert!(matches!(
        ent.bourses_fonds_deliberation_enregistrer_for_actor(
            etab,
            compta,
            "compta",
            cantine.id,
            delib("CA-F", -1, 500_000)
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    sqlx::query("INSERT INTO brs_fonds_deliberation (id, etablissement_id, fonds_id, numero, seance_le, plafond_vote_centimes, saisi_par) VALUES ($1, $2, $3, 'CA-F', $4, 500000, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(cantine.id).bind(jour + chrono::Duration::days(30)).bind(compta).execute(ent.pool_verif()).await.unwrap();
    assert!(matches!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d.id, accord.clone())
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    assert!(sqlx::query(direct)
        .bind(d.id)
        .bind(compta)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // À séance égale, la dernière saisie corrige la précédente ; une séance du jour compte.
    ent.bourses_fonds_deliberation_enregistrer_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        delib("CA-3", 0, 5_000),
    )
    .await
    .unwrap();
    ent.bourses_fonds_deliberation_enregistrer_for_actor(
        etab,
        compta,
        "compta",
        cantine.id,
        delib("CA-3 bis", 0, 50_000),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.bourses_fonds_demande_accorder_for_actor(etab, compta, "compta", d.id, accord)
            .await
            .unwrap()
            .statut,
        "accordee"
    );
}

#[tokio::test]
async fn un_membre_de_la_commission_lit_la_vue_pseudonymisee_et_chaque_lecture_est_journalisee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let membre = cast.parent_lea.user_id;
    let annee = annee_libre();
    let social = ent
        .bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "social", 100_000))
        .await
        .unwrap();
    let d = deposer(
        &ent,
        etab,
        compta,
        social.id,
        cast.eleve_lea_id,
        "scolarite",
        10_000,
    )
    .await
    .unwrap();

    // Sans désignation : introuvable (pas d'indice d'existence), aucune lecture journalisée.
    assert!(matches!(
        ent.bourses_fonds_commission_membre_for_actor(etab, membre, social.id, None)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(ent
        .bourses_mes_fonds_commission_for_actor(etab, membre)
        .await
        .unwrap()
        .is_empty());

    // Désigner : réservé à la gestion ; un compte inexistant est refusé ; pas de doublon actif.
    assert!(matches!(
        ent.bourses_fonds_membre_ajouter_for_actor(
            etab,
            membre,
            "parent",
            social.id,
            AjouterMembre { user_id: membre }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.bourses_fonds_membre_ajouter_for_actor(
            etab,
            compta,
            "compta",
            social.id,
            AjouterMembre {
                user_id: Uuid::new_v4()
            }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    // Un compte d'élève ne siège pas à la commission.
    let eleve = cast
        .eleves
        .iter()
        .find_map(|e| e.compte.as_ref())
        .expect("un compte élève au labo")
        .user_id;
    assert!(matches!(
        ent.bourses_fonds_membre_ajouter_for_actor(
            etab,
            compta,
            "compta",
            social.id,
            AjouterMembre { user_id: eleve }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let m = ent
        .bourses_fonds_membre_ajouter_for_actor(
            etab,
            compta,
            "compta",
            social.id,
            AjouterMembre { user_id: membre },
        )
        .await
        .unwrap();
    // Recherche de comptes : gestion seulement, deux lettres au moins.
    assert!(matches!(
        ent.bourses_fonds_comptes_for_actor(etab, membre, "parent", "ab")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .bourses_fonds_comptes_for_actor(etab, compta, "compta", "a")
        .await
        .unwrap()
        .is_empty());
    assert!(
        ent.bourses_fonds_comptes_for_actor(etab, compta, "compta", "%%")
            .await
            .unwrap()
            .len()
            <= 20
    );
    assert!(matches!(
        ent.bourses_fonds_membre_ajouter_for_actor(
            etab,
            compta,
            "compta",
            social.id,
            AjouterMembre { user_id: membre }
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));

    // Lecture : pseudonymisée (aucune identité), journalisée ; un autre fonds reste fermé au membre.
    let autre = ent
        .bourses_fonds_creer_for_actor(etab, compta, "compta", fonds(&annee, "cantine", 5_000))
        .await
        .unwrap();
    assert!(matches!(
        ent.bourses_fonds_commission_membre_for_actor(etab, membre, autre.id, None)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert_eq!(
        ent.bourses_mes_fonds_commission_for_actor(etab, membre)
            .await
            .unwrap()
            .len(),
        1
    );
    let vue = ent
        .bourses_fonds_commission_membre_for_actor(etab, membre, social.id, None)
        .await
        .unwrap();
    assert_eq!(vue.len(), 1);
    assert_eq!(vue[0].id, d.id);
    let texte = serde_json::to_string(&vue).unwrap();
    for interdit in ["eleve", "nom", "prenom", &cast.eleve_lea_id.to_string()] {
        assert!(
            !texte.contains(interdit),
            "la vue du membre ne doit pas contenir « {interdit} »"
        );
    }
    let j = ent
        .bourses_fonds_consultations_for_actor(etab, compta, "compta", social.id)
        .await
        .unwrap();
    assert_eq!((j.len(), j[0].user_id, j[0].nb_lignes), (1, membre, 1));
    assert!(matches!(
        ent.bourses_fonds_consultations_for_actor(etab, membre, "parent", social.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        sqlx::query("DELETE FROM brs_fonds_consultation WHERE fonds_id = $1")
            .bind(social.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Retrait : définitif, la lecture se ferme ; la base refuse l'effacement et toute autre modification.
    assert!(sqlx::query("DELETE FROM brs_fonds_membre WHERE id = $1")
        .bind(m.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE brs_fonds_membre SET user_id = $2 WHERE id = $1")
            .bind(m.id)
            .bind(compta)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    let r = ent
        .bourses_fonds_membre_retirer_for_actor(etab, compta, "compta", m.id)
        .await
        .unwrap();
    assert!(r.fin.is_some());
    assert!(matches!(
        ent.bourses_fonds_membre_retirer_for_actor(etab, compta, "compta", m.id)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(matches!(
        ent.bourses_fonds_commission_membre_for_actor(etab, membre, social.id, None)
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert_eq!(
        ent.bourses_fonds_membres_for_actor(etab, compta, "compta", social.id)
            .await
            .unwrap()
            .len(),
        1
    );
}
