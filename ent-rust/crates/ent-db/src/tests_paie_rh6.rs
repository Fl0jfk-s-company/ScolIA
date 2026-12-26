//! Socle 49 (paie), lot RH6b : persistance du tableau des échéances du personnel (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | droits : recalcul et « faite » = `rh.dossier.gerer`, tableau = `rh.echeances.lire` | `droits_et_preuve` |
//! | recalcul idempotent, niveaux, horizon, tri, DSN mensuelle de l'établissement | `recalcul_tableau_et_dsn` |
//! | fait disparu (contrat rompu) : échéances closes, « faite » définitive, jamais de suppression | `cloture_et_immuabilite` |
//! | jamais sur sa propre échéance | `jamais_sa_propre_echeance` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use ent_types::paie_rh6::*;
use uuid::Uuid;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// CDD d'usage du 2 novembre 2026 au 31 mars 2027, essai jusqu'au 15 décembre, signé.
pub(crate) async fn cdd_signe(ent: &PgEnt, c: &Cadre, salarie: Uuid) -> Uuid {
    let k = ent
        .rh_preparer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            salarie,
            &PreparerContratBody {
                type_contrat: "cdd".into(),
                motif_cdd: Some("usage".into()),
                au: Some(jour(2027, 3, 31)),
                essai_fin: Some(jour(2026, 12, 15)),
                ..cdi(jour(2026, 11, 2))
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
        jour(2026, 12, 7),
    )
    .await
    .unwrap();
    k.id
}

pub(crate) async fn preparer(ent: &PgEnt, cast: &crate::seed::LaboCast, c: &Cadre) {
    droits_contrat(ent, cast).await;
    donner(ent, c.etab, c.gest, &["rh.echeances.lire"]).await;
}

async fn du_salarie(
    ent: &PgEnt,
    c: &Cadre,
    s: Uuid,
    j: NaiveDate,
    h: i64,
) -> Vec<EcheanceSuiviDto> {
    ent.rh_tableau_echeances_a(c.etab, c.gest, SEC, j, h)
        .await
        .unwrap()
        .into_iter()
        .filter(|e| e.salarie_id == Some(s))
        .collect()
}

#[tokio::test]
async fn droits_et_preuve() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &cast, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    cdd_signe(&ent, &c, s.id).await;
    let j = jour(2026, 12, 7);
    // Sans le droit : refus (un enseignant n'a aucun droit RH par défaut).
    interdit(
        ent.rh_recalculer_echeances_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            Some(s.id),
            j,
            t(7, 11),
        )
        .await,
    );
    interdit(
        ent.rh_tableau_echeances_a(c.etab, cast.prof.user_id, "enseignant", j, 30)
            .await,
    );
    // Salarié inconnu : introuvable ; horizon hors bornes : invalide.
    assert!(ent
        .rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(Uuid::new_v4()), j, t(7, 11))
        .await
        .is_err());
    invalide(
        ent.rh_tableau_echeances_a(c.etab, c.gest, SEC, j, 5000)
            .await,
    );
    ent.rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 11))
        .await
        .unwrap();
    let l = du_salarie(&ent, &c, s.id, j, 30).await;
    let dpae = l.iter().find(|e| e.nature == "dpae").unwrap().id;
    // Marquer faite : droit, puis preuve obligatoire.
    let note = |n: Option<&str>| MarquerFaiteBody {
        preuve_note: n.map(Into::into),
        preuve_document_id: None,
    };
    interdit(
        ent.rh_echeance_faite_a(
            c.etab,
            cast.prof.user_id,
            "enseignant",
            dpae,
            &note(Some("accusé reçu")),
            t(7, 12),
        )
        .await,
    );
    invalide(
        ent.rh_echeance_faite_a(c.etab, c.gest, SEC, dpae, &note(None), t(7, 12))
            .await,
    );
    invalide(
        ent.rh_echeance_faite_a(c.etab, c.gest, SEC, dpae, &note(Some("  ")), t(7, 12))
            .await,
    );
    invalide(
        ent.rh_echeance_faite_a(
            c.etab,
            c.gest,
            SEC,
            dpae,
            &MarquerFaiteBody {
                preuve_note: None,
                preuve_document_id: Some(Uuid::new_v4()),
            },
            t(7, 12),
        )
        .await,
    );
    assert!(ent
        .rh_echeance_faite_a(
            c.etab,
            c.gest,
            SEC,
            Uuid::new_v4(),
            &note(Some("accusé reçu")),
            t(7, 12)
        )
        .await
        .is_err());
    ent.rh_echeance_faite_a(
        c.etab,
        c.gest,
        SEC,
        dpae,
        &note(Some("accusé URSSAF n° 123")),
        t(7, 12),
    )
    .await
    .unwrap();
    // Définitive : une seconde fois, conflit ; elle quitte le tableau.
    en_conflit(
        ent.rh_echeance_faite_a(
            c.etab,
            c.gest,
            SEC,
            dpae,
            &note(Some("accusé URSSAF n° 123")),
            t(7, 13),
        )
        .await,
    );
    assert!(du_salarie(&ent, &c, s.id, j, 30)
        .await
        .iter()
        .all(|e| e.id != dpae));
}

