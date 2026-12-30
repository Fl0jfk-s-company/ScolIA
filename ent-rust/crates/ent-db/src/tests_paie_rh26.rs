//! Socle 49 (paie), lot RH26 : agents de la collectivité (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | habilitations, EPI, accidents de service : droit, bornes, aucune donnée de santé | `habilitations_epi_accidents` |
//! | export mensuel : seuls les agents de la collectivité, nature codée non médicale, journalisé | `export_mensuel_collectivite` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh23::engagement;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

#[tokio::test]
async fn habilitations_epi_accidents() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let hab = DeclarerHabilitationBody {
        type_habilitation: "electrique".into(),
        obtenue_le: jour(2025, 3, 1),
        valide_jusqu_au: Some(jour(2026, 3, 1)),
    };
    interdit(
        ent.rh_declarer_habilitation_a(c.etab, c.gest, SEC, agent, &hab, t(7, 9))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.collectivite.gerer"]).await;
    invalide(
        ent.rh_declarer_habilitation_a(
            c.etab,
            c.gest,
            SEC,
            agent,
            &DeclarerHabilitationBody {
                type_habilitation: "magie".into(),
                ..hab.clone()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_habilitation_a(
            c.etab,
            c.gest,
            SEC,
            agent,
            &DeclarerHabilitationBody {
                valide_jusqu_au: Some(jour(2024, 1, 1)),
                ..hab.clone()
            },
            t(7, 9),
        )
        .await,
    );
    assert!(ent
        .rh_declarer_habilitation_a(c.etab, c.gest, SEC, Uuid::new_v4(), &hab, t(7, 9))
        .await
        .is_err());
    let h = ent
        .rh_declarer_habilitation_a(c.etab, c.gest, SEC, agent, &hab, t(7, 9))
        .await
        .unwrap();
    assert!(h.expiree);
    let l = ent
        .rh_habilitations_a(
            c.etab,
            c.gest,
            SEC,
            Some(agent),
            Some(jour(2026, 12, 31)),
            jour(2026, 12, 12),
        )
        .await
        .unwrap();
    assert!(l.iter().any(|x| x.id == h.id && x.expiree));
    // EPI à renouveler.
    invalide(
        ent.rh_remettre_epi_agent_a(
            c.etab,
            c.gest,
            SEC,
            agent,
            &RemettreEpiBody {
                categorie: "casque".into(),
                remis_le: jour(2026, 5, 1),
                a_renouveler_le: Some(jour(2026, 4, 1)),
            },
            t(7, 9),
        )
        .await,
    );
    let e = ent
        .rh_remettre_epi_agent_a(
            c.etab,
            c.gest,
            SEC,
            agent,
            &RemettreEpiBody {
                categorie: "casque".into(),
                remis_le: jour(2024, 5, 1),
                a_renouveler_le: Some(jour(2026, 5, 1)),
            },
            t(7, 9),
        )
        .await
        .unwrap();
    assert!(e.a_renouveler);
    let l = ent
        .rh_epi_agent_a(c.etab, c.gest, SEC, Some(agent), true, jour(2026, 12, 12))
        .await
        .unwrap();
    assert!(l.iter().any(|x| x.id == e.id));
    // Accident de service : le fait seulement ; pas de date future ; transmission une seule fois.
    let acc = DeclarerAccidentServiceBody {
        survenu_le: jour(2026, 12, 2),
        lieu: "etablissement".into(),
        categorie: "chute".into(),
    };
    invalide(
        ent.rh_declarer_accident_service_a(
            c.etab,
            c.gest,
            SEC,
            agent,
            &DeclarerAccidentServiceBody {
                survenu_le: jour(2027, 1, 1),
                ..acc.clone()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_declarer_accident_service_a(
            c.etab,
            c.gest,
            SEC,
            agent,
            &DeclarerAccidentServiceBody {
                categorie: "fracture".into(),
                ..acc.clone()
            },
            t(7, 9),
        )
        .await,
    );
    let a = ent
        .rh_declarer_accident_service_a(c.etab, c.gest, SEC, agent, &acc, t(7, 9))
        .await
        .unwrap();
    assert!(ent
        .rh_accidents_service_a(c.etab, c.gest, SEC, Some(agent), true)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == a.id));
    en_conflit(
        ent.rh_transmettre_accident_a(c.etab, c.gest, SEC, a.id, jour(2026, 12, 1), t(7, 10))
            .await,
    );
    ent.rh_transmettre_accident_a(c.etab, c.gest, SEC, a.id, jour(2026, 12, 3), t(7, 10))
        .await
        .unwrap();
    en_conflit(
        ent.rh_transmettre_accident_a(c.etab, c.gest, SEC, a.id, jour(2026, 12, 4), t(7, 10))
            .await,
    );
    assert!(!ent
        .rh_accidents_service_a(c.etab, c.gest, SEC, Some(agent), true)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == a.id));
    // Schéma : aucune colonne de santé (description, lésion, arrêt…) dans les accidents de service.
    let cols: Vec<String> = sqlx::query_scalar("SELECT column_name::text FROM information_schema.columns WHERE table_name = 'ent_rh_accident_service'")
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    for interdit in [
        "description",
        "lesion",
        "arret",
        "jours_arret",
        "nature",
        "diagnostic",
        "motif",
    ] {
        assert!(
            !cols.iter().any(|c| c == interdit),
            "colonne {interdit} interdite"
        );
    }
}

#[tokio::test]
async fn export_mensuel_collectivite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["rh.collectivite.gerer", "rh.regime.confirmer"],
    )
    .await;
    let agent = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let eng = engagement(
        &ent,
        c.etab,
        agent,
        "agent_collectivite",
        "collectivite",
        jour(2026, 1, 5),
    )
    .await;
    let r = ent
        .rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            eng,
            &ProposerRegimeBody {
                du: jour(2026, 1, 5),
                ..Default::default()
            },
            t(7, 9),
        )
        .await
        .unwrap();
    assert_eq!(r.payeur_type, "collectivite");
    ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, r.id, t(7, 10))
        .await
        .unwrap();
    // Un autre agent, d'un autre employeur : ses absences ne sortent jamais dans l'export de la collectivité.
    let autre = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let eng2 = engagement(&ent, c.etab, autre, "aed", "etat", jour(2026, 1, 5)).await;
    for (a, e, d, f, etat) in [
        (
            agent,
            eng,
            "2026-10-12 08:00+00",
            "2026-10-16 17:00+00",
            "validee",
        ),
        (
            agent,
            eng,
            "2026-10-26 08:00+00",
            "2026-10-27 17:00+00",
            "declaree",
        ),
        (
            autre,
            eng2,
            "2026-10-12 08:00+00",
            "2026-10-13 17:00+00",
            "validee",
        ),
    ] {
        sqlx::query(
            "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, engagement_id, nature_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
             VALUES (gen_random_uuid(), $1, $2, $3, (SELECT id FROM ent_absp_nature WHERE code = 'maladie' AND etablissement_id IS NULL), 'rh', $4, $5::timestamptz, $6::timestamptz, $7, 'agent')",
        )
        .bind(c.etab)
        .bind(a)
        .bind(e)
        .bind(etat)
        .bind(d)
        .bind(f)
        .bind(cast.cpe.user_id)
        .execute(ent.pool_verif())
        .await
        .expect("absence de test");
    }
    interdit(
        ent.rh_export_collectivite_a(c.etab, cast.cpe.user_id, "cpe", jour(2026, 10, 1), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_export_collectivite_a(c.etab, c.gest, SEC, jour(2026, 10, 5), t(7, 11))
            .await,
    );
    let x = ent
        .rh_export_collectivite_a(c.etab, c.gest, SEC, jour(2026, 10, 1), t(7, 11))
        .await
        .unwrap();
    let siens: Vec<_> = x.lignes.iter().filter(|l| l.agent_id == agent).collect();
    assert_eq!(
        siens.len(),
        1,
        "seule l'absence validée de l'agent de la collectivité"
    );
    assert_eq!(siens[0].nature_code, "absence", "jamais la nature médicale");
    assert_eq!(
        (siens[0].du, siens[0].au),
        (jour(2026, 10, 12), jour(2026, 10, 16))
    );
    assert!(!x.lignes.iter().any(|l| l.agent_id == autre));
    assert!(x.csv.starts_with("agent;nature;du;au\n") && !x.csv.contains("maladie"));
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action = 'export_collectivite_lu'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 1);
}
