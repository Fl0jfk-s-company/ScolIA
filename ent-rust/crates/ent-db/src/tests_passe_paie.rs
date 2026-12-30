//! Passe de sécurité (paie) : « pas pour soi » et « deux personnes » portent sur l'individu, pas sur le compte.
//! Contre la base locale (feature `labo`) ; sans `ENT_DATABASE_URL`, ignorés en local.

use crate::service::{EntDbError, RefusMetier};
use crate::tests_agenda_ag0::labo;
use crate::tests_individu::{compte, connecter, fiche_du_compte};
use crate::tests_paie_rh1::{agent_de, cadre, donner, interdit, salarie, t, SEC};
use crate::PgEnt;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

/// Deux comptes du même humain, reliés par le secrétariat.
async fn deux_comptes(ent: &PgEnt, etab: Uuid, sec: Uuid, role: &str) -> (Uuid, Uuid) {
    let (a, _) = compte(ent, etab, role).await;
    let (b, _) = compte(ent, etab, role).await;
    let fa = fiche_du_compte(ent, etab, a).await;
    let fb = fiche_du_compte(ent, etab, b).await;
    ent.individu_relier_for_actor(etab, sec, "administratif", fa, fb, "doublon_agent", false)
        .await
        .expect("relier");
    (a, b)
}

/// Le second compte du salarié ne valide pas son IBAN et n'annule pas ses heures ; lui-même non plus. Un tiers valide,
/// et le salarié en est averti.
#[tokio::test]
async fn salarie_a_deux_comptes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let (a, bis) = deux_comptes(&ent, c.etab, c.gest, "administratif").await;
    donner(&ent, c.etab, c.gest, &["rh.temps.gerer"]).await;
    donner(&ent, c.etab, a, &["rh.temps.gerer"]).await;
    donner(&ent, c.etab, bis, &["rh.temps.gerer", "paie.iban.valider"]).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, a).await).await;

    let d = ent
        .rh_demander_iban_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &DemanderIbanBody {
                iban: "FR76 3000 6000 0112 3456 7890 189".into(),
            },
            t(7, 13),
        )
        .await
        .unwrap();
    let oui = DecisionIbanBody {
        accepter: true,
        motif: None,
    };
    interdit(
        ent.rh_decider_iban_a(c.etab, bis, SEC, d.id, &oui, t(7, 14))
            .await,
    );

    let h = ent
        .rh_demander_heure_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &DemanderHeureBody {
                le: NaiveDate::from_ymd_opt(2026, 12, 3).unwrap(),
                nature: "complementaire".into(),
                duree_centi: 100,
                attestee: false,
            },
            t(7, 14),
        )
        .await
        .unwrap();
    for u in [a, bis] {
        interdit(ent.rh_annuler_heure_a(c.etab, u, SEC, h.id, t(7, 15)).await);
    }

    ent.rh_decider_iban_a(c.etab, c.valid, "compta", d.id, &oui, t(7, 16))
        .await
        .unwrap();
    let avis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'rh_iban_change'",
    )
    .bind(c.etab)
    .bind(a)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avis, 1);
}

/// Absences des personnels : un second compte ne saisit pas les heures de l'agent qu'il est.
#[tokio::test]
async fn heures_de_service_pas_par_un_second_compte() {
    let Some(ent) = connecter().await else {
        return eprintln!("skip : ENT_DATABASE_URL");
    };
    let etab = Uuid::new_v4();
    let (sec, _) = compte(&ent, etab, "administratif").await;
    let (a, bis) = deux_comptes(&ent, etab, sec, "direction").await;
    let agent = agent_de(&ent, etab, a).await;
    let r = ent
        .saisir_heure_for_actor(
            etab,
            bis,
            "direction",
            &ent_types::absences_personnels::SaisirHeureBody {
                agent_id: agent,
                nature: "hse".into(),
                duree_minutes: 60,
                le: NaiveDate::from_ymd_opt(2026, 1, 15).unwrap(),
            },
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
}
