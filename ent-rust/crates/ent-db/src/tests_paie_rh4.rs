//! Socle 49 (paie), lot RH4a : période de paie, collecte idempotente des variables (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | une période par (employeur, mois), idempotente ; futur refusé ; droit | `periode_ouverture` |
//! | collecte rejouable sans effet ; annulation d'une heure propagée ; validation ; annulation motivée ; période arrêtée figée | `collecte_idempotente` |
//! | fait tardif d'un mois arrêté → variable de régularisation de la période ouverte | `fait_tardif_en_regularisation` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::{NaiveDate, TimeZone, Utc};
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

async fn droits(ent: &PgEnt, c: &Cadre) {
    donner(
        ent,
        c.etab,
        c.gest,
        &["rh.temps.gerer", "paie.variables.gerer"],
    )
    .await;
    donner(ent, c.etab, c.valid, &["rh.temps.valider", "paie.arreter"]).await;
}

async fn periode(
    ent: &PgEnt,
    c: &Cadre,
    mois: NaiveDate,
    quand: chrono::DateTime<Utc>,
) -> PeriodeDto {
    ent.rh_ouvrir_periode_a(
        c.etab,
        c.gest,
        SEC,
        &OuvrirPeriodeBody {
            employeur_id: c.employeur,
            mois,
        },
        quand,
    )
    .await
    .unwrap()
}

/// Élément de paie d'une absence du socle 15 (absence validée + élément du mois), pour l'agent donné.
async fn element(
    ent: &PgEnt,
    c: &Cadre,
    user: Uuid,
    mois: NaiveDate,
    nature: &str,
    quantite: &str,
    unite: &str,
) -> Uuid {
    let agent = agent_de(ent, c.etab, user).await;
    let absence = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal) \
         VALUES ($1, $2, $3, 'rh', 'validee', $4::timestamptz, $4::timestamptz + interval '2 days', $5, 'agent')",
    )
    .bind(absence)
    .bind(c.etab)
    .bind(agent)
    .bind(mois)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_absp_element_paie (id, etablissement_id, agent_id, absence_id, mois, nature_code, quantite, unite) \
         VALUES ($1, $2, $3, $4, $5, $6, $7::numeric, $8)",
    )
    .bind(id)
    .bind(c.etab)
    .bind(agent)
    .bind(absence)
    .bind(mois)
    .bind(nature)
    .bind(quantite)
    .bind(unite)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn periode_ouverture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits(&ent, &c).await;
    let corps = OuvrirPeriodeBody {
        employeur_id: c.employeur,
        mois: jour(12, 15),
    };
    interdit(
        ent.rh_ouvrir_periode_a(c.etab, c.valid, COMPTA, &corps, t(7, 9))
            .await,
    );
    let p = periode(&ent, &c, jour(12, 15), t(7, 9)).await;
    assert_eq!(p.mois, jour(12, 1));
    assert_eq!(p.etat, "ouverte");
    let q = periode(&ent, &c, jour(12, 2), t(7, 10)).await;
    assert_eq!(q.id, p.id);
    invalide(
        ent.rh_ouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPeriodeBody {
                employeur_id: c.employeur,
                mois: NaiveDate::from_ymd_opt(2027, 2, 1).unwrap(),
            },
            t(7, 9),
        )
        .await,
    );
    assert!(ent
        .rh_ouvrir_periode_a(
            c.etab,
            c.gest,
            SEC,
            &OuvrirPeriodeBody {
                employeur_id: Uuid::new_v4(),
                mois: jour(12, 1)
            },
            t(7, 9)
        )
        .await
        .is_err());
    assert!(ent
        .rh_periodes_a(c.etab, c.gest, SEC)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == p.id));
    interdit(
        ent.rh_periodes_a(c.etab, cast.prof.user_id, "enseignant")
            .await,
    );
}

