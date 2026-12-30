//! Socle 35 inclusion, lot IN2a : besoins signalés, dossiers en préparation, avis du médecin (R-INC1, R-INC3, R-INC4),
//! éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, evenements, interdit, labo, refus, INF};
use crate::inclusion_in2::{ClorePayload, NouveauBesoin, OuvrirDossier, RendreAvisInclusion};

fn ouvrir(eleve: uuid::Uuid, piste: &str, besoin: Option<uuid::Uuid>) -> OuvrirDossier {
    OuvrirDossier {
        eleve_id: eleve,
        piste: piste.into(),
        echeance: None,
        besoin_id: besoin,
    }
}

#[tokio::test]
async fn in2_besoin_dossier_et_avis_du_medecin() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof) = (cast.direction.user_id, cast.prof.user_id);
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    let b = |texte: &str| NouveauBesoin {
        eleve_id: lea,
        texte: texte.into(),
    };

    // Signaler : sans diagnostic, court, par une personne qui connaît l'élève ; famille, comptabilité, administrateur : non.
    for (u, r) in [
        (cast.parent_lea.user_id, "parent"),
        (cast.compta.user_id, "compta"),
        (cast.admin.user_id, "admin"),
        (cast.administratif.user_id, "administratif"),
    ] {
        assert!(
            interdit(
                ent.inclusion_besoin_signaler_for_actor(etab, u, r, b("Difficultés en lecture"))
                    .await
            ),
            "{r}"
        );
    }
    assert!(refus(
        ent.inclusion_besoin_signaler_for_actor(etab, dir, "direction", b("Léa est dyslexique"))
            .await
    ));
    assert!(refus(
        ent.inclusion_besoin_signaler_for_actor(etab, dir, "direction", b("   "))
            .await
    ));
    assert!(refus(
        ent.inclusion_besoin_signaler_for_actor(etab, dir, "direction", b(&"a".repeat(301)))
            .await
    ));
    let besoin = ent
        .inclusion_besoin_signaler_for_actor(
            etab,
            prof,
            "prof",
            b("Difficultés durables en lecture à voix haute"),
        )
        .await
        .unwrap();
    // Scellé au repos ; le signaleur ne relit rien ; seuls les gestionnaires lisent la file.
    let stocke: String =
        sqlx::query_scalar("SELECT texte FROM ent_inc_besoin_signale WHERE id = $1")
            .bind(besoin)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(stocke.starts_with("enc:"), "texte scellé : {stocke}");
    assert!(interdit(
        ent.inclusion_besoins_for_actor(etab, prof, "prof").await
    ));
    let file = ent
        .inclusion_besoins_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(file.len(), 1);
    assert_eq!(
        file[0].texte,
        "Difficultés durables en lecture à voix haute"
    );
    assert_eq!(evenements(&ent, etab, "inclusion.besoin_signale").await, 1);

    // Dossier : ni famille ni professeur ; piste inconnue refusée ; le besoin est traité et lié.
    assert!(interdit(
        ent.inclusion_dossier_ouvrir_for_actor(
            etab,
            prof,
            "prof",
            ouvrir(lea, "pap", Some(besoin))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_dossier_ouvrir_for_actor(etab, dir, "direction", ouvrir(lea, "aucune", None))
            .await
    ));
    assert!(matches!(
        ent.inclusion_dossier_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            ouvrir(uuid::Uuid::new_v4(), "pap", None)
        )
        .await,
        Err(crate::service::EntDbError::Domain(
            domain_eleve::DomainError::NotFound
        ))
    ));
    assert!(matches!(
        ent.inclusion_dossiers_for_actor(etab, dir, "direction", Some(uuid::Uuid::new_v4()), false)
            .await,
        Err(crate::service::EntDbError::Domain(
            domain_eleve::DomainError::NotFound
        ))
    ));
    let pap = ent
        .inclusion_dossier_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            ouvrir(lea, "pap", Some(besoin)),
        )
        .await
        .unwrap();
    assert_eq!(
        (pap.piste.as_str(), pap.etape.as_str(), pap.etapes.len()),
        ("pap", "preparation", 1)
    );
    assert!(
        refus(
            ent.inclusion_dossier_ouvrir_for_actor(
                etab,
                dir,
                "direction",
                ouvrir(lea, "pap", None)
            )
            .await
        ),
        "un dossier par piste"
    );
    assert!(ent
        .inclusion_besoins_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .is_empty());
    let lie: Option<uuid::Uuid> =
        sqlx::query_scalar("SELECT dossier_id FROM ent_inc_besoin_signale WHERE id = $1")
            .bind(besoin)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(lie, Some(pap.id));
    assert!(interdit(
        ent.inclusion_dossier_for_actor(etab, prof, "prof", pap.id)
            .await
    ));
    assert!(interdit(
        ent.inclusion_dossiers_for_actor(etab, cast.parent_lea.user_id, "parent", None, false)
            .await
    ));

    // PPRE : la rédaction s'ouvre sans avis ; un PAP, non (R-INC4).
    let ppre = ent
        .inclusion_dossier_ouvrir_for_actor(etab, dir, "direction", ouvrir(tom, "ppre", None))
        .await
        .unwrap();
    assert_eq!(
        ent.inclusion_dossier_redaction_for_actor(etab, dir, "direction", ppre.id)
            .await
            .unwrap()
            .etape,
        "redaction"
    );
    assert!(
        refus(
            ent.inclusion_dossier_redaction_for_actor(etab, dir, "direction", ppre.id)
                .await
        ),
        "déjà en rédaction"
    );
    assert!(
        refus(
            ent.inclusion_dossier_redaction_for_actor(etab, dir, "direction", pap.id)
                .await
        ),
        "PAP : avis d'abord"
    );
    assert!(
        refus(
            ent.inclusion_avis_demander_for_actor(etab, dir, "direction", ppre.id)
                .await
        ),
        "l'avis ne concerne que le PAP"
    );

    // Avis : exige le niveau santé N-1 ; le médecin du cercle seul répond, sans motif.
    assert!(
        refus(
            ent.inclusion_avis_demander_for_actor(etab, dir, "direction", pap.id)
                .await
        ),
        "N-0 : pas d'avis"
    );
    let (inf, med) = cercle(&ent, &cast).await;
    assert!(interdit(
        ent.inclusion_avis_demander_for_actor(etab, prof, "prof", pap.id)
            .await
    ));
    let v = ent
        .inclusion_avis_demander_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    assert_eq!((v.etape.as_str(), v.avis.len()), ("avis", 1));
    assert!(
        refus(
            ent.inclusion_avis_demander_for_actor(etab, dir, "direction", pap.id)
                .await
        ),
        "une demande en attente"
    );
    assert!(
        interdit(ent.inclusion_avis_a_rendre_for_actor(etab, inf, INF).await),
        "l'infirmière n'est pas le médecin"
    );
    assert!(interdit(
        ent.inclusion_avis_a_rendre_for_actor(etab, dir, "direction")
            .await
    ));
    let a = ent
        .inclusion_avis_a_rendre_for_actor(etab, med, INF)
        .await
        .unwrap();
    assert_eq!((a.len(), a[0].eleve_id), (1, lea));
    assert!(interdit(
        ent.inclusion_avis_rendre_for_actor(
            etab,
            inf,
            INF,
            pap.id,
            RendreAvisInclusion {
                sens: "favorable".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_avis_rendre_for_actor(
            etab,
            med,
            INF,
            pap.id,
            RendreAvisInclusion {
                sens: "peut-etre".into()
            }
        )
        .await
    ));
    // Défavorable : le dossier reste à l'avis ; une nouvelle demande est possible ; favorable : la rédaction s'ouvre.
    ent.inclusion_avis_rendre_for_actor(
        etab,
        med,
        INF,
        pap.id,
        RendreAvisInclusion {
            sens: "defavorable".into(),
        },
    )
    .await
    .unwrap();
    assert!(
        refus(
            ent.inclusion_avis_rendre_for_actor(
                etab,
                med,
                INF,
                pap.id,
                RendreAvisInclusion {
                    sens: "favorable".into()
                }
            )
            .await
        ),
        "avis rendu une fois"
    );
    assert!(ent
        .inclusion_avis_a_rendre_for_actor(etab, med, INF)
        .await
        .unwrap()
        .is_empty());
    ent.inclusion_avis_demander_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    ent.inclusion_avis_rendre_for_actor(
        etab,
        med,
        INF,
        pap.id,
        RendreAvisInclusion {
            sens: "favorable".into(),
        },
    )
    .await
    .unwrap();
    let v = ent
        .inclusion_dossier_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    assert_eq!(v.etape, "redaction");
    assert_eq!(
        v.avis
            .iter()
            .filter_map(|x| x.sens.as_deref())
            .collect::<Vec<_>>(),
        vec!["defavorable", "favorable"]
    );
    assert_eq!(
        v.etapes
            .iter()
            .map(|e| e.etape.as_str())
            .collect::<Vec<_>>(),
        vec!["preparation", "avis", "redaction"]
    );
    assert_eq!(evenements(&ent, etab, "inclusion.avis_recu").await, 2);

    // Clôture motivée, une fois ; plus aucune écriture ; la base refuse suppression et réécriture.
    assert!(refus(
        ent.inclusion_dossier_clore_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            ClorePayload {
                motif: "caprice".into()
            }
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_dossier_clore_for_actor(
            etab,
            prof,
            "prof",
            pap.id,
            ClorePayload {
                motif: "refus".into()
            }
        )
        .await
    ));
    let v = ent
        .inclusion_dossier_clore_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            ClorePayload {
                motif: "besoin_couvert".into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(
        (v.etape.as_str(), v.motif_fin.as_deref()),
        ("clos", Some("besoin_couvert"))
    );
    assert!(refus(
        ent.inclusion_dossier_clore_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            ClorePayload {
                motif: "refus".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_avis_demander_for_actor(etab, dir, "direction", pap.id)
            .await
    ));
    let pool = ent.pool_verif();
    assert!(sqlx::query("DELETE FROM ent_inc_dossier WHERE id = $1")
        .bind(pap.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_inc_dossier SET echeance = DATE '2030-01-01' WHERE id = $1")
            .bind(pap.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_dossier_etape WHERE dossier_id = $1")
            .bind(pap.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_inc_avis SET sens = 'favorable' WHERE dossier_id = $1")
            .bind(pap.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Après la clôture, une nouvelle ouverture sur la même piste est permise ; les clos se listent à la demande.
    ent.inclusion_dossier_ouvrir_for_actor(etab, dir, "direction", ouvrir(lea, "pap", None))
        .await
        .unwrap();
    assert_eq!(
        ent.inclusion_dossiers_for_actor(etab, dir, "direction", Some(lea), true)
            .await
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        ent.inclusion_dossiers_for_actor(etab, dir, "direction", Some(lea), false)
            .await
            .unwrap()
            .len(),
        1
    );
    // Besoin classé sans suite : sort de la file, une fois.
    let b2 = ent
        .inclusion_besoin_signaler_for_actor(
            etab,
            dir,
            "direction",
            NouveauBesoin {
                eleve_id: tom,
                texte: "Fatigue en fin de journée".into(),
            },
        )
        .await
        .unwrap();
    ent.inclusion_besoin_sans_suite_for_actor(etab, dir, "direction", b2)
        .await
        .unwrap();
    assert!(ent
        .inclusion_besoin_sans_suite_for_actor(etab, dir, "direction", b2)
        .await
        .is_err());
    // Les listes tracent chaque élève dont elles servent le nom (journal d'un élève), sans contenu.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE etablissement_id = $1 AND eleve_id = $2 AND action = 'lister'")
        .bind(etab).bind(lea).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(n >= 2, "{n}");
    // Le journal garde la trace de l'ouverture du dossier, sans contenu.
    let j = ent
        .inclusion_journal_for_actor(etab, dir, "direction", Some(lea), None)
        .await
        .unwrap();
    assert!(j.iter().any(|l| l.objet == "dossier" && l.action == "lire"));
}
