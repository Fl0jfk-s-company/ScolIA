//! Socle 35 inclusion, lot IN3b : lecture, application et non-application des mesures (R-INC23), éprouvés contre
//! PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in2::OuvrirDossier;
use crate::inclusion_in2b::{CreerVersion, SignerVersion};
use crate::inclusion_in3b::{
    AccuserLecture, NoterApplication, SignalerNonApplication, TraiterSignalement,
};
use crate::service::EntDbError;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn note(eleve: uuid::Uuid, code: &str, statut: &str, motif: Option<&str>) -> NoterApplication {
    NoterApplication {
        eleve_id: eleve,
        code: code.into(),
        statut: statut.into(),
        motif: motif.map(String::from),
    }
}

fn signal(eleve: uuid::Uuid, code: &str) -> SignalerNonApplication {
    SignalerNonApplication {
        eleve_id: eleve,
        code: code.into(),
    }
}

#[tokio::test]
async fn in3b_lecture_application_et_non_application_des_mesures() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof, compta) = (
        cast.direction.user_id,
        cast.prof.user_id,
        cast.compta.user_id,
    );
    let (par, par_tom) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();

    // Avant toute mesure en vigueur : rien à lire, à noter ni à signaler.
    assert!(introuvable(
        ent.inclusion_mesures_accuser_for_actor(
            etab,
            prof,
            "prof",
            AccuserLecture { eleve_id: lea }
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_non_application_signaler_for_actor(
            etab,
            par,
            "parent",
            signal(lea, "lecteur")
        )
        .await
    ));
    assert!(ent
        .inclusion_mesures_non_lues_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .is_empty());

    // Un PPRE en vigueur : tiers-temps et lecteur.
    let d = ent
        .inclusion_dossier_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            OuvrirDossier {
                eleve_id: lea,
                piste: "ppre".into(),
                echeance: None,
                besoin_id: None,
            },
        )
        .await
        .unwrap();
    ent.inclusion_dossier_redaction_for_actor(etab, dir, "direction", d.id)
        .await
        .unwrap();
    let v = ent
        .inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            d.id,
            CreerVersion {
                codes: vec!["tiers_temps".into(), "lecteur".into()],
            },
        )
        .await
        .unwrap();
    ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v.id)
        .await
        .unwrap();
    let sg = |p: &str| SignerVersion {
        partie: p.into(),
        empreinte: v.empreinte.clone(),
    };
    ent.inclusion_version_signer_for_actor(etab, dir, "direction", v.id, sg("chef"))
        .await
        .unwrap();
    ent.inclusion_version_signer_for_actor(etab, par, "parent", v.id, sg("titulaire"))
        .await
        .unwrap();

    // Tableau « mesures non lues » : référent seulement ; aucune lecture, pas encore à relancer.
    assert!(interdit(
        ent.inclusion_mesures_non_lues_for_actor(etab, prof, "prof")
            .await
    ));
    let nl = ent
        .inclusion_mesures_non_lues_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        (nl.len(), nl[0].eleve_id, nl[0].a_relancer),
        (1, lea, false)
    );
    let avant = ent
        .inclusion_mes_eleves_amenages_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert!(
        avant.iter().any(|e| e.eleve_id == lea && !e.lu),
        "pas encore lue par ce professeur"
    );
    // Accusé de lecture : le personnel de l'élève seulement ; idempotent ; sert les libellés, sans dispositif.
    assert!(interdit(
        ent.inclusion_mesures_accuser_for_actor(
            etab,
            par,
            "parent",
            AccuserLecture { eleve_id: lea }
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_mesures_accuser_for_actor(
            etab,
            compta,
            "compta",
            AccuserLecture { eleve_id: lea }
        )
        .await
    ));
    let m = ent
        .inclusion_mesures_accuser_for_actor(etab, prof, "prof", AccuserLecture { eleve_id: lea })
        .await
        .unwrap();
    assert_eq!(
        m.iter().map(|x| x.code.as_str()).collect::<Vec<_>>(),
        vec!["lecteur", "tiers_temps"]
    );
    assert!(m.iter().all(|x| !x.libelle.is_empty()));
    assert_eq!(
        ent.inclusion_mesures_accuser_for_actor(
            etab,
            prof,
            "prof",
            AccuserLecture { eleve_id: lea }
        )
        .await
        .unwrap()
        .len(),
        2
    );
    assert!(ent
        .inclusion_mesures_non_lues_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .is_empty());
    // Liste du professeur : ses élèves à mesure en vigueur, lus ; la famille et la compta n'y ont pas accès.
    let mes = ent
        .inclusion_mes_eleves_amenages_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert!(
        mes.iter()
            .any(|e| e.eleve_id == lea && e.lu && e.mesures.len() == 2),
        "Léa figure, lue, avec ses deux mesures"
    );
    assert!(interdit(
        ent.inclusion_mes_eleves_amenages_for_actor(etab, par, "parent")
            .await
    ));
    // INC-162 : la feuille d'appel ne demande que ses élèves.
    assert!(ent
        .inclusion_amenages_parmi_for_actor(etab, prof, "prof", Some(&[lea]))
        .await
        .unwrap()
        .iter()
        .all(|e| e.eleve_id == lea));
    assert!(ent
        .inclusion_amenages_parmi_for_actor(etab, prof, "prof", Some(&[]))
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.inclusion_mes_eleves_amenages_for_actor(etab, compta, "compta")
            .await
    ));
    assert_eq!(evenements(&ent, etab, "inclusion.mesures_lues").await, 2);
    assert!(
        sqlx::query("DELETE FROM ent_inc_lecture_mesures WHERE user_id = $1")
            .bind(prof)
            .execute(pool)
            .await
            .is_err()
    );

    // Application : motif exigé si impossible, interdit sinon ; mesure diffusée seulement ; une note par jour.
    assert!(refus(
        ent.inclusion_application_noter_for_actor(
            etab,
            prof,
            "prof",
            note(lea, "tiers_temps", "impossible", None)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_application_noter_for_actor(
            etab,
            prof,
            "prof",
            note(lea, "tiers_temps", "impossible", Some("paresse"))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_application_noter_for_actor(
            etab,
            prof,
            "prof",
            note(lea, "tiers_temps", "appliquee", Some("temps"))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_application_noter_for_actor(
            etab,
            prof,
            "prof",
            note(lea, "tiers_temps", "peut-etre", None)
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_application_noter_for_actor(
            etab,
            prof,
            "prof",
            note(lea, "calculatrice", "appliquee", None)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_application_noter_for_actor(
            etab,
            par,
            "parent",
            note(lea, "tiers_temps", "appliquee", None)
        )
        .await
    ));
    ent.inclusion_application_noter_for_actor(
        etab,
        prof,
        "prof",
        note(lea, "tiers_temps", "appliquee", None),
    )
    .await
    .unwrap();
    assert!(
        refus(
            ent.inclusion_application_noter_for_actor(
                etab,
                prof,
                "prof",
                note(lea, "tiers_temps", "appliquee", None)
            )
            .await
        ),
        "une note par jour"
    );
    ent.inclusion_application_noter_for_actor(
        etab,
        prof,
        "prof",
        note(lea, "lecteur", "impossible", Some("materiel")),
    )
    .await
    .unwrap();
    // R-INC23 : ni journal ni événement nominatif pour une note d'application.
    let traces: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE acteur_user_id = $1 AND objet = 'mesure' AND action = 'creer'")
        .bind(prof).fetch_one(pool).await.unwrap();
    assert_eq!(
        (
            traces,
            evenements(&ent, etab, "inclusion.application_notee").await
        ),
        (0, 0)
    );
    assert!(sqlx::query(
        "UPDATE ent_inc_application SET statut = 'appliquee', motif = NULL WHERE user_id = $1"
    )
    .bind(prof)
    .execute(pool)
    .await
    .is_err());
    // Agrégat par mesure pour le référent : ni professeur, ni classement.
    assert!(interdit(
        ent.inclusion_application_synthese_for_actor(etab, prof, "prof")
            .await
    ));
    let s = ent
        .inclusion_application_synthese_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        s.iter()
            .map(|x| (x.code.as_str(), x.appliquees, x.impossibles))
            .collect::<Vec<_>>(),
        vec![("lecteur", 0, 1), ("tiers_temps", 1, 0)]
    );
    assert!(!serde_json::to_string(&s)
        .unwrap()
        .contains(&prof.to_string()));

    // Non-application signalée : la famille de l'élève seulement, une mesure diffusée, une demande ouverte à la fois.
    assert!(interdit(
        ent.inclusion_non_application_signaler_for_actor(
            etab,
            par_tom,
            "parent",
            signal(lea, "lecteur")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_non_application_signaler_for_actor(
            etab,
            prof,
            "prof",
            signal(lea, "lecteur")
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_non_application_signaler_for_actor(
            etab,
            par,
            "parent",
            signal(lea, "calculatrice")
        )
        .await
    ));
    let sid = ent
        .inclusion_non_application_signaler_for_actor(etab, par, "parent", signal(lea, "lecteur"))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_non_application_signaler_for_actor(
                etab,
                par,
                "parent",
                signal(lea, "lecteur")
            )
            .await
        ),
        "déjà en attente"
    );
    assert_eq!(evenements(&ent, etab, "inclusion.non_application").await, 1);
    let mien = ent
        .inclusion_mes_signalements_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert_eq!((mien.len(), mien[0].reponse.is_none()), (1, true));
    assert!(ent
        .inclusion_mes_signalements_for_actor(etab, par_tom, "parent")
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.inclusion_mes_signalements_for_actor(etab, prof, "prof")
            .await
    ));
    // Le référent voit l'élève, la mesure et l'origine : jamais un professeur ; il répond par un code, une fois.
    assert!(interdit(
        ent.inclusion_signalements_for_actor(etab, prof, "prof")
            .await
    ));
    assert!(interdit(
        ent.inclusion_signalements_for_actor(etab, par, "parent")
            .await
    ));
    let l = ent
        .inclusion_signalements_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        (l.len(), l[0].origine.as_str(), l[0].code.as_str()),
        (1, "famille", "lecteur")
    );
    assert!(interdit(
        ent.inclusion_signalement_traiter_for_actor(
            etab,
            prof,
            "prof",
            sid,
            TraiterSignalement {
                reponse: "corrigee".into()
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_signalement_traiter_for_actor(
            etab,
            dir,
            "direction",
            sid,
            TraiterSignalement {
                reponse: "bof".into()
            }
        )
        .await
    ));
    ent.inclusion_signalement_traiter_for_actor(
        etab,
        dir,
        "direction",
        sid,
        TraiterSignalement {
            reponse: "expliquee".into(),
        },
    )
    .await
    .unwrap();
    assert!(ent
        .inclusion_signalement_traiter_for_actor(
            etab,
            dir,
            "direction",
            sid,
            TraiterSignalement {
                reponse: "corrigee".into()
            }
        )
        .await
        .is_err());
    let mien = ent
        .inclusion_mes_signalements_for_actor(etab, par, "parent")
        .await
        .unwrap();
    assert_eq!(mien[0].reponse.as_deref(), Some("expliquee"));
    assert!(sqlx::query("DELETE FROM ent_inc_signalement WHERE id = $1")
        .bind(sid)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_inc_signalement SET reponse = 'corrigee' WHERE id = $1")
            .bind(sid)
            .execute(pool)
            .await
            .is_err()
    );
    // Réponse donnée : une nouvelle demande est possible ; classée sans suite, elle ne se redépose pas aussitôt.
    let sid2 = ent
        .inclusion_non_application_signaler_for_actor(etab, par, "parent", signal(lea, "lecteur"))
        .await
        .unwrap();
    ent.inclusion_signalement_traiter_for_actor(
        etab,
        dir,
        "direction",
        sid2,
        TraiterSignalement {
            reponse: "sans_suite".into(),
        },
    )
    .await
    .unwrap();
    assert!(
        refus(
            ent.inclusion_non_application_signaler_for_actor(
                etab,
                par,
                "parent",
                signal(lea, "lecteur")
            )
            .await
        ),
        "sans suite : 7 jours"
    );
    // Titulaire qui n'a plus l'autorité (élève majeur) : plus de lecture de ses signalements.
    let ancienne: Option<chrono::NaiveDate> =
        sqlx::query_scalar("SELECT date_naissance FROM ent_eleve WHERE id = $1")
            .bind(lea)
            .fetch_one(pool)
            .await
            .unwrap();
    let majeur = chrono::NaiveDate::from_ymd_opt(2000, 1, 1);
    for d in [majeur, ancienne] {
        let mut tx = pool.begin().await.unwrap();
        sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
            .execute(&mut *tx)
            .await
            .unwrap();
        sqlx::query("UPDATE ent_eleve SET date_naissance = $2 WHERE id = $1")
            .bind(lea)
            .bind(d)
            .execute(&mut *tx)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        let n = ent
            .inclusion_mes_signalements_for_actor(etab, par, "parent")
            .await
            .unwrap()
            .len();
        assert_eq!(n, if d == majeur { 0 } else { 2 });
    }
    assert_eq!(
        evenements(&ent, etab, "inclusion.non_application_traitee").await,
        2
    );
}
