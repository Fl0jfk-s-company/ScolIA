//! Socle 49 (paie), lot RH2c : recrutement minimal, DPAE, titres de séjour, requalification, registre, lien d'embauche
//! (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | postes, candidats minimaux, décision unique, purge à l'échéance, droit `rh.recruter` | `postes_candidats_et_purge` |
//! | DPAE attestée une fois, jamais dans le futur, tardive signalée, manquantes listées, ajout seul | `dpae_attestee` |
//! | titres de séjour : paliers J-90, J-30, échu ; le plus récent fait foi ; aucun numéro | `titres_de_sejour` |
//! | requalification d'une chaîne de CDD (seuils [NV]) et registre unique dérivé des contrats | `requalification_et_registre` |
//! | lien d'embauche à usage unique : rejeu, expiration, jeton falsifié refusés ; seule l'empreinte est stockée | `lien_d_embauche_usage_unique` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdd, cdi, droits_contrat};
use chrono::{Duration, NaiveDate};
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

fn poste_body() -> OuvrirPosteBody {
    OuvrirPosteBody {
        intitule: "Surveillant d'internat".into(),
        type_contrat: "cdd".into(),
        quotite_bps: 10_000,
        ouvert_le: jour(9, 1),
    }
}

fn candidat_body(nom: &str, recu: NaiveDate, purger: Option<NaiveDate>) -> EnregistrerCandidatBody {
    EnregistrerCandidatBody {
        nom: nom.into(),
        prenom: "Camille".into(),
        contact: Some("camille@example.org".into()),
        recu_le: recu,
        purger_le: purger,
    }
}

#[tokio::test]
async fn postes_candidats_et_purge() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    interdit(
        ent.rh_ouvrir_poste_a(c.etab, c.gest, SEC, &poste_body(), t(7, 9))
            .await,
    );
    donner(&ent, c.etab, c.gest, &["rh.recruter"]).await;
    invalide(
        ent.rh_ouvrir_poste_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPosteBody {
                intitule: "ab".into(),
                ..poste_body()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_ouvrir_poste_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPosteBody {
                type_contrat: "stage".into(),
                ..poste_body()
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_ouvrir_poste_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPosteBody {
                quotite_bps: 0,
                ..poste_body()
            },
            t(7, 9),
        )
        .await,
    );
    let p = ent
        .rh_ouvrir_poste_a(c.etab, c.gest, SEC, &poste_body(), t(7, 9))
        .await
        .unwrap();
    // Candidats : identité minimale ; purge après la réception, deux ans au plus.
    invalide(
        ent.rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &candidat_body("  ", jour(9, 5), None),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &candidat_body("Durand", jour(9, 5), Some(jour(9, 5))),
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &candidat_body("Durand", jour(9, 5), Some(jour(9, 5) + Duration::days(900))),
            t(7, 9),
        )
        .await,
    );
    let a = ent
        .rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &candidat_body("Durand", jour(9, 5), Some(jour(10, 1))),
            t(7, 9),
        )
        .await
        .unwrap();
    let b = ent
        .rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &candidat_body("Martin", jour(9, 6), None),
            t(7, 9),
        )
        .await
        .unwrap();
    assert_eq!(
        b.purger_le,
        jour(9, 6) + Duration::days(365),
        "un an par défaut"
    );
    // La trace d'un candidat n'affiche jamais son identité.
    let trace = format!("{a:?} {:?}", candidat_body("Durand", jour(9, 5), None));
    assert!(
        !trace.contains("Durand") && !trace.contains("example.org"),
        "{trace}"
    );
    // Décision une seule fois.
    ent.rh_decider_candidat_a(
        c.etab,
        c.gest,
        SEC,
        a.id,
        &DeciderCandidatBody { retenu: true },
        t(7, 10),
    )
    .await
    .unwrap();
    en_conflit(
        ent.rh_decider_candidat_a(
            c.etab,
            c.gest,
            SEC,
            a.id,
            &DeciderCandidatBody { retenu: false },
            t(7, 10),
        )
        .await,
    );
    assert_eq!(
        ent.rh_candidats_a(c.etab, c.gest, SEC, p.id)
            .await
            .unwrap()
            .len(),
        2
    );
    interdit(
        ent.rh_candidats_a(c.etab, cast.prof.user_id, "enseignant", p.id)
            .await,
    );
    // Purge à l'échéance : seul le candidat dont la date est atteinte part.
    assert_eq!(
        ent.rh_purger_candidats_a(c.etab, c.gest, SEC, jour(9, 30), t(7, 11))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        ent.rh_purger_candidats_a(c.etab, c.gest, SEC, jour(10, 1), t(7, 11))
            .await
            .unwrap(),
        1
    );
    let reste = ent.rh_candidats_a(c.etab, c.gest, SEC, p.id).await.unwrap();
    assert_eq!(reste.len(), 1);
    assert_eq!(reste[0].id, b.id);
    // Poste fermé : plus de candidature ; fermeture unique.
    ent.rh_fermer_poste_a(c.etab, c.gest, SEC, p.id, jour(10, 15), t(7, 12))
        .await
        .unwrap();
    en_conflit(
        ent.rh_fermer_poste_a(c.etab, c.gest, SEC, p.id, jour(10, 16), t(7, 12))
            .await,
    );
    en_conflit(
        ent.rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            p.id,
            &candidat_body("Petit", jour(10, 20), None),
            t(7, 12),
        )
        .await,
    );
    assert!(ent
        .rh_enregistrer_candidat_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &candidat_body("Petit", jour(10, 20), None),
            t(7, 12)
        )
        .await
        .is_err());
    assert_eq!(ent.rh_postes_a(c.etab, c.gest, SEC).await.unwrap().len(), 1);
}

