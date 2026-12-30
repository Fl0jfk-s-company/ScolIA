//! Socle 49 (paie), lot RH23 : régime d'un engagement (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | proposition par déduction, confirmation ★, droits, refus du non déduisible et de l'incohérent (R-RH81) | `proposition_et_confirmation` |
//! | changement de régime à une date : clôture la veille, historique, confirmé ne se réécrit pas | `changement_et_historique` |
//! | R-RH81 : aucune rémunération pour un engagement sans paie ; double engagement OGEC permis | `garde_remuneration` |
//! | « mes engagements » sans montant, revue annuelle, effectifs masqués sous le seuil | `vues_agent_revue_effectifs` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

/// Crée un engagement (hors seed) pour un agent ; `au` absent = en cours.
pub(crate) async fn engagement(
    ent: &PgEnt,
    etab: Uuid,
    agent: Uuid,
    nature: &str,
    employeur: &str,
    du: NaiveDate,
) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, nature, employeur_type) VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(id)
    .bind(etab)
    .bind(agent)
    .bind(du)
    .bind(nature)
    .bind(employeur)
    .execute(ent.pool_verif())
    .await
    .expect("engagement de test");
    id
}

fn propose(du: NaiveDate) -> ProposerRegimeBody {
    ProposerRegimeBody {
        du,
        ..Default::default()
    }
}

#[tokio::test]
async fn proposition_et_confirmation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let eng = engagement(&ent, c.etab, agent, "aed", "etat", jour(1, 5)).await;
    // Sans le droit : refus.
    interdit(
        ent.rh_proposer_regime_a(c.etab, c.gest, SEC, eng, &propose(jour(1, 5)), t(7, 9))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.regime.confirmer"]).await;
    // Avant l'engagement : refus.
    invalide(
        ent.rh_proposer_regime_a(c.etab, c.gest, SEC, eng, &propose(jour(1, 1)), t(7, 9))
            .await,
    );
    // Déduction : AED → droit public contractuel, mutualisateur, suivi + état ; reste à confirmer.
    let r = ent
        .rh_proposer_regime_a(c.etab, c.gest, SEC, eng, &propose(jour(1, 5)), t(7, 9))
        .await
        .unwrap();
    assert_eq!(
        (
            r.regime_juridique.as_str(),
            r.payeur_type.as_str(),
            r.traitement.as_str(),
            r.etat.as_str()
        ),
        (
            "droit_public_contractuel",
            "eple_mutualisateur",
            "suivi_etat",
            "propose"
        )
    );
    assert_eq!(r.nature_engagement, "aed");
    // Un second régime sur la même période : conflit.
    en_conflit(
        ent.rh_proposer_regime_a(c.etab, c.gest, SEC, eng, &propose(jour(2, 1)), t(7, 9))
            .await,
    );
    // Confirmation ★ puis rejeu : conflit.
    let k = ent
        .rh_confirmer_regime_a(c.etab, c.gest, SEC, r.id, t(7, 10))
        .await
        .unwrap();
    assert_eq!(k.etat, "confirme");
    en_conflit(
        ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, r.id, t(7, 11))
            .await,
    );
    assert!(matches!(
        ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, Uuid::new_v4(), t(7, 11))
            .await,
        Err(EntDbError::Domain(_))
    ));
    interdit(
        ent.rh_confirmer_regime_a(c.etab, cast.prof.user_id, "enseignant", r.id, t(7, 11))
            .await,
    );

    // Nature à préciser : jamais devinée.
    let flou = engagement(
        &ent,
        c.etab,
        agent,
        "mis_a_disposition",
        "autre_etablissement",
        jour(1, 5),
    )
    .await;
    invalide(
        ent.rh_proposer_regime_a(c.etab, c.gest, SEC, flou, &propose(jour(1, 5)), t(7, 9))
            .await,
    );
    // Régime partiel : refus ; R-RH81 : un agent public ne se paie pas ; la paie ne vaut que pour l'organisme de gestion.
    let corps = |r: &str, p: &str, tr: &str| ProposerRegimeBody {
        du: jour(1, 5),
        regime_juridique: Some(r.into()),
        payeur_type: Some(p.into()),
        payeur_organisme_id: None,
        traitement: Some(tr.into()),
    };
    invalide(
        ent.rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            flou,
            &ProposerRegimeBody {
                du: jour(1, 5),
                regime_juridique: Some("droit_prive_ccn".into()),
                ..Default::default()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            flou,
            &corps("agent_public_etat", "organisme_gestion", "paie"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            flou,
            &corps("droit_prive_ccn", "etat_rectorat", "paie"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            flou,
            &corps("benevole", "aucun", "suivi_etat"),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            flou,
            &corps("inconnu", "aucun", "rien"),
            t(7, 9),
        )
        .await,
    );
    // Régime explicite valide pour la nature à préciser.
    let ok = ent
        .rh_proposer_regime_a(
            c.etab,
            c.gest,
            SEC,
            flou,
            &corps("droit_prive_ccn", "organisme_gestion", "paie"),
            t(7, 9),
        )
        .await
        .unwrap();
    assert_eq!(ok.idcc.as_deref(), Some("3218"));
    // Lecture : `rh.regime.lire` suffit, un compte sans droit est refusé.
    interdit(
        ent.rh_regimes_engagement_a(c.etab, cast.prof.user_id, "enseignant", eng)
            .await,
    );
    donner(&ent, c.etab, c.valid, &["rh.regime.lire"]).await;
    assert_eq!(
        ent.rh_regimes_engagement_a(c.etab, c.valid, COMPTA, eng)
            .await
            .unwrap()
            .len(),
        1
    );
    // Journal : le détail est le traitement codé, jamais un nom.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action IN ('regime_engagement_propose', 'regime_engagement_confirme')")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 3);
}

#[tokio::test]
async fn changement_et_historique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.regime.confirmer"]).await;
    let agent = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let eng = engagement(
        &ent,
        c.etab,
        agent,
        "salarie_organisme",
        "organisme_gestion",
        jour(1, 5),
    )
    .await;
    let r = ent
        .rh_proposer_regime_a(c.etab, c.gest, SEC, eng, &propose(jour(1, 5)), t(7, 9))
        .await
        .unwrap();
    assert_eq!(r.traitement, "paie");
    ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, r.id, t(7, 10))
        .await
        .unwrap();
    let nouveau = |du: NaiveDate| ChangerRegimeBody {
        du,
        regime_juridique: "droit_prive_ccn".into(),
        payeur_type: "organisme_gestion".into(),
        payeur_organisme_id: None,
        traitement: "suivi".into(),
    };
    // Pas avant ni le jour même du début de l'ancien.
    invalide(
        ent.rh_changer_regime_a(c.etab, c.gest, SEC, r.id, &nouveau(jour(1, 5)), t(7, 11))
            .await,
    );
    // Incohérent : refus avant toute écriture.
    invalide(
        ent.rh_changer_regime_a(
            c.etab,
            c.gest,
            SEC,
            r.id,
            &ChangerRegimeBody {
                regime_juridique: "agent_public_etat".into(),
                traitement: "paie".into(),
                ..nouveau(jour(9, 1))
            },
            t(7, 11),
        )
        .await,
    );
    let n = ent
        .rh_changer_regime_a(c.etab, c.gest, SEC, r.id, &nouveau(jour(9, 1)), t(7, 11))
        .await
        .unwrap();
    assert_eq!(
        (n.traitement.as_str(), n.etat.as_str(), n.du),
        ("suivi", "confirme", jour(9, 1))
    );
    let h = ent
        .rh_regimes_engagement_a(c.etab, c.gest, SEC, eng)
        .await
        .unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].au, Some(jour(8, 31)), "l'ancien est clos la veille");
    assert_eq!(h[1].au, None);
    // L'ancien est déjà clos : conflit.
    en_conflit(
        ent.rh_changer_regime_a(c.etab, c.gest, SEC, r.id, &nouveau(jour(10, 1)), t(7, 12))
            .await,
    );
    // Un régime confirmé ne se réécrit pas, ne se supprime pas (déclencheurs).
    let r1 = sqlx::query("UPDATE ent_rh_regime_engagement SET traitement = 'rien' WHERE id = $1")
        .bind(n.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r1.is_err(), "un régime confirmé ne se réécrit pas");
    let r2 = sqlx::query("DELETE FROM ent_rh_regime_engagement WHERE id = $1")
        .bind(n.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r2.is_err(), "un régime ne se supprime pas");
}

