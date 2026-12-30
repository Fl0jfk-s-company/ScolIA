//! Socle 49 (paie), lot RH2a : contrats, avenants, rémunération de référence (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | RR-11 CDD : motif, terme, remplaçant ; CDI sans fin ; formes ; droit fin | `contrat_regles_cdd_et_formes` |
//! | contrat signé immuable, un seul contrat vivant, annulation d'un préparé seulement | `signature_immuabilite_chevauchement` |
//! | avenant sur contrat signé, quotité effective à la date, après signature seulement | `avenant_et_quotite_effective` |
//! | rémunération : contrat signé, centimes, périodes sans chevauchement, lecture journalisée et restreinte | `remuneration_restreinte_et_periodes` |
//! | §22.2 « mon contrat » sans identifiant ; le dossier tire son type du contrat | `mon_contrat_et_type_du_dossier` |
//! | R-RH41 : on ne signe pas son contrat ni son avenant ; on ne fixe pas son essai ni sa fin | `jamais_sur_son_propre_contrat` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

pub(crate) fn cdi(du: NaiveDate) -> PreparerContratBody {
    PreparerContratBody {
        type_contrat: "cdi".into(),
        motif_cdd: None,
        remplace_salarie_id: None,
        du,
        au: None,
        terme_imprecis: false,
        quotite_bps: 10_000,
        duree_hebdo_minutes: Some(2_100),
        anciennete_du: None,
        essai_fin: None,
        document_id: None,
    }
}

pub(crate) fn cdd(motif: &str, du: NaiveDate, au: Option<NaiveDate>) -> PreparerContratBody {
    PreparerContratBody {
        type_contrat: "cdd".into(),
        motif_cdd: Some(motif.into()),
        au,
        ..cdi(du)
    }
}

/// Droits de contrat : le secrétariat prépare, la comptabilité signe et gère les rémunérations (rôles de test).
pub(crate) async fn droits_contrat(ent: &PgEnt, cast: &crate::seed::LaboCast) {
    donner(
        ent,
        cast.etablissement_id,
        cast.administratif.user_id,
        &["rh.contrat.preparer"],
    )
    .await;
    donner(
        ent,
        cast.etablissement_id,
        cast.compta.user_id,
        &[
            "rh.contrat.signer",
            "paie.remunerations.gerer",
            "paie.lire_remunerations",
        ],
    )
    .await;
}

pub(crate) fn signature() -> SignerBody {
    SignerBody {
        signe_salarie_le: jour(8, 28),
        signe_employeur_le: jour(8, 29),
    }
}

#[tokio::test]
async fn contrat_regles_cdd_et_formes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let essai = |b: PreparerContratBody| {
        let ent = &ent;
        let c = &c;
        async move {
            ent.rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &b, t(7, 9))
                .await
        }
    };
    invalide(essai(cdd("remplacement", jour(9, 1), None)).await); // sans terme (précis) ni imprécis, sans remplaçant
    invalide(
        essai(PreparerContratBody {
            motif_cdd: None,
            ..cdd("usage", jour(9, 1), Some(jour(12, 1)))
        })
        .await,
    );
    invalide(essai(cdd("accroissement_temporaire", jour(9, 1), None)).await);
    invalide(
        essai(PreparerContratBody {
            terme_imprecis: true,
            ..cdd("accroissement_temporaire", jour(9, 1), None)
        })
        .await,
    );
    invalide(essai(cdd("remplacement", jour(9, 1), Some(jour(12, 1)))).await); // remplaçant manquant
    invalide(essai(cdd("usage", jour(9, 1), Some(jour(8, 1)))).await); // fin avant début
    invalide(
        essai(PreparerContratBody {
            au: Some(jour(12, 1)),
            ..cdi(jour(9, 1))
        })
        .await,
    );
    invalide(
        essai(PreparerContratBody {
            motif_cdd: Some("usage".into()),
            ..cdi(jour(9, 1))
        })
        .await,
    );
    invalide(
        essai(PreparerContratBody {
            quotite_bps: 0,
            ..cdi(jour(9, 1))
        })
        .await,
    );
    invalide(
        essai(PreparerContratBody {
            type_contrat: "stage".into(),
            ..cdi(jour(9, 1))
        })
        .await,
    );
    invalide(
        essai(PreparerContratBody {
            essai_fin: Some(jour(8, 1)),
            ..cdi(jour(9, 1))
        })
        .await,
    );
    // Le remplacé doit être un autre salarié.
    invalide(
        essai(PreparerContratBody {
            remplace_salarie_id: Some(s.id),
            ..cdd("remplacement", jour(9, 1), Some(jour(12, 1)))
        })
        .await,
    );
    interdit(
        ent.rh_preparer_contrat_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            s.id,
            &cdi(jour(9, 1)),
            t(7, 9),
        )
        .await,
    );
    // Un CDD de remplacement à terme imprécis, avec un autre salarié remplacé : valide.
    let autre = salarie(&ent, &c, agent_de(&ent, c.etab, cast.compta.user_id).await).await;
    let ok = essai(PreparerContratBody {
        remplace_salarie_id: Some(autre.id),
        terme_imprecis: true,
        ..cdd("remplacement", jour(9, 1), None)
    })
    .await
    .unwrap();
    assert_eq!(ok.etat, "prepare");
    assert_eq!(ok.anciennete_du, jour(9, 1));
}

