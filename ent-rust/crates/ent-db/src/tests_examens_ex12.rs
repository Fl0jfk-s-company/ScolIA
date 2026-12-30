//! Socle 38 examens, lot EX12 : inscriptions nationales, confirmations signées, corrections, éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex12::{NouvelleConfirmation, NouvelleInscription, OptionInscription};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use chrono::NaiveDate;
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn conf() -> NouvelleConfirmation {
    NouvelleConfirmation {
        fichier_ref: format!("objet/{}", Uuid::new_v4()),
        empreinte: "b".repeat(64),
    }
}

fn opt(nature: &str, code: &str) -> OptionInscription {
    OptionInscription {
        nature: nature.into(),
        code: code.into(),
    }
}

async fn compte_eleve(ent: &PgEnt, etab: Uuid, eleve: Uuid, naissance: NaiveDate) -> Uuid {
    let pool = ent.pool_verif();
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Élève', now(), now())")
        .bind(user).bind(format!("ex12-{}@ent.lab", user.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())").bind(user).bind(etab).execute(pool).await.unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(eleve)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())").bind(etab).bind(eleve).bind(user).execute(pool).await.unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(eleve)
        .bind(naissance)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    user
}

#[tokio::test]
async fn ex12_inscriptions_confirmation_signatures_corrections() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, cpe, par, par_tom, prof) = (
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
        cast.prof.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let u_lea = compte_eleve(
        &ent,
        etab,
        lea,
        NaiveDate::from_ymd_opt(2011, 5, 1).unwrap(),
    )
    .await;
    let u_tom = compte_eleve(
        &ent,
        etab,
        tom,
        NaiveDate::from_ymd_opt(2000, 1, 1).unwrap(),
    )
    .await;
    let nouv = |eleve: Uuid, examen: &str| NouvelleInscription {
        eleve_id: eleve,
        examen: examen.into(),
        serie: None,
        annee_id: None,
        options: vec![],
    };

    // Droits et gardes : la gestion seule prépare.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(
            interdit(
                ent.examens_inscription_preparer_for_actor(etab, u, r, nouv(lea, "dnb"))
                    .await
            ),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_inscriptions_for_actor(etab, u, r, None, None)
                    .await
            ),
            "{r}"
        );
    }
    assert!(refus(
        ent.examens_inscription_preparer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(lea, "inconnu")
        )
        .await
    ));
    let mut mauvaise = nouv(lea, "bac_general");
    mauvaise.options = vec![opt("magie", "x")];
    assert!(refus(
        ent.examens_inscription_preparer_for_actor(etab, adm, "administratif", mauvaise)
            .await
    ));

    // Léa (mineure) : bac général sans série ni option -> liste de contrôle ; INE absent compris.
    let ins = ent
        .examens_inscription_preparer_for_actor(
            etab,
            adm,
            "administratif",
            nouv(lea, "bac_general"),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_inscription_preparer_for_actor(
                etab,
                adm,
                "administratif",
                nouv(lea, "bac_general")
            )
            .await
        ),
        "une inscription vivante par examen"
    );
    let ctl = ent
        .examens_inscriptions_controle_for_actor(etab, adm, "administratif", None)
        .await
        .unwrap();
    for code in ["serie_absente", "aucune_option"] {
        assert!(
            ctl.iter()
                .any(|a| a.inscription_id == ins && a.code == code),
            "{code}"
        );
    }
    ent.examens_inscription_option_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ins,
        opt("specialite", "maths"),
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_inscription_option_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ins,
            opt("specialite", "maths")
        )
        .await
    ));
    ent.examens_inscription_option_retirer_for_actor(
        etab,
        adm,
        "administratif",
        ins,
        opt("specialite", "maths"),
    )
    .await
    .unwrap();
    ent.examens_inscription_option_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ins,
        opt("specialite", "physique"),
    )
    .await
    .unwrap();
    let ctl = ent
        .examens_inscriptions_controle_for_actor(etab, adm, "administratif", None)
        .await
        .unwrap();
    assert!(!ctl
        .iter()
        .any(|a| a.inscription_id == ins && a.code == "aucune_option"));

    // Ordre : pas de confirmation avant la saisie déclarée ; pas de dépôt avant signature.
    assert!(conflit(
        ent.examens_inscription_confirmation_deposer_for_actor(
            etab,
            adm,
            "administratif",
            ins,
            conf()
        )
        .await
    ));
    assert!(refus(
        ent.examens_inscription_confirmation_deposer_for_actor(
            etab,
            adm,
            "administratif",
            ins,
            NouvelleConfirmation {
                fichier_ref: "x".into(),
                empreinte: "zz".into()
            }
        )
        .await
    ));
    assert!(conflit(
        ent.examens_inscription_deposee_declarer_for_actor(etab, adm, "administratif", ins)
            .await
    ));
    ent.examens_inscription_saisie_declarer_for_actor(etab, adm, "administratif", ins)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_inscription_saisie_declarer_for_actor(etab, adm, "administratif", ins)
            .await
    ));
    let c1 = ent
        .examens_inscription_confirmation_deposer_for_actor(etab, adm, "administratif", ins, conf())
        .await
        .unwrap();
    let evt: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'inscriptions.confirmation_a_signer' AND eleve_id = $2").bind(etab).bind(lea).fetch_one(pool).await.unwrap();
    assert_eq!(evt, 1, "l'élève et ses titulaires sont avertis");
    assert!(
        sqlx::query("UPDATE ent_exa_inscription_confirmation SET empreinte = $2 WHERE id = $1")
            .bind(c1)
            .bind("c".repeat(64))
            .execute(pool)
            .await
            .is_err(),
        "contenu figé"
    );
    assert!(
        sqlx::query("UPDATE ent_exa_inscription_option SET code = 'x'")
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        conflit(
            ent.examens_inscription_option_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                ins,
                opt("lv1", "anglais")
            )
            .await
        ),
        "options figées après la confirmation"
    );

    // Non signées : listée, relancée ; signature : seuls les liens directs signent.
    assert!(ent
        .examens_inscriptions_non_signees_for_actor(etab, adm, "administratif", None)
        .await
        .unwrap()
        .iter()
        .any(|n| n.inscription_id == ins && n.signatures == 0));
    assert!(interdit(
        ent.examens_inscriptions_non_signees_for_actor(etab, par, "parent", None)
            .await
    ));
    ent.examens_inscription_relancer_for_actor(etab, adm, "administratif", ins)
        .await
        .unwrap();
    assert!(interdit(
        ent.examens_inscription_signer_for_actor(etab, cpe, "cpe", c1)
            .await
    ));
    assert!(
        ent.examens_inscription_signer_for_actor(etab, par_tom, "parent", c1)
            .await
            .is_err(),
        "le parent d'un autre élève ne signe pas"
    );
    let mes = ent
        .examens_mes_inscriptions_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert!(mes
        .iter()
        .any(|m| m.inscription_id == ins && m.peut_signer && m.a_signer == Some(c1)));
    assert!(
        ent.examens_mes_inscriptions_for_actor(etab, par_tom, "parent")
            .await
            .unwrap()
            .iter()
            .all(|m| m.inscription_id != ins),
        "pas l'enfant d'un autre"
    );

    // Mineure : le titulaire seul ne suffit pas, le candidat seul non plus ; les deux oui.
    let s = ent
        .examens_inscription_signer_for_actor(etab, par, "parent", c1)
        .await
        .unwrap();
    assert_eq!((s.complete, s.qualite.as_str()), (false, "titulaire"));
    assert!(
        conflit(
            ent.examens_inscription_signer_for_actor(etab, par, "parent", c1)
                .await
        ),
        "pas deux fois"
    );
    assert!(
        conflit(
            ent.examens_inscription_deposee_declarer_for_actor(etab, adm, "administratif", ins)
                .await
        ),
        "non signée"
    );
    let s = ent
        .examens_inscription_signer_for_actor(etab, u_lea, "eleve", c1)
        .await
        .unwrap();
    assert_eq!((s.complete, s.qualite.as_str()), (true, "candidat"));
    assert!(ent
        .examens_inscriptions_non_signees_for_actor(etab, adm, "administratif", None)
        .await
        .unwrap()
        .iter()
        .all(|n| n.inscription_id != ins));
    assert!(
        sqlx::query("DELETE FROM ent_exa_inscription_signature")
            .execute(pool)
            .await
            .is_err(),
        "signatures en ajout seul"
    );

    // Correction demandée par la famille ; le secrétariat traite ; reprise -> nouvelle confirmation -> nouvelles signatures.
    assert!(interdit(
        ent.examens_inscription_correction_demander_for_actor(
            etab,
            cpe,
            "cpe",
            ins,
            "option".into(),
            "x".into()
        )
        .await
    ));
    assert!(refus(
        ent.examens_inscription_correction_demander_for_actor(
            etab,
            par,
            "parent",
            ins,
            "magie".into(),
            "x".into()
        )
        .await
    ));
    let cor = ent
        .examens_inscription_correction_demander_for_actor(
            etab,
            par,
            "parent",
            ins,
            "etat_civil".into(),
            "Le prénom est mal orthographié".into(),
        )
        .await
        .unwrap();
    assert!(interdit(
        ent.examens_inscription_corrections_for_actor(etab, par, "parent", true)
            .await
    ));
    assert!(ent
        .examens_inscription_corrections_for_actor(etab, adm, "administratif", true)
        .await
        .unwrap()
        .iter()
        .any(|c| c.id == cor));
    assert!(refus(
        ent.examens_inscription_correction_traiter_for_actor(
            etab,
            adm,
            "administratif",
            cor,
            true,
            "  ".into()
        )
        .await
    ));
    ent.examens_inscription_correction_traiter_for_actor(
        etab,
        adm,
        "administratif",
        cor,
        true,
        "Corrigé dans Cyclades".into(),
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_inscription_correction_traiter_for_actor(
            etab,
            adm,
            "administratif",
            cor,
            false,
            "non".into()
        )
        .await
    ));
    ent.examens_inscription_reprendre_for_actor(etab, adm, "administratif", ins)
        .await
        .unwrap();
    ent.examens_inscription_option_ajouter_for_actor(
        etab,
        adm,
        "administratif",
        ins,
        opt("lv1", "anglais"),
    )
    .await
    .unwrap();
    let c2 = ent
        .examens_inscription_confirmation_deposer_for_actor(etab, adm, "administratif", ins, conf())
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_inscription_signer_for_actor(etab, par, "parent", c1)
                .await
        ),
        "l'ancienne version n'est plus à signer"
    );
    assert!(ent
        .examens_inscriptions_for_actor(
            etab,
            adm,
            "administratif",
            None,
            Some("bac_general".into())
        )
        .await
        .unwrap()
        .iter()
        .any(|i| i.id == ins
            && i.confirmation_version == Some(2)
            && !i.signee
            && i.options.len() == 2));
    ent.examens_inscription_signer_for_actor(etab, par, "parent", c2)
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_inscription_deposee_declarer_for_actor(etab, adm, "administratif", ins)
                .await
        ),
        "le candidat n'a pas signé la v2"
    );
    assert!(
        ent.examens_inscription_signer_for_actor(etab, u_lea, "eleve", c2)
            .await
            .unwrap()
            .complete
    );
    ent.examens_inscription_deposee_declarer_for_actor(etab, adm, "administratif", ins)
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_inscription_reprendre_for_actor(etab, adm, "administratif", ins)
            .await
    ));

    // Retrait : motif obligatoire, définitif ; l'inscription peut être refaite ensuite.
    assert!(refus(
        ent.examens_inscription_retirer_for_actor(etab, adm, "administratif", ins, " ".into())
            .await
    ));
    ent.examens_inscription_retirer_for_actor(
        etab,
        adm,
        "administratif",
        ins,
        "Changement de série".into(),
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_inscription_retirer_for_actor(etab, adm, "administratif", ins, "encore".into())
            .await
    ));
    assert!(sqlx::query("DELETE FROM ent_exa_inscription")
        .execute(pool)
        .await
        .is_err());
    ent.examens_inscription_preparer_for_actor(
        etab,
        adm,
        "administratif",
        nouv(lea, "bac_general"),
    )
    .await
    .unwrap();

    // Tom (majeur) : il signe seul ; son parent n'a ni la main ni la vue.
    let it = ent
        .examens_inscription_preparer_for_actor(
            etab,
            adm,
            "administratif",
            NouvelleInscription {
                serie: Some("S".into()),
                ..nouv(tom, "cap")
            },
        )
        .await
        .unwrap();
    ent.examens_inscription_saisie_declarer_for_actor(etab, adm, "administratif", it)
        .await
        .unwrap();
    let ct = ent
        .examens_inscription_confirmation_deposer_for_actor(etab, adm, "administratif", it, conf())
        .await
        .unwrap();
    assert!(ent
        .examens_mes_inscriptions_for_actor(etab, par_tom, "parent")
        .await
        .unwrap()
        .iter()
        .all(|m| m.inscription_id != it));
    assert!(
        conflit(
            ent.examens_inscription_signer_for_actor(etab, par_tom, "parent", ct)
                .await
        ),
        "le parent d'un majeur ne signe pas"
    );
    assert!(ent
        .examens_inscription_correction_demander_for_actor(
            etab,
            par_tom,
            "parent",
            it,
            "autre".into(),
            "x".into()
        )
        .await
        .is_err());
    assert!(
        ent.examens_inscription_signer_for_actor(etab, u_tom, "eleve", ct)
            .await
            .unwrap()
            .complete,
        "le majeur signe seul"
    );
    ent.examens_inscription_deposee_declarer_for_actor(etab, adm, "administratif", it)
        .await
        .unwrap();
}
