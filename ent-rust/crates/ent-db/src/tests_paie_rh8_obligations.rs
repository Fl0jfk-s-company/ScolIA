//! Socle 49 (paie), RHP-208 : formations obligatoires et avis (feature `labo`).

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::cdi;
use crate::tests_paie_rh2c::contrat_signe;
use chrono::NaiveDate;
use ent_types::paie_rh::*;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

#[tokio::test]
async fn obligation_suivie_attestee_puis_signalee_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    crate::tests_paie_rh2::droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    contrat_signe(&ent, &c, agent, &cdi(jour(2026, 9, 1)), jour(2026, 8, 28)).await;
    let obligation = DefinirObligationBody {
        type_habilitation: "sst".into(),
        fonction_id: None,
        recyclage_mois: Some(24),
    };
    interdit(
        ent.rh_definir_obligation_a(c.etab, c.gest, SEC, &obligation, t(7, 9))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.formation.gerer"]).await;
    ent.rh_definir_obligation_a(c.etab, c.gest, SEC, &obligation, t(7, 9))
        .await
        .unwrap();
    assert!(
        ent.rh_definir_obligation_a(c.etab, c.gest, SEC, &obligation, t(7, 9))
            .await
            .is_err(),
        "pas deux fois"
    );
    let au = jour(2026, 12, 26);
    let statut = |l: Vec<SituationObligationDto>| {
        l.into_iter()
            .find(|x| x.agent_id == agent)
            .map(|x| x.statut)
    };
    assert_eq!(
        statut(
            ent.rh_suivi_obligations_a(c.etab, c.gest, SEC, au)
                .await
                .unwrap()
        )
        .as_deref(),
        Some("manquante")
    );
    let attestation = AttesterObligationBody {
        agent_id: agent,
        type_habilitation: "sst".into(),
        obtenue_le: jour(2025, 1, 10),
        valide_jusqu_au: None,
    };
    ent.rh_attester_obligation_a(c.etab, c.gest, SEC, &attestation, t(7, 9))
        .await
        .unwrap();
    assert_eq!(
        statut(
            ent.rh_suivi_obligations_a(c.etab, c.gest, SEC, au)
                .await
                .unwrap()
        )
        .as_deref(),
        Some("a_renouveler")
    );
    assert_eq!(
        statut(
            ent.rh_mes_obligations_a(c.etab, cast.prof.user_id, au)
                .await
                .unwrap()
        )
        .as_deref(),
        Some("a_renouveler")
    );
    // Jamais sa propre attestation, même avec le droit.
    donner(&ent, c.etab, cast.prof.user_id, &["rh.formation.gerer"]).await;
    interdit(
        ent.rh_attester_obligation_a(c.etab, cast.prof.user_id, SEC, &attestation, t(7, 9))
            .await,
    );
    // Un seul avis par échéance.
    ent.rh_prevenir_formations_de(c.etab, au, t(7, 9))
        .await
        .unwrap();
    ent.rh_prevenir_formations_de(c.etab, au, t(7, 10))
        .await
        .unwrap();
    let avis: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'rh_formation'")
        .bind(c.etab)
        .bind(cast.prof.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(avis, 1);
    let l = ent.rh_obligations_a(c.etab, c.gest, SEC).await.unwrap();
    ent.rh_retirer_obligation_a(c.etab, c.gest, SEC, l[0].id, t(7, 11))
        .await
        .unwrap();
    assert!(ent
        .rh_obligations_a(c.etab, c.gest, SEC)
        .await
        .unwrap()
        .is_empty());
}