#[tokio::test]
async fn signature_immuabilite_chevauchement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    // Un second contrat vivant sur la même période : refusé.
    en_conflit(
        ent.rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &cdd("usage", jour(10, 1), Some(jour(11, 1))),
            t(7, 9),
        )
        .await,
    );
    // Le secrétariat ne signe pas (droit distinct) ; la comptabilité (droit de test) signe.
    interdit(
        ent.rh_signer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &signature(),
            t(7, 10),
            jour(12, 7),
        )
        .await,
    );
    let signe = ent
        .rh_signer_contrat_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &signature(),
            t(7, 10),
            jour(12, 7),
        )
        .await
        .unwrap();
    assert_eq!(signe.etat, "signe");
    en_conflit(
        ent.rh_signer_contrat_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &signature(),
            t(7, 11),
            jour(12, 7),
        )
        .await,
    );
    // Immuable : la base refuse de changer le contenu d'un contrat signé.
    let r = sqlx::query(
        "UPDATE ent_rh_contrat SET quotite_bps = 5000 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(k.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "contrat signé modifié");
    // Un signé ne s'annule pas ici.
    en_conflit(
        ent.rh_annuler_contrat_a(c.etab, c.gest, SEC, k.id, t(7, 12))
            .await,
    );
    // Un préparé s'annule ; la période se libère.
    let s2 = salarie(&ent, &c, agent_de(&ent, c.etab, cast.compta.user_id).await).await;
    let p = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s2.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    ent.rh_annuler_contrat_a(c.etab, c.gest, SEC, p.id, t(7, 12))
        .await
        .unwrap();
    ent.rh_preparer_contrat_a(c.etab, c.gest, SEC, s2.id, &cdi(jour(9, 1)), t(7, 13))
        .await
        .unwrap();
}

#[tokio::test]
async fn avenant_et_quotite_effective() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    let av = PreparerAvenantBody {
        effet_le: jour(11, 1),
        objet: "quotite".into(),
        nouvelle_quotite_bps: Some(8_000),
        nouveau_terme: None,
        document_id: None,
    };
    // Pas d'avenant sur un contrat non signé.
    invalide(
        ent.rh_preparer_avenant_a(c.etab, c.gest, SEC, k.id, &av, t(7, 10))
            .await,
    );
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_preparer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &PreparerAvenantBody {
                nouvelle_quotite_bps: None,
                ..av.clone()
            },
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_preparer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &PreparerAvenantBody {
                effet_le: jour(8, 1),
                ..av.clone()
            },
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_preparer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &PreparerAvenantBody {
                objet: "poste".into(),
                ..av.clone()
            },
            t(7, 11),
        )
        .await,
    );
    let a = ent
        .rh_preparer_avenant_a(c.etab, c.gest, SEC, k.id, &av, t(7, 11))
        .await
        .unwrap();
    // Non signé : sans effet.
    let l = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 1))
        .await
        .unwrap();
    assert_eq!(l[0].quotite_effective_bps, 10_000);
    assert_eq!(l[0].avenants.len(), 1);
    interdit(
        ent.rh_signer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            jour(10, 20),
            t(7, 12),
            jour(12, 7),
        )
        .await,
    );
    ent.rh_signer_avenant_a(
        c.etab,
        c.valid,
        COMPTA,
        a.id,
        jour(10, 20),
        t(7, 12),
        jour(12, 7),
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_signer_avenant_a(
            c.etab,
            c.valid,
            COMPTA,
            a.id,
            jour(10, 21),
            t(7, 13),
            jour(12, 7),
        )
        .await,
    );
    // Signé : effectif à sa date seulement.
    let avant = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(10, 31))
        .await
        .unwrap();
    let apres = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(11, 1))
        .await
        .unwrap();
    assert_eq!(avant[0].quotite_effective_bps, 10_000);
    assert_eq!(apres[0].quotite_effective_bps, 8_000);
    assert_eq!(
        apres[0].quotite_bps, 10_000,
        "le contrat signé n'a pas changé"
    );
}