/// Un contrat signé pour l'agent donné ; rend (salarié, contrat).
pub(crate) async fn contrat_signe(
    ent: &PgEnt,
    c: &Cadre,
    agent: Uuid,
    corps: &PreparerContratBody,
    signe: NaiveDate,
) -> (Uuid, Uuid) {
    let s = salarie(ent, c, agent).await;
    let k = contrat_pour(ent, c, s.id, corps, signe).await;
    (s.id, k)
}

async fn contrat_pour(
    ent: &PgEnt,
    c: &Cadre,
    salarie: Uuid,
    corps: &PreparerContratBody,
    signe: NaiveDate,
) -> Uuid {
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, salarie, corps, t(7, 9))
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &SignerBody {
            signe_salarie_le: signe,
            signe_employeur_le: signe,
        },
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    k.id
}

#[tokio::test]
async fn dpae_attestee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let (_, k) = contrat_signe(&ent, &c, agent, &cdi(jour(9, 1)), jour(8, 28)).await;
    let corps = |le: NaiveDate, r: &str| AttesterDpaeBody {
        deposee_le: le,
        accuse_ref: r.into(),
    };
    // Tâche bloquante tant que la DPAE n'est pas attestée.
    let m = ent
        .rh_dpae_manquantes_a(c.etab, c.gest, SEC, jour(12, 7))
        .await
        .unwrap();
    assert_eq!(m.iter().map(|x| x.contrat_id).collect::<Vec<_>>(), vec![k]);
    // Contrat non signé : refus ; futur, référence invalide : refus.
    let non_signe = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            m[0].salarie_id,
            &cdd("accroissement_temporaire", jour(12, 20), Some(jour(12, 30))),
            t(7, 9),
        )
        .await;
    if let Ok(n) = non_signe {
        invalide(
            ent.rh_attester_dpae_a(
                c.etab,
                c.gest,
                SEC,
                n.id,
                &corps(jour(12, 1), "AR-2026-0001"),
                t(7, 11),
            )
            .await,
        );
    }
    invalide(
        ent.rh_attester_dpae_a(
            c.etab,
            c.gest,
            SEC,
            k,
            &corps(jour(12, 20), "AR-2026-0001"),
            t(7, 11),
        )
        .await,
    );
    invalide(
        ent.rh_attester_dpae_a(c.etab, c.gest, SEC, k, &corps(jour(8, 25), "<x>"), t(7, 11))
            .await,
    );
    interdit(
        ent.rh_attester_dpae_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            k,
            &corps(jour(8, 25), "AR-2026-0001"),
            t(7, 11),
        )
        .await,
    );
    let d = ent
        .rh_attester_dpae_a(
            c.etab,
            c.gest,
            SEC,
            k,
            &corps(jour(8, 25), "AR-2026-0001"),
            t(7, 11),
        )
        .await
        .unwrap();
    assert!(!d.tardive, "déposée avant le début du contrat");
    en_conflit(
        ent.rh_attester_dpae_a(
            c.etab,
            c.gest,
            SEC,
            k,
            &corps(jour(8, 26), "AR-2026-0002"),
            t(7, 11),
        )
        .await,
    );
    assert!(ent
        .rh_dpae_manquantes_a(c.etab, c.gest, SEC, jour(12, 7))
        .await
        .unwrap()
        .is_empty());
    // Ajout seul : ni modification ni suppression.
    assert!(
        sqlx::query("UPDATE ent_rh_dpae SET accuse_ref = 'AR-9999' WHERE contrat_id = $1")
            .bind(k)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_rh_dpae WHERE contrat_id = $1")
        .bind(k)
        .execute(ent.pool_verif())
        .await
        .is_err());
    // Déposée après le début : tardive.
    let a2 = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let (_, k2) = contrat_signe(&ent, &c, a2, &cdi(jour(9, 1)), jour(8, 28)).await;
    assert!(
        ent.rh_attester_dpae_a(
            c.etab,
            c.gest,
            SEC,
            k2,
            &corps(jour(9, 3), "AR-2026-0003"),
            t(7, 11)
        )
        .await
        .unwrap()
        .tardive
    );
}

