//! Socle 49 (paie), du salarié embauché à son premier bulletin (feature `labo`) : sans profil de cotisation, le calcul le
//! nomme ; la proposition est confirmée ; il est calculé. Droits, jamais pour soi, cloisonnement.

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh12::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

#[tokio::test]
async fn embauche_puis_profil_puis_calcul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
    referentiel_employeur(&ent, &c, EMP).await;

    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    sqlx::query("UPDATE ent_personne SET nom = 'Fontaine', prenom = 'Maud' WHERE id = (SELECT personne_id FROM ent_agent WHERE id = $1)")
        .bind(agent)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap()
        .id;
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k,
        &FixerRemunerationBody {
            du: jour(9, 1),
            salaire_base_mensuel_centimes: 250_000,
            taux_horaire_centimes: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();

    // Sans profil : le pré-contrôle et le calcul nomment le salarié.
    let p = ent
        .paie_precontrole_a(c.etab, c.gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    let texte = p.manques.join(" | ");
    assert!(
        texte.contains("Maud Fontaine") && texte.contains("aucun profil"),
        "{texte}"
    );
    let corps = CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 10,
        variables: vec![],
    };
    let r = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &corps, t(10, 9))
        .await;
    assert!(
        matches!(&r, Err(EntDbError::ConflitDossierDetail(m)) if m.contains("Maud Fontaine")),
        "{r:?}"
    );

    // Droits, cloisonnement.
    interdit(ent.paie_profils_contrat_a(c.etab, c.valid, COMPTA, k).await);
    assert!(ent
        .paie_profils_contrat_a(Uuid::new_v4(), c.gest, SEC, k)
        .await
        .is_err());
    assert!(matches!(
        ent.paie_profils_contrat_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Jamais pour soi, même habilité.
    donner(&ent, c.etab, cast.prof.user_id, &["paie.calculer"]).await;
    interdit(
        ent.paie_profils_contrat_a(c.etab, cast.prof.user_id, "prof", k)
            .await,
    );

    let vu = ent
        .paie_profils_contrat_a(c.etab, c.gest, SEC, k)
        .await
        .unwrap();
    assert!(vu.profils.is_empty());
    let prop = vu.proposition.expect("proposition");
    assert_eq!(
        (prop.population.as_str(), prop.du),
        ("non_cadre", jour(9, 1))
    );
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        k,
        &AffecterProfilBody {
            du: prop.du,
            population: prop.population,
            classification: prop.classification,
            couvert_prevoyance: prop.couvert_prevoyance,
            couvert_mutuelle: prop.couvert_mutuelle,
        },
        t(7, 12),
    )
    .await
    .unwrap();
    let vu = ent
        .paie_profils_contrat_a(c.etab, c.gest, SEC, k)
        .await
        .unwrap();
    assert_eq!(vu.profils.len(), 1);
    assert!(vu.proposition.is_none());

    let calcul = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &corps, t(10, 9))
        .await
        .unwrap();
    assert_eq!(calcul.bulletins.len(), 1);
    assert_eq!(calcul.bulletins[0].brut_centimes, 250_000);
}