#[tokio::test]
async fn remuneration_restreinte_et_periodes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    let fix = |du: NaiveDate, m: i64| FixerRemunerationBody {
        du,
        salaire_base_mensuel_centimes: m,
        taux_horaire_centimes: None,
    };
    // Contrat non signé : refus ; droit absent au secrétariat.
    invalide(
        ent.rh_fixer_remuneration_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &fix(jour(9, 1), 200_000),
            t(7, 10),
        )
        .await,
    );
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    interdit(
        ent.rh_fixer_remuneration_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &fix(jour(9, 1), 200_000),
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_fixer_remuneration_a(c.etab, c.valid, COMPTA, k.id, &fix(jour(9, 1), 0), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_fixer_remuneration_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &fix(jour(8, 1), 200_000),
            t(7, 11),
        )
        .await,
    );
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &fix(jour(9, 1), 200_000),
        t(7, 11),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &fix(jour(11, 1), 210_000),
        t(7, 12),
    )
    .await
    .unwrap();
    // Antérieure à une période existante : la base refuse le chevauchement.
    en_conflit(
        ent.rh_fixer_remuneration_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &fix(jour(10, 1), 205_000),
            t(7, 13),
        )
        .await,
    );
    interdit(
        ent.rh_remunerations_a(c.etab, c.gest, SEC, k.id, t(7, 14))
            .await,
    );
    let l = ent
        .rh_remunerations_a(c.etab, c.valid, COMPTA, k.id, t(7, 14))
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert_eq!(
        l[0].au,
        Some(jour(10, 31)),
        "la période ouverte est close la veille"
    );
    assert_eq!(l[1].au, None);
    let lus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND salarie_id = $2 AND action = 'remuneration_lue'",
    )
    .bind(c.etab)
    .bind(s.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(lus, 1);
}

#[tokio::test]
async fn mon_contrat_et_type_du_dossier() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    // Sans contrat : pas de dossier évaluable, donc pas de « complet » possible.
    invalide(
        ent.rh_dossier_a(c.etab, c.gest, SEC, s.id, t(7, 9), jour(12, 7))
            .await,
    );
    assert!(ent
        .rh_mon_dossier_a(c.etab, cast.prof.user_id, jour(12, 7))
        .await
        .is_err());
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &cdd("usage", jour(9, 1), Some(jour(12, 31))),
            t(7, 9),
        )
        .await
        .unwrap();
    // Préparé : invisible pour le salarié ; le dossier prend le type du contrat (cdd, sans pièce attendue : complet).
    assert!(ent
        .rh_mes_contrats_a(c.etab, cast.prof.user_id, jour(12, 7))
        .await
        .is_err());
    let d = ent
        .rh_dossier_a(c.etab, c.gest, SEC, s.id, t(7, 9), jour(12, 7))
        .await
        .unwrap();
    assert_eq!(d.type_contrat, "cdd");
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    let m = ent
        .rh_mes_contrats_a(c.etab, cast.prof.user_id, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].id, k.id);
    // Un compte sans dossier de salarié, ou un autre établissement : rien.
    assert!(ent
        .rh_mes_contrats_a(c.etab, cast.compta.user_id, jour(12, 7))
        .await
        .is_err());
    assert!(ent
        .rh_mes_contrats_a(Uuid::new_v4(), cast.prof.user_id, jour(12, 7))
        .await
        .is_err());
}

