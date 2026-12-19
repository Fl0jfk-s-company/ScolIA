//! Socle 49 (paie), lot RH-S1 : l'espace du salarié, en lecture (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | le salarié ne voit que ses échéances, sans celles de l'employeur | `mes_echeances` |
//! | ses visites sans l'avis ; jamais celles d'un autre ; un non-salarié n'a pas de dossier | `mes_visites_sans_avis` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh6::{cdd_signe, preparer};
use chrono::NaiveDate;
use ent_types::paie_rh7::*;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

#[tokio::test]
async fn mes_echeances() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &cast, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(2026, 12, 7);
    cdd_signe(&ent, &c, s.id).await;
    ent.rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 11))
        .await
        .unwrap();
    let l = ent
        .rh_mes_echeances_a(c.etab, cast.prof.user_id, j)
        .await
        .unwrap();
    assert!(!l.is_empty());
    assert!(l.iter().any(|e| e.nature == "fin_cdd"));
    // Pas de travail de l'employeur, trié par date, niveaux cohérents.
    assert!(l
        .iter()
        .all(|e| !["dpae", "signalement_dsn", "dsn_mensuelle"].contains(&e.nature.as_str())));
    assert!(l.windows(2).all(|w| w[0].le <= w[1].le));
    assert!(l
        .iter()
        .all(|e| e.niveau == crate::paie_moi::niveau_salarie(e.jours_restants)));
    // Quelqu'un qui n'est pas salarié n'a pas de dossier.
    assert!(ent.rh_mes_echeances_a(c.etab, c.valid, j).await.is_err());
}

#[tokio::test]
async fn mes_visites_sans_avis() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.sst.gerer"]).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let v = ent
        .rh_demander_visite_a(
            c.etab,
            c.gest,
            SEC,
            &DemanderVisiteBody {
                salarie_id: s.id,
                motif: "periodique".into(),
                prevue_le: Some(jour(2026, 12, 20)),
            },
            t(9, 9),
        )
        .await
        .unwrap();
    ent.rh_visite_demandee_a(
        c.etab,
        c.gest,
        SEC,
        v.id,
        &VisiteDemandeeBody {
            demandee_le: jour(2026, 12, 1),
            prevue_le: Some(jour(2026, 12, 20)),
        },
    )
    .await
    .unwrap();
    let l = ent
        .rh_mes_visites_a(c.etab, cast.prof.user_id)
        .await
        .unwrap();
    let ma = l.iter().find(|m| m.etat == "demandee").expect("ma visite");
    assert_eq!(ma.motif, "periodique");
    assert_eq!(ma.prevue_le, Some(jour(2026, 12, 20)));
    // Après la visite, le salarié voit qu'elle a eu lieu, jamais l'avis (le type n'a pas de champ d'avis).
    ent.rh_enregistrer_avis_a(
        c.etab,
        c.gest,
        SEC,
        v.id,
        &EnregistrerAvisBody {
            realisee_le: jour(2026, 12, 2),
            avis: "inapte".into(),
        },
        jour(2026, 12, 9),
        t(9, 12),
    )
    .await
    .unwrap();
    let l = ent
        .rh_mes_visites_a(c.etab, cast.prof.user_id)
        .await
        .unwrap();
    assert!(l
        .iter()
        .any(|m| m.etat == "realisee" && m.realisee_le == Some(jour(2026, 12, 2))));
    let json = serde_json::to_string(&l).unwrap();
    assert!(!json.contains("avis") && !json.contains("inapte"), "{json}");
    // Le gestionnaire qui n'est pas salarié n'a pas de visites à lui.
    assert!(ent.rh_mes_visites_a(c.etab, c.valid).await.is_err());
}