#[tokio::test]
async fn titres_de_sejour() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let ag = [
        cast.prof.user_id,
        cast.cpe.user_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    ];
    let mut s = Vec::new();
    for u in ag {
        let a = agent_de(&ent, c.etab, u).await;
        s.push(salarie(&ent, &c, a).await.id);
    }
    let aujourd_hui = jour(12, 7);
    let titre = |expire: NaiveDate| SaisirTitreSejourBody {
        type_titre: "carte_sejour".into(),
        valable_du: expire - Duration::days(1000),
        expire_le: expire,
    };
    interdit(
        ent.rh_saisir_titre_sejour_a(c.etab, c.valid, COMPTA, s[0], &titre(jour(12, 27)), t(7, 9))
            .await,
    );
    invalide(
        ent.rh_saisir_titre_sejour_a(
            c.etab,
            c.gest,
            SEC,
            s[0],
            &SaisirTitreSejourBody {
                type_titre: "passeport".into(),
                ..titre(jour(12, 27))
            },
            t(7, 9),
        )
        .await,
    );
    invalide(
        ent.rh_saisir_titre_sejour_a(
            c.etab,
            c.gest,
            SEC,
            s[0],
            &SaisirTitreSejourBody {
                valable_du: jour(12, 27),
                expire_le: jour(12, 27),
                ..titre(jour(12, 27))
            },
            t(7, 9),
        )
        .await,
    );
    assert!(ent
        .rh_saisir_titre_sejour_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &titre(jour(12, 27)),
            t(7, 9)
        )
        .await
        .is_err());
    // 20 jours : J-30 ; 60 jours : J-90 ; échu ; 200 jours : hors alerte.
    ent.rh_saisir_titre_sejour_a(
        c.etab,
        c.gest,
        SEC,
        s[0],
        &titre(aujourd_hui + Duration::days(20)),
        t(7, 9),
    )
    .await
    .unwrap();
    ent.rh_saisir_titre_sejour_a(
        c.etab,
        c.gest,
        SEC,
        s[1],
        &titre(aujourd_hui + Duration::days(60)),
        t(7, 9),
    )
    .await
    .unwrap();
    ent.rh_saisir_titre_sejour_a(
        c.etab,
        c.gest,
        SEC,
        s[2],
        &titre(aujourd_hui - Duration::days(3)),
        t(7, 9),
    )
    .await
    .unwrap();
    ent.rh_saisir_titre_sejour_a(
        c.etab,
        c.gest,
        SEC,
        s[3],
        &titre(aujourd_hui + Duration::days(200)),
        t(7, 9),
    )
    .await
    .unwrap();
    let l = ent
        .rh_titres_sejour_a_echeance_a(c.etab, c.gest, SEC, aujourd_hui)
        .await
        .unwrap();
    let palier = |sal: Uuid| {
        l.iter()
            .find(|x| x.salarie_id == sal)
            .map(|x| x.palier.clone())
    };
    assert_eq!(palier(s[0]).as_deref(), Some("j30"));
    assert_eq!(palier(s[1]).as_deref(), Some("j90"));
    assert_eq!(palier(s[2]).as_deref(), Some("echu"));
    assert_eq!(palier(s[3]), None);
    assert_eq!(l.len(), 3);
    // Le titre renouvelé (le plus récent) fait foi : l'alerte disparaît.
    ent.rh_saisir_titre_sejour_a(
        c.etab,
        c.gest,
        SEC,
        s[2],
        &titre(aujourd_hui + Duration::days(700)),
        t(7, 10),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.rh_titres_sejour_a_echeance_a(c.etab, c.gest, SEC, aujourd_hui)
            .await
            .unwrap()
            .len(),
        2
    );
    interdit(
        ent.rh_titres_sejour_a_echeance_a(c.etab, cast.prof.user_id, "enseignant", aujourd_hui)
            .await,
    );
    // Aucun numéro de titre n'est stocké (schéma).
    let cols: Vec<String> = sqlx::query_scalar("SELECT column_name::text FROM information_schema.columns WHERE table_name = 'ent_rh_titre_sejour'")
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        !cols
            .iter()
            .any(|c| c.contains("numero") || c.contains("num_")),
        "{cols:?}"
    );
}