#[tokio::test]
async fn separation_et_dates_de_signature() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    // Le secrétariat reçoit aussi le droit de signer : il ne signe pourtant pas ce qu'il a préparé.
    donner(&ent, c.etab, c.gest, &["rh.contrat.signer"]).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    interdit(
        ent.rh_signer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &signature(),
            t(7, 10),
            jour(12, 7),
        )
        .await,
    );
    // Dates : future ou trop ancienne, refusées.
    let futur = SignerBody {
        signe_salarie_le: jour(12, 20),
        signe_employeur_le: jour(8, 29),
    };
    invalide(
        ent.rh_signer_contrat_a(c.etab, c.valid, COMPTA, k.id, &futur, t(7, 10), jour(12, 7))
            .await,
    );
    let ancien = SignerBody {
        signe_salarie_le: NaiveDate::from_ymd_opt(2024, 1, 1).unwrap(),
        signe_employeur_le: jour(8, 29),
    };
    invalide(
        ent.rh_signer_contrat_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &ancien,
            t(7, 10),
            jour(12, 7),
        )
        .await,
    );
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    // Avenant : même séparation.
    let av = PreparerAvenantBody {
        effet_le: jour(11, 1),
        objet: "quotite".into(),
        nouvelle_quotite_bps: Some(9_000),
        nouveau_terme: None,
        document_id: None,
    };
    let a = ent
        .rh_preparer_avenant_a(c.etab, c.gest, SEC, k.id, &av, t(7, 11))
        .await
        .unwrap();
    interdit(
        ent.rh_signer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            jour(10, 20),
            t(7, 12),
            jour(12, 7),
        )
        .await,
    );
    invalide(
        ent.rh_signer_avenant_a(
            c.etab,
            c.valid,
            COMPTA,
            a.id,
            jour(12, 30),
            t(7, 12),
            jour(12, 7),
        )
        .await,
    );
}

