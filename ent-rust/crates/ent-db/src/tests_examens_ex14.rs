//! Socle 38 examens, lot EX14 : certifications (passages, attestations), éprouvés contre PostgreSQL.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex14::{NouveauPassage, NouvelleAttestation};
use crate::service::{EntDbError, RefusMetier};
use chrono::NaiveDate;
use uuid::Uuid;

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn att() -> NouvelleAttestation {
    NouvelleAttestation {
        fichier_ref: format!("objet/{}", Uuid::new_v4()),
        empreinte: "c".repeat(64),
    }
}

#[tokio::test]
async fn ex14_passages_et_attestations() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, prof, par, par_tom) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    ent.examens_certifications_charger_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let pix = ent
        .examens_certifications_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .into_iter()
        .find(|c| c.code == "pix")
        .unwrap()
        .id;
    let jour = NaiveDate::from_ymd_opt(2026, 5, 20).unwrap();
    let passage = |cert: Uuid, eleve: Uuid, resultat: &str| NouveauPassage {
        certification_id: cert,
        eleve_id: eleve,
        passe_le: jour,
        resultat: resultat.into(),
        niveau: Some("Intermédiaire".into()),
    };

    // Droits : la gestion seule saisit.
    for (u, r) in [(cpe, "cpe"), (par, "parent"), (prof, "prof")] {
        assert!(
            interdit(
                ent.examens_certification_passage_enregistrer_for_actor(
                    etab,
                    u,
                    r,
                    passage(pix, lea, "reussi")
                )
                .await
            ),
            "{r}"
        );
        assert!(
            interdit(
                ent.examens_certification_passages_for_actor(etab, u, r, None, None)
                    .await
            ),
            "{r}"
        );
    }
    // Hors référentiel et résultat inconnu : refusés.
    assert!(refus(
        ent.examens_certification_passage_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            passage(Uuid::new_v4(), lea, "reussi")
        )
        .await
    ));
    assert!(refus(
        ent.examens_certification_passage_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            passage(pix, lea, "super")
        )
        .await
    ));

    // Échec puis réussite ; une seule réussite vivante.
    let echec = ent
        .examens_certification_passage_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            passage(pix, lea, "echoue"),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_certification_attestation_generer_for_actor(
                etab,
                adm,
                "administratif",
                echec,
                att()
            )
            .await
        ),
        "pas d'attestation sans réussite"
    );
    let ok = ent
        .examens_certification_passage_enregistrer_for_actor(
            etab,
            adm,
            "administratif",
            passage(pix, lea, "reussi"),
        )
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_certification_passage_enregistrer_for_actor(
                etab,
                adm,
                "administratif",
                passage(pix, lea, "reussi")
            )
            .await
        ),
        "deuxième réussite vivante"
    );
    assert!(refus(
        ent.examens_certification_attestation_generer_for_actor(
            etab,
            adm,
            "administratif",
            ok,
            NouvelleAttestation {
                fichier_ref: "x".into(),
                empreinte: "zz".into()
            }
        )
        .await
    ));
    ent.examens_certification_attestation_generer_for_actor(etab, adm, "administratif", ok, att())
        .await
        .unwrap();
    ent.examens_certification_attestation_generer_for_actor(etab, adm, "administratif", ok, att())
        .await
        .unwrap();
    let l = ent
        .examens_certification_passages_for_actor(etab, adm, "administratif", Some(pix), Some(lea))
        .await
        .unwrap();
    assert_eq!(
        l.iter().find(|p| p.id == ok).unwrap().attestation_version,
        Some(2)
    );

    // Lecture famille : Léa et son parent voient ; le parent de Tom ne voit rien de Léa.
    let mes = ent
        .examens_mes_certifications_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert_eq!(mes.len(), 2);
    assert!(mes.iter().any(|m| m.attestation_id.is_some()));
    assert!(ent
        .examens_mes_certifications_for_actor(etab, par_tom, "parent", lea)
        .await
        .is_err());
    assert!(ent
        .examens_mes_certifications_for_actor(etab, par, "parent", tom)
        .await
        .is_err());

    // Annulation : motif obligatoire, une seule fois ; l'attestation ne se génère plus ; une nouvelle réussite redevient possible.
    assert!(refus(
        ent.examens_certification_passage_annuler_for_actor(
            etab,
            adm,
            "administratif",
            ok,
            "  ".into()
        )
        .await
    ));
    assert!(interdit(
        ent.examens_certification_passage_annuler_for_actor(etab, cpe, "cpe", ok, "erreur".into())
            .await
    ));
    ent.examens_certification_passage_annuler_for_actor(
        etab,
        adm,
        "administratif",
        ok,
        "saisi pour le mauvais élève".into(),
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_certification_passage_annuler_for_actor(
            etab,
            adm,
            "administratif",
            ok,
            "encore".into()
        )
        .await
    ));
    assert!(conflit(
        ent.examens_certification_attestation_generer_for_actor(
            etab,
            adm,
            "administratif",
            ok,
            att()
        )
        .await
    ));
    ent.examens_certification_passage_enregistrer_for_actor(
        etab,
        adm,
        "administratif",
        passage(pix, lea, "reussi"),
    )
    .await
    .unwrap();
    assert!(ent
        .examens_mes_certifications_for_actor(etab, par, "parent", lea)
        .await
        .unwrap()
        .iter()
        .all(|m| m.passage_id != ok));

    // Élève majeur : le titulaire ne lit plus les résultats.
    let pool_maj = ent.pool_verif();
    let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool_maj)
        .await
        .unwrap();
    let mut tx = pool_maj.begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = $3, date_naissance_precision = 'jour' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(lea).bind(aujourdhui - chrono::Duration::days(19 * 366)).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    assert!(
        ent.examens_mes_certifications_for_actor(etab, par, "parent", lea)
            .await
            .is_err(),
        "parent d'un majeur"
    );

    // Les gardes SQL tiennent même hors service : suppression et réécriture refusées.
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "DELETE FROM ent_exa_certification_passage WHERE etablissement_id = $1 AND id = $2"
    )
    .bind(etab)
    .bind(ok)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("UPDATE ent_exa_certification_passage SET resultat = 'echoue' WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(ok).execute(pool).await.is_err());
}