#[tokio::test]
async fn collecte_idempotente() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    let s = salarie(&ent, &c, agent).await;
    let p = periode(&ent, &c, jour(12, 1), t(7, 9)).await;
    // Une absence de 3 jours, une demi-journée, une heure supplémentaire de 1 h 30 validée.
    element(
        &ent,
        &c,
        cast.prof.user_id,
        jour(12, 1),
        "maladie",
        "3.00",
        "jour",
    )
    .await;
    element(
        &ent,
        &c,
        cast.prof.user_id,
        jour(12, 1),
        "sans_solde",
        "1.00",
        "demi_jour",
    )
    .await;
    let h = ent
        .rh_demander_heure_a(
            c.etab,
            c.gest,
            SEC,
            s.id,
            &DemanderHeureBody {
                le: jour(12, 3),
                nature: "supplementaire".into(),
                duree_centi: 150,
                attestee: false,
            },
            t(7, 9),
        )
        .await
        .unwrap();
    // Non validée : pas collectée.
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 10))
        .await
        .unwrap();
    assert_eq!(r.creees, 2);
    ent.rh_decider_heure_a(
        c.etab,
        c.valid,
        COMPTA,
        h.id,
        &DecisionBody {
            accepter: true,
            motif: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 12))
        .await
        .unwrap();
    assert_eq!(r.creees, 1);
    // Rejeu : rien de plus.
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 13))
        .await
        .unwrap();
    assert_eq!((r.creees, r.annulees), (0, 0));
    interdit(
        ent.rh_importer_variables_a(c.etab, c.valid, COMPTA, p.id, t(7, 13))
            .await,
    );
    let l = ent
        .rh_variables_a(c.etab, c.valid, COMPTA, p.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 3);
    let q = |code: &str| l.iter().find(|v| v.rubrique_code == code).unwrap();
    assert_eq!(q("absp_maladie_j").quantite, 3_000);
    assert_eq!(q("absp_maladie_j").unite, "jour");
    assert_eq!(q("absp_sans_solde_j").quantite, 500);
    assert_eq!(q("rh_heure_supplementaire").quantite, 1_500);
    assert_eq!(q("rh_heure_supplementaire").unite, "heure");
    assert!(l.iter().all(|v| v.etat == "brouillon" && !v.regularisation));
    // Validation en bloc, une fois.
    assert_eq!(
        ent.rh_valider_variables_a(c.etab, c.gest, SEC, p.id, t(7, 14))
            .await
            .unwrap(),
        3
    );
    assert_eq!(
        ent.rh_valider_variables_a(c.etab, c.gest, SEC, p.id, t(7, 15))
            .await
            .unwrap(),
        0
    );
    // Annulation d'une heure : sa variable est annulée à la collecte suivante, jamais supprimée.
    ent.rh_annuler_heure_a(c.etab, c.gest, SEC, h.id, t(7, 16))
        .await
        .unwrap();
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 17))
        .await
        .unwrap();
    assert_eq!((r.creees, r.annulees), (0, 1));
    // Annulation motivée d'une autre variable ; refus sans motif ; double annulation en conflit.
    let l = ent.rh_variables_a(c.etab, c.gest, SEC, p.id).await.unwrap();
    assert_eq!(l.len(), 3);
    assert_eq!(l.iter().filter(|v| v.etat == "annulee").count(), 1);
    let v = l
        .iter()
        .find(|v| v.rubrique_code == "absp_sans_solde_j")
        .unwrap();
    invalide(
        ent.rh_annuler_variable_a(c.etab, c.gest, SEC, v.id, " ", t(7, 18))
            .await,
    );
    ent.rh_annuler_variable_a(c.etab, c.gest, SEC, v.id, "saisie en double", t(7, 18))
        .await
        .unwrap();
    en_conflit(
        ent.rh_annuler_variable_a(c.etab, c.gest, SEC, v.id, "saisie en double", t(7, 19))
            .await,
    );
    // Une variable ne se supprime pas ; son contenu ne change pas (base).
    let r = sqlx::query("DELETE FROM ent_rh_variable WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(v.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    let r = sqlx::query(
        "UPDATE ent_rh_variable SET quantite = 1 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(v.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
    // Période arrêtée : plus rien ne bouge, jusque dans la base.
    sqlx::query(
        "UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = now(), arretee_par_user_id = $3 \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(p.id)
    .bind(c.valid)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    en_conflit(
        ent.rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 20))
            .await,
    );
    en_conflit(
        ent.rh_valider_variables_a(c.etab, c.gest, SEC, p.id, t(7, 20))
            .await,
    );
    en_conflit(
        ent.rh_annuler_variable_a(c.etab, c.gest, SEC, l[0].id, "trop tard", t(7, 20))
            .await,
    );
    let r = sqlx::query("UPDATE ent_rh_variable SET etat = 'annulee' WHERE etablissement_id = $1 AND periode_id = $2 AND etat = 'validee'")
        .bind(c.etab)
        .bind(p.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "variable d'une période arrêtée modifiée");
}

#[tokio::test]
async fn fait_tardif_en_regularisation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits(&ent, &c).await;
    let agent = agent_de(&ent, c.etab, cast.compta.user_id).await;
    salarie(&ent, &c, agent).await;
    let p = periode(&ent, &c, jour(12, 1), t(7, 9)).await;
    element(
        &ent,
        &c,
        cast.compta.user_id,
        jour(12, 1),
        "conge_sans_solde",
        "2.00",
        "jour",
    )
    .await;
    ent.rh_importer_variables_a(c.etab, c.gest, SEC, p.id, t(7, 10))
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = now(), arretee_par_user_id = $3 \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(p.id)
    .bind(c.valid)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Fait déclaré après l'arrêté de décembre.
    element(
        &ent,
        &c,
        cast.compta.user_id,
        jour(12, 1),
        "retard_tardif",
        "1.00",
        "heure",
    )
    .await;
    let janvier = Utc.with_ymd_and_hms(2027, 1, 5, 9, 0, 0).unwrap();
    let pj = periode(
        &ent,
        &c,
        NaiveDate::from_ymd_opt(2027, 1, 1).unwrap(),
        janvier,
    )
    .await;
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, pj.id, janvier)
        .await
        .unwrap();
    assert_eq!(r.creees, 1);
    let l = ent
        .rh_variables_a(c.etab, c.gest, SEC, pj.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert!(l[0].regularisation);
    assert_eq!(l[0].mois_fait, jour(12, 1));
    assert_eq!(l[0].rubrique_code, "absp_retard_tardif_h");
    // Rejeu : toujours un seul.
    let r = ent
        .rh_importer_variables_a(c.etab, c.gest, SEC, pj.id, janvier)
        .await
        .unwrap();
    assert_eq!(r.creees, 0);
}
