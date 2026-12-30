//! Socle 35 inclusion, lot IN9 : transitions, dossier de liaison (départ avec accord, arrivée à relire), éprouvé contre
//! PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, evenements, interdit, labo, refus, INF};
use crate::inclusion_in2::{OuvrirDossier, RendreAvisInclusion};
use crate::inclusion_in2b::{CreerVersion, SignerVersion};
use crate::inclusion_in9::{ProposerLiaison, RecevoirLiaison, ReponseLiaison, TransmettreLiaison};
use crate::service::EntDbError;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn prop(eleve: Uuid, c: &str) -> ProposerLiaison {
    ProposerLiaison {
        eleve_id: eleve,
        correspondant: c.into(),
    }
}

fn rep(r: &str, emp: &str) -> ReponseLiaison {
    ReponseLiaison {
        reponse: r.into(),
        empreinte: emp.into(),
    }
}

fn mode(m: &str) -> TransmettreLiaison {
    TransmettreLiaison { mode: m.into() }
}

fn recu(eleve: Uuid, c: &str, codes: &[&str]) -> RecevoirLiaison {
    RecevoirLiaison {
        eleve_id: eleve,
        correspondant: c.into(),
        codes: codes.iter().map(|x| x.to_string()).collect(),
    }
}

#[tokio::test]
async fn in9_depart_avec_accord_opposition_arrivee_et_relecture() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, compta, par, par_tom) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let pool = ent.pool_verif();

    // Une version PAP en vigueur (tiers_temps, calculatrice) pour Léa.
    let (_inf, med) = cercle(&ent, &cast).await;
    let pap = ent
        .inclusion_dossier_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            OuvrirDossier {
                eleve_id: lea,
                piste: "pap".into(),
                echeance: None,
                besoin_id: None,
            },
        )
        .await
        .unwrap();
    ent.inclusion_avis_demander_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    ent.inclusion_avis_rendre_for_actor(
        etab,
        med,
        INF,
        pap.id,
        RendreAvisInclusion {
            sens: "favorable".into(),
        },
    )
    .await
    .unwrap();
    let cree = |c: &[&str]| CreerVersion {
        codes: c.iter().map(|x| x.to_string()).collect(),
    };
    let v = ent
        .inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            cree(&["tiers_temps", "calculatrice"]),
        )
        .await
        .unwrap();
    ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v.id)
        .await
        .unwrap();
    let signe = |p: &str| SignerVersion {
        partie: p.into(),
        empreinte: v.empreinte.clone(),
    };
    ent.inclusion_version_signer_for_actor(etab, par, "parent", v.id, signe("titulaire"))
        .await
        .unwrap();
    ent.inclusion_version_signer_for_actor(etab, dir, "direction", v.id, signe("chef"))
        .await
        .unwrap();

    // Proposition : la gestion seulement ; correspondant contrôlé ; une mesure en vigueur au moins.
    for (u, r) in [(par, "parent"), (compta, "compta"), (cpe, "cpe")] {
        assert!(interdit(
            ent.inclusion_liaison_proposer_for_actor(etab, u, r, prop(lea, "Collège Moulin"))
                .await
        ));
    }
    assert!(refus(
        ent.inclusion_liaison_proposer_for_actor(etab, dir, "direction", prop(lea, "  "))
            .await
    ));
    assert!(
        refus(
            ent.inclusion_liaison_proposer_for_actor(
                etab,
                dir,
                "direction",
                prop(tom, "Collège Moulin")
            )
            .await
        ),
        "aucune mesure en vigueur"
    );
    assert!(introuvable(
        ent.inclusion_liaison_proposer_for_actor(
            etab,
            dir,
            "direction",
            prop(Uuid::new_v4(), "Collège Moulin")
        )
        .await
    ));
    let l = ent
        .inclusion_liaison_proposer_for_actor(etab, dir, "direction", prop(lea, "Collège Moulin"))
        .await
        .unwrap();
    assert_eq!(
        (
            l.statut.as_str(),
            l.sens.as_str(),
            l.mesures.len(),
            l.empreinte.len()
        ),
        ("proposee", "depart", 2, 64)
    );
    assert!(
        refus(
            ent.inclusion_liaison_proposer_for_actor(
                etab,
                dir,
                "direction",
                prop(lea, "Lycée Hugo")
            )
            .await
        ),
        "un dossier à la fois"
    );
    assert_eq!(
        evenements(&ent, etab, "inclusion.liaison_proposee").await,
        1
    );

    // Rien ne part sans accord.
    assert!(refus(
        ent.inclusion_liaison_transmettre_for_actor(etab, dir, "direction", l.id, mode("papier"))
            .await
    ));
    assert!(sqlx::query("UPDATE ent_inc_liaison SET statut = 'transmise', transmise_le = ent_aujourdhui(), transmise_par = $2, mode_transmission = 'papier' WHERE id = $1")
        .bind(l.id).bind(dir).execute(pool).await.is_err(), "garde SQL : pas de transmission sans accord");

    // Famille : seul le titulaire du mineur répond, sur l'empreinte lue ; la gestion et un autre parent non.
    let vue = ent
        .inclusion_mes_liaisons_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(vue.len() == 1 && vue[0].a_repondre && vue[0].reponses.is_empty());
    assert!(interdit(
        ent.inclusion_mes_liaisons_for_actor(etab, par_tom, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_mes_liaisons_for_actor(etab, dir, "direction", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_liaison_repondre_for_actor(
            etab,
            par_tom,
            "parent",
            l.id,
            rep("accord", &l.empreinte)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_liaison_repondre_for_actor(
            etab,
            dir,
            "direction",
            l.id,
            rep("accord", &l.empreinte)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_liaison_repondre_for_actor(
            etab,
            par,
            "parent",
            Uuid::new_v4(),
            rep("accord", &l.empreinte)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_liaison_repondre_for_actor(
            etab,
            par,
            "parent",
            l.id,
            rep("peut-etre", &l.empreinte)
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_liaison_repondre_for_actor(
                etab,
                par,
                "parent",
                l.id,
                rep("accord", &"0".repeat(64))
            )
            .await
        ),
        "empreinte lue"
    );
    let a = ent
        .inclusion_liaison_repondre_for_actor(
            etab,
            par,
            "parent",
            l.id,
            rep("accord", &l.empreinte.to_uppercase()),
        )
        .await
        .unwrap();
    assert_eq!(a.statut, "accordee");
    assert!(
        refus(
            ent.inclusion_liaison_repondre_for_actor(
                etab,
                par,
                "parent",
                l.id,
                rep("accord", &l.empreinte)
            )
            .await
        ),
        "une fois"
    );
    assert!(
        !ent.inclusion_mes_liaisons_for_actor(etab, par, "parent", lea)
            .await
            .unwrap()[0]
            .a_repondre
    );
    let g = ent
        .inclusion_liaisons_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(g
        .iter()
        .any(|x| x.id == l.id && x.reponses.len() == 1 && x.reponses[0].reponse == "accord"));
    assert!(interdit(
        ent.inclusion_liaisons_for_actor(etab, par, "parent").await
    ));
    assert!(interdit(
        ent.inclusion_liaisons_for_actor(etab, cpe, "cpe").await
    ));

    // Transmission : la gestion ; mode papier ou lien ; une fois.
    assert!(introuvable(
        ent.inclusion_liaison_transmettre_for_actor(etab, cpe, "cpe", l.id, mode("papier"))
            .await
    ));
    assert!(interdit(
        ent.inclusion_liaison_transmettre_for_actor(etab, par, "parent", l.id, mode("papier"))
            .await
    ));
    assert!(refus(
        ent.inclusion_liaison_transmettre_for_actor(etab, dir, "direction", l.id, mode("fax"))
            .await
    ));
    let t = ent
        .inclusion_liaison_transmettre_for_actor(etab, dir, "direction", l.id, mode("lien"))
        .await
        .unwrap();
    assert!(
        t.statut == "transmise"
            && t.transmise_le.is_some()
            && t.mode_transmission.as_deref() == Some("lien")
    );
    assert!(refus(
        ent.inclusion_liaison_transmettre_for_actor(etab, dir, "direction", l.id, mode("papier"))
            .await
    ));
    assert!(
        refus(
            ent.inclusion_liaison_repondre_for_actor(
                etab,
                par,
                "parent",
                l.id,
                rep("opposition", &l.empreinte)
            )
            .await
        ),
        "trop tard"
    );
    assert!(refus(
        ent.inclusion_liaison_abandonner_for_actor(etab, dir, "direction", l.id)
            .await
    ));
    assert_eq!(
        evenements(&ent, etab, "inclusion.liaison_transmise").await,
        1
    );
    assert!(
        sqlx::query("UPDATE ent_inc_liaison SET correspondant = 'Autre' WHERE id = $1")
            .bind(l.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_liaison_mesure WHERE liaison_id = $1")
            .bind(l.id)
            .execute(pool)
            .await
            .is_err()
    );

    // Opposition : bloque la transmission, définitivement ; un nouveau dossier est possible ensuite.
    let l2 = ent
        .inclusion_liaison_proposer_for_actor(etab, dir, "direction", prop(lea, "Lycée Hugo"))
        .await
        .unwrap();
    let o = ent
        .inclusion_liaison_repondre_for_actor(
            etab,
            par,
            "parent",
            l2.id,
            rep("opposition", &l2.empreinte),
        )
        .await
        .unwrap();
    assert_eq!(o.statut, "opposee");
    assert!(refus(
        ent.inclusion_liaison_transmettre_for_actor(etab, dir, "direction", l2.id, mode("papier"))
            .await
    ));
    assert!(refus(
        ent.inclusion_liaison_abandonner_for_actor(etab, dir, "direction", l2.id)
            .await
    ));
    assert_eq!(evenements(&ent, etab, "inclusion.opposition").await, 1);
    assert!(
        refus(
            ent.inclusion_liaison_proposer_for_actor(
                etab,
                dir,
                "direction",
                prop(lea, "lycée hugo")
            )
            .await
        ),
        "l'opposition vaut pour cet établissement"
    );
    // Abandon d'une proposition en cours, puis nouvelle proposition.
    let l3 = ent
        .inclusion_liaison_proposer_for_actor(etab, dir, "direction", prop(lea, "Lycée Pasteur"))
        .await
        .unwrap();
    assert!(introuvable(
        ent.inclusion_liaison_abandonner_for_actor(etab, cpe, "cpe", l3.id)
            .await
    ));
    ent.inclusion_liaison_abandonner_for_actor(etab, dir, "direction", l3.id)
        .await
        .unwrap();
    assert!(ent
        .inclusion_mes_liaisons_for_actor(etab, par, "parent", lea)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != l3.id));

    // Arrivée (INC-253, CINC-01) : mesures du catalogue, relecture par la gestion, puis aménagements saisis.
    assert!(interdit(
        ent.inclusion_liaison_recevoir_for_actor(
            etab,
            par_tom,
            "parent",
            recu(tom, "Collège Ouest", &["lecteur"])
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_liaison_recevoir_for_actor(
            etab,
            cpe,
            "cpe",
            recu(tom, "Collège Ouest", &["lecteur"])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_liaison_recevoir_for_actor(
            etab,
            dir,
            "direction",
            recu(tom, "Collège Ouest", &[])
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_liaison_recevoir_for_actor(
                etab,
                dir,
                "direction",
                recu(tom, "Collège Ouest", &["dyslexie"])
            )
            .await
        ),
        "hors catalogue"
    );
    assert!(refus(
        ent.inclusion_liaison_recevoir_for_actor(
            etab,
            dir,
            "direction",
            recu(tom, "", &["lecteur"])
        )
        .await
    ));
    let r = ent
        .inclusion_liaison_recevoir_for_actor(
            etab,
            dir,
            "direction",
            recu(tom, "Collège Ouest", &["lecteur", "ordinateur"]),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.statut.as_str(), r.sens.as_str(), r.mesures.len()),
        ("recue", "arrivee", 2)
    );
    let actifs = |code: &'static str| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_amenagement WHERE eleve_id = $1 AND code = $2 AND actif",
        )
        .bind(tom)
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(
        actifs("lecteur").await,
        0,
        "rien n'est appliqué avant la relecture"
    );
    assert!(introuvable(
        ent.inclusion_liaison_relire_for_actor(etab, cpe, "cpe", r.id)
            .await
    ));
    assert!(
        refus(
            ent.inclusion_liaison_relire_for_actor(etab, dir, "direction", l.id)
                .await
        ),
        "un départ ne se relit pas"
    );
    let rl = ent
        .inclusion_liaison_relire_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert!(rl.statut == "relue" && rl.relue_le.is_some());
    assert_eq!(
        (actifs("lecteur").await, actifs("ordinateur").await),
        (1, 1)
    );
    assert!(
        refus(
            ent.inclusion_liaison_relire_for_actor(etab, dir, "direction", r.id)
                .await
        ),
        "une fois"
    );
    assert!(refus(
        ent.inclusion_liaison_abandonner_for_actor(etab, dir, "direction", r.id)
            .await
    ));
}