#[tokio::test]
async fn avenant_de_duree_essai_fin_et_echeances() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &PreparerContratBody {
                essai_fin: Some(jour(12, 15)),
                ..cdd("usage", jour(9, 1), Some(jour(12, 31)))
            },
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    // Échéances : essai (J-15) et terme (J-30) dans la fenêtre au 7 décembre.
    interdit(
        ent.rh_echeances_a(c.etab, cast.prof.user_id, "prof", jour(12, 7))
            .await,
    );
    let e = ent.rh_echeances_a(c.etab, c.gest, SEC, jour(12, 7)).await;
    interdit(e); // le secrétariat n'a pas rh.echeances.lire
    donner(
        &ent,
        c.etab,
        c.valid,
        &["rh.echeances.lire", "rh.dossier.gerer"],
    )
    .await;
    donner(&ent, c.etab, c.gest, &["rh.echeances.lire"]).await;
    let e = ent
        .rh_echeances_a(c.etab, c.gest, SEC, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(e.len(), 2, "{e:?}");
    assert_eq!(e[0].nature, "fin_essai");
    assert_eq!(e[0].jours_restants, 8);
    assert_eq!(e[1].nature, "terme_cdd");
    assert_eq!(e[1].jours_restants, 24);
    // Renouvellement de l'essai : une fois, après la fin initiale, avant le terme.
    let ren = |fin: NaiveDate| RenouvelerEssaiBody { nouvelle_fin: fin };
    invalide(
        ent.rh_renouveler_essai_a(c.etab, c.valid, COMPTA, k.id, &ren(jour(12, 10)), t(7, 11))
            .await,
    );
    invalide(
        ent.rh_renouveler_essai_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &ren(NaiveDate::from_ymd_opt(2027, 2, 1).unwrap()),
            t(7, 11),
        )
        .await,
    );
    ent.rh_renouveler_essai_a(c.etab, c.valid, COMPTA, k.id, &ren(jour(12, 28)), t(7, 11))
        .await
        .unwrap();
    en_conflit(
        ent.rh_renouveler_essai_a(c.etab, c.valid, COMPTA, k.id, &ren(jour(12, 29)), t(7, 12))
            .await,
    );
    let e = ent
        .rh_echeances_a(c.etab, c.gest, SEC, jour(12, 7))
        .await
        .unwrap();
    // L'essai renouvelé (28 décembre) sort de la fenêtre de 15 jours : seul le terme reste signalé.
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!(e[0].nature, "terme_cdd");
    let plus_tard = ent
        .rh_echeances_a(c.etab, c.gest, SEC, jour(12, 15))
        .await
        .unwrap();
    assert_eq!(
        plus_tard[0].le,
        jour(12, 28),
        "l'échéance suit le renouvellement"
    );
    // Avenant de durée : prolonge le terme une fois signé (et seulement alors).
    let av = PreparerAvenantBody {
        effet_le: jour(12, 1),
        objet: "duree".into(),
        nouvelle_quotite_bps: None,
        nouveau_terme: Some(NaiveDate::from_ymd_opt(2027, 3, 31).unwrap()),
        document_id: None,
    };
    let a = ent
        .rh_preparer_avenant_a(c.etab, c.gest, SEC, k.id, &av, t(7, 12))
        .await
        .unwrap();
    let avant = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(avant[0].au, Some(jour(12, 31)));
    ent.rh_signer_avenant_a(
        c.etab,
        c.valid,
        COMPTA,
        a.id,
        jour(11, 25),
        t(7, 13),
        jour(12, 7),
    )
    .await
    .unwrap();
    let apres = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(
        apres[0].au,
        Some(NaiveDate::from_ymd_opt(2027, 3, 31).unwrap())
    );
    // Le terme ne se change pas hors avenant ; un contrat signé ne se supprime pas.
    let r = sqlx::query(
        "UPDATE ent_rh_contrat SET au = '2030-01-01' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(k.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
    let r = sqlx::query("DELETE FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(k.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // Rémunération : bornée par le terme (modifié).
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &FixerRemunerationBody {
            du: jour(9, 1),
            salaire_base_mensuel_centimes: 200_000,
            taux_horaire_centimes: None,
        },
        t(7, 14),
    )
    .await
    .unwrap();
    invalide(
        ent.rh_fixer_remuneration_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &FixerRemunerationBody {
                du: NaiveDate::from_ymd_opt(2027, 4, 1).unwrap(),
                salaire_base_mensuel_centimes: 210_000,
                taux_horaire_centimes: None,
            },
            t(7, 15),
        )
        .await,
    );
    // Une seconde période, qui commencerait après la fin annoncée : elle sera retirée.
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &FixerRemunerationBody {
            du: jour(12, 25),
            salaire_base_mensuel_centimes: 205_000,
            taux_horaire_centimes: None,
        },
        t(7, 15),
    )
    .await
    .unwrap();
    // Fin : l'échéance du terme exige un CDD à la date exacte ; la rupture se date, sans antidate excessive.
    let fin = |d: NaiveDate, m: &str| TerminerContratBody {
        fin_le: d,
        motif: m.into(),
    };
    let terminer = |d: NaiveDate, m: &'static str, j: NaiveDate| {
        let ent = &ent;
        let c = &c;
        let k = k.id;
        async move {
            ent.rh_terminer_contrat_a(c.etab, c.valid, COMPTA, k, &fin(d, m), t(7, 16), j)
                .await
        }
    };
    invalide(terminer(jour(12, 31), "echeance_terme", jour(12, 7)).await);
    invalide(terminer(jour(12, 31), "licencie_pour_rire", jour(12, 7)).await);
    invalide(terminer(jour(10, 1), "demission", jour(12, 7)).await); // antidatée de plus d'un mois
    interdit(
        ent.rh_terminer_contrat_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            k.id,
            &fin(jour(12, 20), "demission"),
            t(7, 16),
            jour(12, 7),
        )
        .await,
    );
    // Préavis : la fin est ANNONCÉE ; le contrat reste en cours jusqu'à elle.
    terminer(jour(12, 20), "demission", jour(12, 7))
        .await
        .unwrap();
    en_conflit(terminer(jour(12, 21), "demission", jour(12, 7)).await);
    let apres = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(
        apres[0].etat, "signe",
        "le préavis court : le contrat est en cours"
    );
    assert_eq!(apres[0].fin_le, Some(jour(12, 20)));
    let periodes: Vec<Option<NaiveDate>> = sqlx::query_scalar(
        "SELECT au FROM ent_rh_remuneration WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY du",
    )
    .bind(c.etab)
    .bind(k.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        periodes,
        vec![Some(jour(12, 20))],
        "close à la fin, la période postérieure retirée"
    );
    // Le dossier reste évalué sur ce contrat jusqu'à la fin ; un nouveau contrat peut suivre le préavis.
    ent.rh_dossier_a(c.etab, c.gest, SEC, s.id, t(7, 17), jour(12, 7))
        .await
        .unwrap();
    ent.rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(12, 21)), t(7, 18))
        .await
        .unwrap();
    // Actualisation : rien avant la fin, la fin constatée après.
    assert_eq!(
        ent.rh_actualiser_contrats_a(c.etab, c.gest, SEC, jour(12, 7), t(7, 19))
            .await
            .unwrap(),
        (0, 0)
    );
    assert_eq!(
        ent.rh_actualiser_contrats_a(c.etab, c.gest, SEC, jour(12, 21), t(7, 20))
            .await
            .unwrap(),
        (0, 1)
    );
    let apres = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 21))
        .await
        .unwrap();
    assert_eq!(apres[0].etat, "rompu");
    assert_eq!(apres[0].fin_motif.as_deref(), Some("demission"));
    assert!(ent
        .rh_echeances_a(c.etab, c.gest, SEC, jour(12, 21))
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn avenant_de_duree_differe_a_la_date_d_effet() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &cdd("usage", jour(9, 1), Some(jour(12, 31))),
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    let nouveau = NaiveDate::from_ymd_opt(2027, 3, 31).unwrap();
    let a = ent
        .rh_preparer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &PreparerAvenantBody {
                effet_le: jour(12, 20),
                objet: "duree".into(),
                nouvelle_quotite_bps: None,
                nouveau_terme: Some(nouveau),
                document_id: None,
            },
            t(7, 11),
        )
        .await
        .unwrap();
    ent.rh_signer_avenant_a(
        c.etab,
        c.valid,
        COMPTA,
        a.id,
        jour(12, 5),
        t(7, 12),
        jour(12, 7),
    )
    .await
    .unwrap();
    // Signé mais pas encore en vigueur : le terme ne bouge pas.
    let l = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(l[0].au, Some(jour(12, 31)));
    assert_eq!(
        ent.rh_actualiser_contrats_a(c.etab, c.gest, SEC, jour(12, 10), t(7, 13))
            .await
            .unwrap(),
        (0, 0)
    );
    assert_eq!(
        // Par le passage de nuit : auteur système (identifiant nul).
        ent.rh_actualiser_contrats_interne(c.etab, uuid::Uuid::nil(), jour(12, 20), t(7, 14))
            .await
            .unwrap(),
        (1, 0)
    );
    let l = ent
        .rh_contrats_a(c.etab, c.gest, SEC, s.id, jour(12, 20))
        .await
        .unwrap();
    assert_eq!(l[0].au, Some(nouveau));
    // Une seule application.
    assert_eq!(
        ent.rh_actualiser_contrats_a(c.etab, c.gest, SEC, jour(12, 21), t(7, 15))
            .await
            .unwrap(),
        (0, 0)
    );
}