#[tokio::test]
async fn garde_remuneration() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.regime.confirmer"]).await;
    // Un maître sous contrat d'association : régime « suivi », aucun montant possible (R-RH81).
    let a1 = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let eng1 = engagement(&ent, c.etab, a1, "maitre_contractuel", "etat", jour(1, 1)).await;
    let r1 = ent
        .rh_proposer_regime_a(c.etab, c.gest, SEC, eng1, &propose(jour(1, 1)), t(7, 9))
        .await
        .unwrap();
    assert_eq!(r1.traitement, "suivi");
    let s1 = salarie(&ent, &c, a1).await;
    let k1 = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s1.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k1.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    let montant = FixerRemunerationBody {
        du: jour(9, 1),
        salaire_base_mensuel_centimes: 250_000,
        taux_horaire_centimes: None,
    };
    invalide(
        ent.rh_fixer_remuneration_a(c.etab, c.valid, COMPTA, k1.id, &montant, t(7, 11))
            .await,
    );
    // Un double engagement : le même maître a un engagement accessoire payé par l'OGEC (PR-3) → la paie de celui-là est permise.
    let eng2 = engagement(
        &ent,
        c.etab,
        a1,
        "salarie_organisme",
        "organisme_gestion",
        jour(1, 1),
    )
    .await;
    let r2 = ent
        .rh_proposer_regime_a(c.etab, c.gest, SEC, eng2, &propose(jour(1, 1)), t(7, 9))
        .await
        .unwrap();
    assert_eq!(r2.traitement, "paie");
    ent.rh_fixer_remuneration_a(c.etab, c.valid, COMPTA, k1.id, &montant, t(7, 12))
        .await
        .unwrap();
    // Sans aucun régime déclaré, la rémunération reste permise (le calcul exigera un régime confirmé : RH12c).
    let a2 = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let s2 = salarie(&ent, &c, a2).await;
    let k2 = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s2.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k2.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(c.etab, c.valid, COMPTA, k2.id, &montant, t(7, 11))
        .await
        .unwrap();
    // Garde de schéma : même par SQL direct, un régime « agent public » ne porte pas de paie (contrainte).
    let direct = sqlx::query(
        "INSERT INTO ent_rh_regime_engagement (id, etablissement_id, engagement_id, du, regime_juridique, payeur_type, traitement, etat, propose_par_user_id) \
         VALUES (gen_random_uuid(), $1, $2, '2027-01-01', 'agent_public_etat', 'organisme_gestion', 'paie', 'propose', $3)",
    )
    .bind(c.etab)
    .bind(eng1)
    .bind(c.gest)
    .execute(ent.pool_verif())
    .await;
    assert!(direct.is_err());
}