#[tokio::test]
async fn recalcul_tableau_et_dsn() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &cast, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let j = jour(2026, 12, 7);
    // Contrat seulement préparé : aucune échéance.
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(2026, 11, 2)), t(7, 9))
        .await
        .unwrap();
    let r = ent
        .rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 11))
        .await
        .unwrap();
    assert_eq!(r, RecalculEcheancesDto::default());
    ent.rh_annuler_contrat_a(c.etab, c.gest, SEC, k.id, t(7, 11))
        .await
        .unwrap();
    cdd_signe(&ent, &c, s.id).await;
    // DPAE (veille de l'embauche), essai, visite, entretien de parcours, fin de CDD, bilan à 8 ans.
    let r = ent
        .rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 11))
        .await
        .unwrap();
    assert_eq!((r.deplacees, r.rouvertes, r.closes), (0, 0, 0));
    assert!(r.creees <= 6);
    // Rejeu : aucune ligne nouvelle.
    let r = ent
        .rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 12))
        .await
        .unwrap();
    assert_eq!(r, RecalculEcheancesDto::default());
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ent_rh_echeance WHERE etablissement_id = $1 AND salarie_id = $2",
    )
    .bind(c.etab)
    .bind(s.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 6);
    // Tableau à 30 jours : la DPAE (1er novembre) est dépassée et passe en tête ; l'essai (15 décembre) est proche ; le reste est au-delà.
    let l = du_salarie(&ent, &c, s.id, j, 30).await;
    let noms: Vec<(&str, &str)> = l
        .iter()
        .map(|e| (e.nature.as_str(), e.niveau.as_str()))
        .collect();
    assert_eq!(noms, [("dpae", "depassee"), ("fin_essai", "proche")]);
    assert_eq!(l[0].jours_restants, -36);
    assert_eq!(l[1].jours_restants, 8);
    assert!(l[0].matricule.is_some());
    // Horizon plus large : la visite (2 février 2027) et la fin de CDD (31 mars) apparaissent, triées par date.
    let l = du_salarie(&ent, &c, s.id, j, 120).await;
    let noms: Vec<&str> = l.iter().map(|e| e.nature.as_str()).collect();
    assert_eq!(noms, ["dpae", "fin_essai", "visite", "fin_cdd"]);
    // Un avenant de durée repousserait la date : le recalcul la déplace sans doublon (simulé par un terme modifié en base de test).
    sqlx::query("UPDATE ent_rh_echeance SET date_echeance = date_echeance + 3 WHERE etablissement_id = $1 AND salarie_id = $2 AND nature = 'fin_cdd'")
        .bind(c.etab)
        .bind(s.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 13))
        .await
        .unwrap();
    assert_eq!((r.creees, r.deplacees), (0, 1));
    // DSN mensuelle de l'établissement : mois précédent (déposée le 15 décembre) et mois courant (le 15 janvier).
    ent.rh_recalculer_echeances_a(c.etab, c.gest, SEC, None, j, t(7, 14))
        .await
        .unwrap();
    let dsn: Vec<(String, NaiveDate)> = sqlx::query_as(
        "SELECT cle, date_echeance FROM ent_rh_echeance WHERE etablissement_id = $1 AND nature = 'dsn_mensuelle' ORDER BY cle",
    )
    .bind(c.etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        dsn,
        [
            ("2026-11".to_string(), jour(2026, 12, 15)),
            ("2026-12".to_string(), jour(2027, 1, 15))
        ]
    );
    // Rejeu complet : les deux lignes de DSN ne sont pas dupliquées (les tests partagent l'établissement : on ne compte que les nôtres).
    let r = ent
        .rh_recalculer_echeances_a(c.etab, c.gest, SEC, None, j, t(7, 15))
        .await
        .unwrap();
    assert_eq!(r.deplacees, 0);
    let n: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM ent_rh_echeance WHERE etablissement_id = $1 AND nature = 'dsn_mensuelle' AND cle IN ('2026-11', '2026-12')",
    )
    .bind(c.etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2);
    let l = ent
        .rh_tableau_echeances_a(c.etab, c.gest, SEC, j, 30)
        .await
        .unwrap();
    let d = l.iter().find(|e| e.nature == "dsn_mensuelle").unwrap();
    assert!(d.salarie_id.is_none() && d.matricule.is_none() && d.contrat_id.is_none());
}