#[tokio::test]
async fn requalification_et_registre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.registre.lire"]).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let d = |a: i32, m: u32, j: u32| NaiveDate::from_ymd_opt(a, m, j).unwrap();
    let signe = d(2025, 12, 20);
    // Deux CDD successifs : pas d'alerte ; le troisième déclenche l'alerte de chaîne ([NV]).
    contrat_pour(
        &ent,
        &c,
        s.id,
        &cdd(
            "accroissement_temporaire",
            d(2026, 1, 5),
            Some(d(2026, 1, 31)),
        ),
        signe,
    )
    .await;
    contrat_pour(
        &ent,
        &c,
        s.id,
        &cdd(
            "accroissement_temporaire",
            d(2026, 2, 1),
            Some(d(2026, 2, 28)),
        ),
        signe,
    )
    .await;
    assert!(ent
        .rh_alertes_requalification_a(c.etab, c.gest, SEC, d(2026, 12, 7))
        .await
        .unwrap()
        .is_empty());
    contrat_pour(
        &ent,
        &c,
        s.id,
        &cdd(
            "accroissement_temporaire",
            d(2026, 3, 5),
            Some(d(2026, 3, 31)),
        ),
        signe,
    )
    .await;
    let a = ent
        .rh_alertes_requalification_a(c.etab, c.gest, SEC, d(2026, 12, 7))
        .await
        .unwrap();
    assert_eq!(a.len(), 1);
    assert_eq!(
        (a[0].salarie_id, a[0].code.as_str(), a[0].nombre_contrats),
        (s.id, "chaine_cdd", 3)
    );
    interdit(
        ent.rh_alertes_requalification_a(c.etab, cast.prof.user_id, "enseignant", d(2026, 12, 7))
            .await,
    );
    // Registre unique : dérivé des contrats signés, exactement ; contrat seulement préparé : absent.
    let a3 = agent_de(&ent, c.etab, cast.direction.user_id).await;
    let s3 = salarie(&ent, &c, a3).await;
    ent.rh_preparer_contrat_a(c.etab, c.gest, SEC, s3.id, &cdi(d(2026, 9, 1)), t(7, 9))
        .await
        .unwrap();
    let a2 = agent_de(&ent, c.etab, cast.cpe.user_id).await;
    let s2 = salarie(&ent, &c, a2).await;
    contrat_pour(&ent, &c, s2.id, &cdi(d(2026, 9, 1)), d(2026, 8, 28)).await;
    interdit(
        ent.rh_registre_unique_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            d(2026, 12, 7),
            t(7, 11),
        )
        .await,
    );
    let reg = ent
        .rh_registre_unique_a(c.etab, c.gest, SEC, d(2026, 12, 7), t(7, 11))
        .await
        .unwrap();
    let attendus: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_contrat WHERE etablissement_id = $1 AND etat IN ('signe', 'en_cours', 'rompu', 'termine')")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(reg.len() as i64, attendus);
    assert_eq!(reg.len(), 4);
    assert!(reg
        .iter()
        .all(|l| !l.matricule.is_empty() && !l.nom.is_empty()));
    // Cinq ans après la sortie, les CDD échus quittent le registre ; le CDI en cours y reste.
    let tard = ent
        .rh_registre_unique_a(c.etab, c.gest, SEC, d(2032, 4, 1), t(7, 11))
        .await
        .unwrap();
    assert_eq!(tard.len(), 1);
    assert_eq!(tard[0].type_contrat, "cdi");
    // La lecture du registre est journalisée.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action = 'registre_lu'")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 2);
}

