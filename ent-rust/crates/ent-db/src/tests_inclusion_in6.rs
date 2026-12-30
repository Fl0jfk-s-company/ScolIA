//! Socle 35 inclusion, lot IN6 : aménagements d'examens (campagnes, demandes, signature, dépôt, décision, port vers le 38),
//! éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in6::{
    DecisionDemande, DecisionMesure, NouvelleSession, PreparerDemande, SignerDemande,
};
use crate::service::{EntDbError, PgEnt};
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn session(examen: &str, libelle: &str, limite: NaiveDate) -> NouvelleSession {
    NouvelleSession {
        examen: examen.into(),
        libelle: libelle.into(),
        date_limite: limite,
        date_examen: None,
    }
}

fn prep(eleve: Uuid) -> PreparerDemande {
    PreparerDemande {
        eleve_id: eleve,
        reconduire_de: None,
    }
}

fn signe(emp: &str) -> SignerDemande {
    SignerDemande {
        empreinte: emp.into(),
    }
}

fn decision(l: &[(&str, bool)]) -> DecisionDemande {
    DecisionDemande {
        mesures: l
            .iter()
            .map(|(c, a)| DecisionMesure {
                code: (*c).into(),
                accordee: *a,
            })
            .collect(),
    }
}

async fn amenager(ent: &PgEnt, etab: Uuid, eleve: Uuid, auteur: Uuid, code: &str, portee: &str) {
    sqlx::query("INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
                 VALUES (gen_random_uuid(), $1, $2, $3, $4, ent_aujourdhui_etab($1), $5)")
        .bind(etab).bind(eleve).bind(code).bind(portee).bind(auteur).execute(ent.pool_verif()).await.unwrap();
}

#[tokio::test]
async fn in6_campagne_demande_signature_depot_decision_et_port() {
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
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let sel = Uuid::new_v4().simple().to_string();
    amenager(&ent, etab, lea, dir, "tiers_temps", "les_deux").await;
    amenager(&ent, etab, lea, dir, "calculatrice", "cours").await;

    // Campagne : la gestion seulement ; examen, libellé, dates contrôlés ; pas de doublon.
    let lib = format!("DNB-{sel}");
    for (u, r) in [(par, "parent"), (compta, "compta"), (cpe, "cpe")] {
        assert!(interdit(
            ent.inclusion_session_examen_creer_for_actor(
                etab,
                u,
                r,
                session("dnb", &lib, jour + Duration::days(10))
            )
            .await
        ));
    }
    assert!(refus(
        ent.inclusion_session_examen_creer_for_actor(
            etab,
            dir,
            "direction",
            session("brevet", &lib, jour + Duration::days(10))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_session_examen_creer_for_actor(
            etab,
            dir,
            "direction",
            session("dnb", "  ", jour + Duration::days(10))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_session_examen_creer_for_actor(
            etab,
            dir,
            "direction",
            session("dnb", &lib, jour - Duration::days(1))
        )
        .await
    ));
    let mut avant = session("dnb", &lib, jour + Duration::days(10));
    avant.date_examen = Some(jour + Duration::days(5));
    assert!(refus(
        ent.inclusion_session_examen_creer_for_actor(etab, dir, "direction", avant)
            .await
    ));
    let s1 = ent
        .inclusion_session_examen_creer_for_actor(
            etab,
            dir,
            "direction",
            session("dnb", &lib, jour + Duration::days(10)),
        )
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_session_examen_creer_for_actor(
                etab,
                dir,
                "direction",
                session("dnb", &lib.to_lowercase(), jour + Duration::days(10))
            )
            .await
        ),
        "doublon"
    );
    let lointaine = ent
        .inclusion_session_examen_creer_for_actor(
            etab,
            dir,
            "direction",
            session("bac", &format!("BAC-{sel}"), jour + Duration::days(60)),
        )
        .await
        .unwrap();
    let l = ent
        .inclusion_sessions_examen_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(l
        .iter()
        .any(|s| s.id == s1 && s.jours_avant_limite == 10 && s.demandes_vivantes == 0));
    assert!(interdit(
        ent.inclusion_sessions_examen_for_actor(etab, par, "parent")
            .await
    ));
    assert!(interdit(
        ent.inclusion_sessions_examen_for_actor(etab, cpe, "cpe")
            .await
    ));

    // Candidats (INC-216) : seulement les aménagements de portée examen ; alerte à 15 jours (INC-222).
    let c = ent
        .inclusion_examen_candidats_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap();
    assert!(
        c.iter().any(|x| x.eleve_id == lea && x.mesures == 1),
        "seule la mesure d'examen compte"
    );
    assert!(interdit(
        ent.inclusion_examen_candidats_for_actor(etab, par, "parent", s1)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_examen_candidats_for_actor(etab, dir, "direction", Uuid::new_v4())
            .await
    ));
    let af = ent
        .inclusion_examens_a_faire_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(af
        .iter()
        .any(|a| a.session_id == s1 && a.eleve_id == lea && a.motif == "sans_demande"));
    assert!(
        af.iter().all(|a| a.session_id != lointaine),
        "à 60 jours : pas d'alerte"
    );
    assert!(interdit(
        ent.inclusion_examens_a_faire_for_actor(etab, par, "parent")
            .await
    ));

    // Demande (INC-217) : pré-remplie des mesures d'examen de la scolarité ; procédure complète (mesure saisie à la main).
    assert!(interdit(
        ent.inclusion_demande_examen_preparer_for_actor(etab, par, "parent", s1, prep(lea))
            .await
    ));
    assert!(interdit(
        ent.inclusion_demande_examen_preparer_for_actor(etab, cpe, "cpe", s1, prep(lea))
            .await
    ));
    assert!(introuvable(
        ent.inclusion_demande_examen_preparer_for_actor(
            etab,
            dir,
            "direction",
            s1,
            prep(Uuid::new_v4())
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", s1, prep(tom))
                .await
        ),
        "aucune mesure d'examen"
    );
    let d = ent
        .inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", s1, prep(lea))
        .await
        .unwrap();
    assert_eq!(
        (d.statut.as_str(), d.procedure.as_str(), d.mesures.len()),
        ("preparee", "complete", 1)
    );
    assert!(d.mesures[0].code == "tiers_temps" && d.mesures[0].accordee.is_none());
    assert_eq!(d.empreinte.len(), 64);
    assert!(
        refus(
            ent.inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", s1, prep(lea))
                .await
        ),
        "une demande par élève"
    );
    assert_eq!(
        ent.inclusion_demandes_examen_for_actor(etab, dir, "direction", s1)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .inclusion_examen_candidats_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap()
        .iter()
        .all(|x| x.eleve_id != lea));
    let af = ent
        .inclusion_examens_a_faire_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert!(af
        .iter()
        .any(|x| x.session_id == s1 && x.eleve_id == lea && x.motif == "a_signer"));
    assert!(ent
        .inclusion_sessions_examen_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == s1 && x.demandes_vivantes == 1));
    // Aucune demande à signer ne se crée sans mesure, ni ne se décide sans réponse par mesure (gardes SQL).
    assert!(sqlx::query("UPDATE ent_inc_demande_examen SET statut = 'deposee', depose_le = ent_aujourdhui(), depose_par = $2 WHERE id = $1").bind(d.id).bind(dir).execute(pool).await.is_err(), "étape sautée");

    // Famille (INC-218) : le titulaire du mineur voit et signe ; un autre parent n'a aucun accès ; la gestion ne signe pas.
    let vue = ent
        .inclusion_mes_demandes_examen_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(vue.len() == 1 && vue[0].a_signer && vue[0].id == d.id);
    assert!(interdit(
        ent.inclusion_mes_demandes_examen_for_actor(etab, par_tom, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_mes_demandes_examen_for_actor(etab, dir, "direction", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_demande_examen_signer_for_actor(
            etab,
            par_tom,
            "parent",
            d.id,
            signe(&d.empreinte)
        )
        .await
    ));
    assert!(
        introuvable(
            ent.inclusion_demande_examen_signer_for_actor(
                etab,
                dir,
                "direction",
                d.id,
                signe(&d.empreinte)
            )
            .await
        ),
        "la gestion ne signe pas"
    );
    assert!(interdit(
        ent.inclusion_demande_examen_signer_for_actor(
            etab,
            par,
            "parent",
            Uuid::new_v4(),
            signe(&d.empreinte)
        )
        .await
    ));
    assert!(
        refus(
            ent.inclusion_demande_examen_deposer_for_actor(etab, dir, "direction", d.id)
                .await
        ),
        "pas signée"
    );
    assert!(
        refus(
            ent.inclusion_demande_examen_signer_for_actor(
                etab,
                par,
                "parent",
                d.id,
                signe(&"0".repeat(64))
            )
            .await
        ),
        "empreinte lue"
    );
    let s = ent
        .inclusion_demande_examen_signer_for_actor(
            etab,
            par,
            "parent",
            d.id,
            signe(&d.empreinte.to_uppercase()),
        )
        .await
        .unwrap();
    assert_eq!(
        (s.statut.as_str(), s.signee_partie.as_deref()),
        ("signee", Some("titulaire"))
    );
    assert!(
        refus(
            ent.inclusion_demande_examen_signer_for_actor(
                etab,
                par,
                "parent",
                d.id,
                signe(&d.empreinte)
            )
            .await
        ),
        "une fois"
    );
    assert!(
        !ent.inclusion_mes_demandes_examen_for_actor(etab, par, "parent", lea)
            .await
            .unwrap()[0]
            .a_signer
    );

    // Dépôt (INC-219) puis décision (INC-220), par la gestion.
    assert!(introuvable(
        ent.inclusion_demande_examen_deposer_for_actor(etab, cpe, "cpe", d.id)
            .await
    ));
    assert!(interdit(
        ent.inclusion_demande_examen_deposer_for_actor(etab, par, "parent", d.id)
            .await
    ));
    assert!(
        refus(
            ent.inclusion_demande_examen_decider_for_actor(
                etab,
                dir,
                "direction",
                d.id,
                decision(&[("tiers_temps", true)])
            )
            .await
        ),
        "pas déposée"
    );
    let dep = ent
        .inclusion_demande_examen_deposer_for_actor(etab, dir, "direction", d.id)
        .await
        .unwrap();
    assert!(dep.statut == "deposee" && dep.depose_le == Some(jour));
    assert!(
        refus(
            ent.inclusion_demande_examen_deposer_for_actor(etab, dir, "direction", d.id)
                .await
        ),
        "une fois"
    );
    assert!(
        refus(
            ent.inclusion_demande_examen_abandonner_for_actor(etab, dir, "direction", d.id)
                .await
        ),
        "déposée : plus d'abandon"
    );
    assert!(refus(
        ent.inclusion_demande_examen_decider_for_actor(etab, dir, "direction", d.id, decision(&[]))
            .await
    ));
    assert!(refus(
        ent.inclusion_demande_examen_decider_for_actor(
            etab,
            dir,
            "direction",
            d.id,
            decision(&[("calculatrice", true)])
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_demande_examen_decider_for_actor(
            etab,
            dir,
            "direction",
            d.id,
            decision(&[("tiers_temps", true), ("tiers_temps", false)])
        )
        .await
    ));
    assert!(
        ent.inclusion_examen_accordes_for_actor(etab, dir, "direction", s1)
            .await
            .unwrap()
            .is_empty(),
        "rien tant que non décidée"
    );
    assert!(introuvable(
        ent.inclusion_demande_examen_decider_for_actor(
            etab,
            cpe,
            "cpe",
            d.id,
            decision(&[("tiers_temps", true)])
        )
        .await
    ));
    assert!(
        ent.inclusion_session_examen_fermer_for_actor(etab, dir, "direction", s1)
            .await
            .is_err(),
        "demande non décidée"
    );
    let dec = ent
        .inclusion_demande_examen_decider_for_actor(
            etab,
            dir,
            "direction",
            d.id,
            decision(&[("tiers_temps", true)]),
        )
        .await
        .unwrap();
    assert!(
        dec.statut == "decidee"
            && dec.mesures[0].accordee == Some(true)
            && dec.decision_le == Some(jour)
    );
    assert!(
        refus(
            ent.inclusion_demande_examen_decider_for_actor(
                etab,
                dir,
                "direction",
                d.id,
                decision(&[("tiers_temps", false)])
            )
            .await
        ),
        "une fois"
    );
    assert_eq!(evenements(&ent, etab, "inclusion.decision_examen").await, 1);
    // Famille : la décision est visible, avec ce qui est accordé.
    let vue = ent
        .inclusion_mes_demandes_examen_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(vue[0].statut == "decidee" && vue[0].mesures[0].accordee == Some(true));
    // Port vers le socle 38 (INC-221).
    let ac = ent
        .inclusion_examen_accordes_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap();
    assert!(ac.len() == 1 && ac[0].eleve_id == lea && ac[0].codes_accordes == vec!["tiers_temps"]);
    assert!(interdit(
        ent.inclusion_examen_accordes_for_actor(etab, par, "parent", s1)
            .await
    ));
    // Gardes SQL : une demande décidée ne se réécrit ni ne se supprime.
    assert!(
        sqlx::query("UPDATE ent_inc_demande_examen SET statut = 'preparee' WHERE id = $1")
            .bind(d.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_inc_demande_examen SET procedure = 'simplifiee' WHERE id = $1"
    )
    .bind(d.id)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_inc_demande_examen WHERE id = $1")
            .bind(d.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_inc_demande_examen_mesure SET accordee = false WHERE demande_id = $1"
    )
    .bind(d.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("INSERT INTO ent_inc_demande_examen_mesure (id, etablissement_id, demande_id, code) VALUES (gen_random_uuid(), $1, $2, 'lecteur')")
        .bind(etab).bind(d.id).execute(pool).await.is_err());
    // La campagne se ferme, plus aucune demande n'y entre.
    ent.inclusion_session_examen_fermer_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_session_examen_fermer_for_actor(etab, dir, "direction", s1)
            .await
    ));
    assert!(refus(
        ent.inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", s1, prep(tom))
            .await
    ));
    assert!(
        sqlx::query("UPDATE ent_inc_session_examen SET libelle = 'autre' WHERE id = $1")
            .bind(s1)
            .execute(pool)
            .await
            .is_err()
    );

    // Reconduction (INC-224) : seule une décision du même élève se reconduit, avec ses mesures accordées.
    let mut r = prep(lea);
    r.reconduire_de = Some(d.id);
    let reco = ent
        .inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", lointaine, r.clone())
        .await
        .unwrap();
    assert!(
        reco.reconduite
            && reco.procedure == "simplifiee"
            && reco.mesures.len() == 1
            && reco.mesures[0].code == "tiers_temps"
    );
    let mut autre = prep(tom);
    autre.reconduire_de = Some(d.id);
    assert!(
        introuvable(
            ent.inclusion_demande_examen_preparer_for_actor(
                etab,
                dir,
                "direction",
                lointaine,
                autre
            )
            .await
        ),
        "autre élève"
    );
    // Abandon avant dépôt : la demande se refait ; une demande non décidée ne se reconduit pas.
    let mut sur_reco = prep(lea);
    sur_reco.reconduire_de = Some(reco.id);
    assert!(refus(
        ent.inclusion_demande_examen_preparer_for_actor(
            etab,
            dir,
            "direction",
            lointaine,
            sur_reco
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_demande_examen_abandonner_for_actor(etab, cpe, "cpe", reco.id)
            .await
    ));
    ent.inclusion_demande_examen_abandonner_for_actor(etab, dir, "direction", reco.id)
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_demande_examen_abandonner_for_actor(etab, dir, "direction", reco.id)
            .await
    ));
    assert!(
        ent.inclusion_mes_demandes_examen_for_actor(etab, par, "parent", lea)
            .await
            .unwrap()
            .iter()
            .all(|v| v.id != reco.id),
        "abandonnée : invisible"
    );
    let refaite = ent
        .inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", lointaine, prep(lea))
        .await
        .unwrap();
    assert_ne!(refaite.id, reco.id);
    // Une demande abandonnée n'est plus signable.
    assert!(refus(
        ent.inclusion_demande_examen_signer_for_actor(
            etab,
            par,
            "parent",
            reco.id,
            signe(&reco.empreinte)
        )
        .await
    ));
}

#[tokio::test]
async fn in6_eleve_majeur_signe_lui_meme_et_la_famille_ne_signe_plus() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, tom, par_tom) = (
        cast.direction.user_id,
        cast.eleve_tom_id,
        cast.parent_tom.user_id,
    );
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    amenager(&ent, etab, tom, dir, "ordinateur", "examen").await;
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Élève', now(), now())")
        .bind(user).bind(format!("eleve-{}@ent.lab", user.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())")
        .bind(user).bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())
                 ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id")
        .bind(etab).bind(tom).bind(user).execute(pool).await.unwrap();
    let s = ent
        .inclusion_session_examen_creer_for_actor(
            etab,
            dir,
            "direction",
            session(
                "bac",
                &format!("BAC-{}", Uuid::new_v4().simple()),
                jour + Duration::days(20),
            ),
        )
        .await
        .unwrap();
    let d = ent
        .inclusion_demande_examen_preparer_for_actor(etab, dir, "direction", s, prep(tom))
        .await
        .unwrap();

    // Mineur : l'élève voit sa demande sans pouvoir la signer ; le titulaire signe.
    let vue = ent
        .inclusion_mes_demandes_examen_for_actor(etab, user, "eleve", tom)
        .await
        .unwrap();
    assert!(vue.len() == 1 && !vue[0].a_signer);
    assert!(interdit(
        ent.inclusion_demande_examen_signer_for_actor(
            etab,
            user,
            "eleve",
            d.id,
            signe(&d.empreinte)
        )
        .await
    ));
    assert!(
        ent.inclusion_mes_demandes_examen_for_actor(etab, par_tom, "parent", tom)
            .await
            .unwrap()[0]
            .a_signer
    );

    // Majeur : la famille n'a plus la main, l'élève signe.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = $2 WHERE id = $1")
        .bind(tom)
        .bind(jour - Duration::days(365 * 20))
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(interdit(
        ent.inclusion_mes_demandes_examen_for_actor(etab, par_tom, "parent", tom)
            .await
    ));
    assert!(interdit(
        ent.inclusion_demande_examen_signer_for_actor(
            etab,
            par_tom,
            "parent",
            d.id,
            signe(&d.empreinte)
        )
        .await
    ));
    assert!(
        ent.inclusion_mes_demandes_examen_for_actor(etab, user, "eleve", tom)
            .await
            .unwrap()[0]
            .a_signer
    );
    let s = ent
        .inclusion_demande_examen_signer_for_actor(etab, user, "eleve", d.id, signe(&d.empreinte))
        .await
        .unwrap();
    assert_eq!(
        (s.statut.as_str(), s.signee_partie.as_deref()),
        ("signee", Some("eleve"))
    );
}