#[tokio::test]
async fn cloture_et_immuabilite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &cast, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let k = cdd_signe(&ent, &c, s.id).await;
    let j = jour(2026, 12, 7);
    ent.rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 11))
        .await
        .unwrap();
    let l = du_salarie(&ent, &c, s.id, j, 30).await;
    let dpae = l.iter().find(|e| e.nature == "dpae").unwrap().id;
    ent.rh_echeance_faite_a(
        c.etab,
        c.gest,
        SEC,
        dpae,
        &MarquerFaiteBody {
            preuve_note: Some("accusé URSSAF".into()),
            preuve_document_id: None,
        },
        t(7, 12),
    )
    .await
    .unwrap();
    // Démission annoncée, puis constatée : le contrat est rompu.
    ent.rh_terminer_contrat_a(
        c.etab,
        c.gest,
        SEC,
        k,
        &TerminerContratBody {
            fin_le: jour(2026, 12, 20),
            motif: "demission".into(),
        },
        t(7, 16),
        j,
    )
    .await
    .unwrap();
    ent.rh_actualiser_contrats_a(c.etab, c.gest, SEC, jour(2026, 12, 21), t(21, 9))
        .await
        .unwrap();
    // Le recalcul clôt les cinq échéances ouvertes (la DPAE, faite, reste faite) ; rien ne disparaît.
    let r = ent
        .rh_recalculer_echeances_a(
            c.etab,
            c.gest,
            SEC,
            Some(s.id),
            jour(2026, 12, 21),
            t(21, 10),
        )
        .await
        .unwrap();
    // (Un recalcul complet d'un autre test, concurrent, a pu clore avant nous : on vérifie surtout l'état final.)
    // La fin du contrat ouvre une seule échéance nouvelle : son signalement, sous cinq jours ouvrés.
    assert_eq!(r.creees, 1);
    assert!(r.closes <= 5);
    let restantes = du_salarie(&ent, &c, s.id, jour(2026, 12, 21), 730).await;
    assert_eq!(restantes.len(), 1);
    assert_eq!(restantes[0].nature, "signalement_dsn");
    let etats: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT nature, etat, close_motif FROM ent_rh_echeance WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY nature",
    )
    .bind(c.etab)
    .bind(s.id)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(etats.len(), 7);
    assert!(etats
        .iter()
        .filter(|e| e.1 == "close")
        .all(|e| e.2.as_deref() == Some("contrat_termine")));
    assert_eq!(etats.iter().filter(|e| e.1 == "faite").count(), 1);
    // Garde SQL : ni suppression, ni retour en arrière d'une échéance faite, ni changement du fait générateur.
    assert!(sqlx::query(
        "DELETE FROM ent_rh_echeance WHERE etablissement_id = $1 AND salarie_id = $2"
    )
    .bind(c.etab)
    .bind(s.id)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(sqlx::query("UPDATE ent_rh_echeance SET etat = 'ouverte', faite_le = NULL, faite_par_user_id = NULL, preuve_note = NULL WHERE id = $1")
        .bind(dpae)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(sqlx::query("UPDATE ent_rh_echeance SET cle = 'autre' WHERE etablissement_id = $1 AND salarie_id = $2 AND etat = 'close'")
        .bind(c.etab)
        .bind(s.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn jamais_sa_propre_echeance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    preparer(&ent, &cast, &c).await;
    // Le professeur détient le droit de gestion, mais il est lui-même le salarié concerné.
    donner(&ent, c.etab, cast.prof.user_id, &["rh.dossier.gerer"]).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    cdd_signe(&ent, &c, s.id).await;
    let j = jour(2026, 12, 7);
    ent.rh_recalculer_echeances_a(c.etab, c.gest, SEC, Some(s.id), j, t(7, 11))
        .await
        .unwrap();
    let l = du_salarie(&ent, &c, s.id, j, 30).await;
    let id = l[0].id;
    let b = MarquerFaiteBody {
        preuve_note: Some("fait par moi".into()),
        preuve_document_id: None,
    };
    interdit(
        ent.rh_echeance_faite_a(c.etab, cast.prof.user_id, "enseignant", id, &b, t(7, 12))
            .await,
    );
    // Un autre gestionnaire peut la marquer.
    ent.rh_echeance_faite_a(c.etab, c.gest, SEC, id, &b, t(7, 13))
        .await
        .unwrap();
}