#[tokio::test]
async fn jamais_sur_son_propre_contrat() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, cast.direction.user_id, &["rh.contrat.signer"]).await;
    // La signataire habituelle et le gestionnaire des dossiers sont eux-mêmes salariés.
    let signataire = salarie(&ent, &c, agent_de(&ent, c.etab, c.valid).await).await;
    let gestionnaire = salarie(&ent, &c, agent_de(&ent, c.etab, c.gest).await).await;
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            signataire.id,
            &cdi(jour(9, 1)),
            t(7, 9),
        )
        .await
        .unwrap();
    interdit(
        ent.rh_signer_contrat_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &signature(),
            t(7, 10),
            jour(12, 7),
        )
        .await,
    );
    ent.rh_signer_contrat_a(
        c.etab,
        cast.direction.user_id,
        "direction",
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    let av = ent
        .rh_preparer_avenant_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &PreparerAvenantBody {
                effet_le: jour(11, 1),
                objet: "quotite".into(),
                nouvelle_quotite_bps: Some(8_000),
                nouveau_terme: None,
                document_id: None,
            },
            t(7, 11),
        )
        .await
        .unwrap();
    interdit(
        ent.rh_signer_avenant_a(
            c.etab,
            c.valid,
            COMPTA,
            av.id,
            jour(10, 20),
            t(7, 12),
            jour(12, 7),
        )
        .await,
    );
    let mien = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            gestionnaire.id,
            &PreparerContratBody {
                essai_fin: Some(jour(10, 31)),
                ..cdi(jour(9, 1))
            },
            t(7, 9),
        )
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        mien.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    interdit(
        ent.rh_renouveler_essai_a(
            c.etab,
            c.gest,
            SEC,
            mien.id,
            &RenouvelerEssaiBody {
                nouvelle_fin: jour(11, 30),
            },
            t(7, 11),
        )
        .await,
    );
    interdit(
        ent.rh_terminer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            mien.id,
            &TerminerContratBody {
                fin_le: jour(12, 31),
                motif: "demission".into(),
            },
            t(7, 11),
            jour(12, 7),
        )
        .await,
    );
}