#[tokio::test]
async fn lien_d_embauche_usage_unique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    interdit(
        ent.rh_creer_lien_embauche_a(c.etab, cast.prof.user_id, "enseignant", s.id, 7, t(7, 9))
            .await,
    );
    invalide(
        ent.rh_creer_lien_embauche_a(c.etab, c.gest, SEC, s.id, 0, t(7, 9))
            .await,
    );
    invalide(
        ent.rh_creer_lien_embauche_a(c.etab, c.gest, SEC, s.id, 31, t(7, 9))
            .await,
    );
    assert!(ent
        .rh_creer_lien_embauche_a(c.etab, c.gest, SEC, Uuid::new_v4(), 7, t(7, 9))
        .await
        .is_err());
    let l = ent
        .rh_creer_lien_embauche_a(c.etab, c.gest, SEC, s.id, 7, t(7, 9))
        .await
        .unwrap();
    // Seule l'empreinte est stockée : le secret du jeton n'apparaît nulle part en base.
    let secret = l.jeton.split_once('.').unwrap().1.to_string();
    let en_clair: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_rh_embauche_lien WHERE jeton_hash = $1")
            .bind(&secret)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(en_clair, 0);
    // Jetons falsifiés ou mal formés : même refus.
    for faux in [
        "",
        "abc",
        &format!("{}.{}", Uuid::new_v4().simple(), secret),
        &format!("{}.{}", c.etab.simple(), "0".repeat(64)),
        &format!("{}.court", c.etab.simple()),
    ] {
        invalide(ent.rh_utiliser_lien_embauche_a(faux, t(7, 10)).await);
    }
    // Expiré : refusé ; valable : une seule fois.
    invalide(
        ent.rh_utiliser_lien_embauche_a(&l.jeton, t(7, 9) + Duration::days(8))
            .await,
    );
    let (etab, sal) = ent
        .rh_utiliser_lien_embauche_a(&l.jeton, t(7, 10))
        .await
        .unwrap();
    assert_eq!((etab, sal), (c.etab, s.id));
    invalide(ent.rh_utiliser_lien_embauche_a(&l.jeton, t(7, 11)).await);
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_rh_journal WHERE etablissement_id = $1 AND action IN ('lien_embauche_cree', 'lien_embauche_utilise')")
        .bind(c.etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 2);
}

#[tokio::test]
async fn lien_d_embauche_consulte_puis_consomme() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let l = ent
        .rh_creer_lien_embauche_a(c.etab, c.gest, SEC, s.id, 7, t(7, 9))
        .await
        .unwrap();
    invalide(ent.rh_embauche_consulter("faux", t(7, 10)).await);
    // Consulter ne consomme pas.
    ent.rh_embauche_consulter(&l.jeton, t(7, 10)).await.unwrap();
    ent.rh_embauche_consulter(&l.jeton, t(7, 10)).await.unwrap();
    let reponse = |tel: Option<&str>| EmbaucheReponseBody {
        jeton: l.jeton.clone(),
        telephone: tel.map(str::to_string),
        courriel: None,
        adresse: None,
        urgence_nom: None,
        urgence_telephone: None,
    };
    invalide(ent.rh_embauche_repondre(&reponse(None), t(7, 10)).await);
    ent.rh_embauche_repondre(&reponse(Some("0600000000")), t(7, 10))
        .await
        .unwrap();
    invalide(
        ent.rh_embauche_repondre(&reponse(Some("0600000000")), t(7, 11))
            .await,
    );
    invalide(ent.rh_embauche_consulter(&l.jeton, t(7, 11)).await);
    let lues = ent
        .rh_embauche_reponses_a(c.etab, c.gest, SEC, s.id, t(7, 11))
        .await
        .unwrap();
    assert_eq!(lues.len(), 1);
}