#[tokio::test]
async fn vues_agent_revue_effectifs() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(
        &ent,
        c.etab,
        c.gest,
        &["rh.regime.confirmer", "rh.rapports"],
    )
    .await;
    let au = jour(10, 1);
    // Revue : un engagement sans régime est signalé, puis « à confirmer », puis plus rien.
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let eng = engagement(&ent, c.etab, agent, "aesh", "etat", jour(1, 5)).await;
    let v = ent
        .rh_regimes_a_revoir_a(c.etab, c.gest, SEC, au)
        .await
        .unwrap();
    assert!(v
        .iter()
        .any(|x| x.engagement_id == eng && x.motif == "sans_regime"));
    let r = ent
        .rh_proposer_regime_a(c.etab, c.gest, SEC, eng, &propose(jour(1, 5)), t(7, 9))
        .await
        .unwrap();
    let v = ent
        .rh_regimes_a_revoir_a(c.etab, c.gest, SEC, au)
        .await
        .unwrap();
    assert!(v
        .iter()
        .any(|x| x.engagement_id == eng && x.motif == "a_confirmer"));
    ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, r.id, t(7, 10))
        .await
        .unwrap();
    let v = ent
        .rh_regimes_a_revoir_a(c.etab, c.gest, SEC, au)
        .await
        .unwrap();
    assert!(!v.iter().any(|x| x.engagement_id == eng));
    // « Mes engagements » : l'agent lit les siens, sans identifiant ni montant ; un compte sans agent : introuvable.
    let mes = ent
        .rh_mes_engagements_a(c.etab, cast.prof.user_id, au)
        .await
        .unwrap();
    let m = mes
        .iter()
        .find(|m| m.nature_engagement == "aesh")
        .expect("son engagement AESH");
    assert_eq!(m.traitement.as_deref(), Some("suivi_etat"));
    assert_eq!(m.payeur_type.as_deref(), Some("etat_rectorat"));
    assert!(m.confirme);
    assert!(ent
        .rh_mes_engagements_a(c.etab, Uuid::new_v4(), au)
        .await
        .is_err());
    // Effectifs par régime : une cellule de 1 personne est masquée (R-RH25) ; droit exigé.
    interdit(
        ent.rh_effectifs_par_regime_a(c.etab, cast.prof.user_id, "enseignant", au)
            .await,
    );
    let e = ent
        .rh_effectifs_par_regime_a(c.etab, c.gest, SEC, au)
        .await
        .unwrap();
    let cell = e
        .iter()
        .find(|x| x.regime_juridique == "droit_public_contractuel" && x.traitement == "suivi_etat")
        .unwrap();
    assert!(cell.masque && cell.effectif.is_none());
    // Cinq agents distincts dans la même cellule : l'effectif apparaît.
    let mut users: Vec<Uuid> = Vec::new();
    for p in cast
        .profs
        .iter()
        .chain(cast.cpes.iter())
        .chain(cast.administratifs.iter())
        .chain(cast.directions.iter())
        .chain(cast.comptas.iter())
    {
        if p.user_id != cast.prof.user_id && !users.contains(&p.user_id) {
            users.push(p.user_id);
        }
    }
    for u in users.iter().take(4) {
        let a = agent_de(&ent, c.etab, *u).await;
        let g = engagement(&ent, c.etab, a, "aesh", "etat", jour(1, 5)).await;
        let p = ent
            .rh_proposer_regime_a(c.etab, c.gest, SEC, g, &propose(jour(1, 5)), t(7, 9))
            .await
            .unwrap();
        ent.rh_confirmer_regime_a(c.etab, c.gest, SEC, p.id, t(7, 10))
            .await
            .unwrap();
    }
    if users.len() >= 4 {
        let e = ent
            .rh_effectifs_par_regime_a(c.etab, c.gest, SEC, au)
            .await
            .unwrap();
        let cell = e
            .iter()
            .find(|x| {
                x.regime_juridique == "droit_public_contractuel" && x.traitement == "suivi_etat"
            })
            .unwrap();
        assert_eq!((cell.masque, cell.effectif), (false, Some(5)));
    }
}
