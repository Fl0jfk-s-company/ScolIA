//! Socle 35 inclusion, lot IN5b : bilans des professeurs avant la réunion (demande, saisie scellée, lecture du référent),
//! éprouvé contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in5a::{AnnulerReunion, PlanifierReunion};
use crate::inclusion_in5b::{DemanderBilans, NouveauBilan};
use crate::service::EntDbError;
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn bilan(m: &str, t: &str) -> NouveauBilan {
    NouveauBilan {
        matiere: m.into(),
        texte: t.into(),
    }
}

#[tokio::test]
async fn in5b_bilans_des_professeurs_avant_la_reunion() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof, compta, par) = (
        cast.direction.user_id,
        cast.prof.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
    );
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();
    let aujourdhui: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let plan = |j| PlanifierReunion {
        eleve_id: lea,
        nature: "ess".into(),
        jour: j,
        heure: None,
        lieu: None,
        dossier_id: None,
    };
    let r = ent
        .inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            plan(aujourdhui + Duration::days(10)),
        )
        .await
        .unwrap();

    // Avant la demande : rien à rédiger, rien à saisir.
    assert!(ent
        .inclusion_mes_bilans_a_rediger_for_actor(etab, prof, "prof")
        .await
        .unwrap()
        .is_empty());
    assert!(refus(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("Maths", "Participe bien")
        )
        .await
    ));

    // Demander : gestionnaires seulement ; la limite se place avant la réunion ; une seule fois.
    assert!(interdit(
        ent.inclusion_reunion_bilans_demander_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            DemanderBilans { limite: None }
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_reunion_bilans_demander_for_actor(
            etab,
            par,
            "parent",
            r.id,
            DemanderBilans { limite: None }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_bilans_demander_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            DemanderBilans {
                limite: Some(aujourdhui + Duration::days(11))
            }
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_bilans_demander_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            DemanderBilans {
                limite: Some(aujourdhui - Duration::days(1))
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_bilans_demander_for_actor(
            etab,
            dir,
            "direction",
            Uuid::new_v4(),
            DemanderBilans { limite: None }
        )
        .await
    ));
    let limite = aujourdhui + Duration::days(5);
    ent.inclusion_reunion_bilans_demander_for_actor(
        etab,
        dir,
        "direction",
        r.id,
        DemanderBilans {
            limite: Some(limite),
        },
    )
    .await
    .unwrap();
    assert!(refus(
        ent.inclusion_reunion_bilans_demander_for_actor(
            etab,
            dir,
            "direction",
            r.id,
            DemanderBilans { limite: None }
        )
        .await
    ));
    assert_eq!(evenements(&ent, etab, "inclusion.bilan_demande").await, 1);

    // Le professeur de l'élève retrouve sa demande ; la famille et la comptabilité n'en voient aucune.
    let a = ent
        .inclusion_mes_bilans_a_rediger_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert_eq!(
        (
            a.len(),
            a[0].reunion_id,
            a[0].limite,
            a[0].deja_rediges.len()
        ),
        (1, r.id, Some(limite), 0)
    );
    assert!(ent
        .inclusion_mes_bilans_a_rediger_for_actor(etab, par, "parent")
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .inclusion_mes_bilans_a_rediger_for_actor(etab, compta, "compta")
        .await
        .unwrap()
        .is_empty());

    // Saisie : droits, contenu sans diagnostic, un bilan par matière, texte scellé au repos.
    assert!(interdit(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            par,
            "parent",
            r.id,
            bilan("Maths", "Participe bien")
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            compta,
            "compta",
            r.id,
            bilan("Maths", "Participe bien")
        )
        .await
    ));
    assert!(introuvable(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            Uuid::new_v4(),
            bilan("Maths", "Participe bien")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("", "Participe bien")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("Maths", "   ")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("Maths", &"x".repeat(4001))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("Maths", "Il est dyslexique et se fatigue vite")
        )
        .await
    ));
    let b = ent
        .inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("Maths", "Participe bien, a besoin de consignes écrites"),
        )
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_reunion_bilan_saisir_for_actor(
                etab,
                prof,
                "prof",
                r.id,
                bilan("maths", "Autre texte")
            )
            .await
        ),
        "un par matière"
    );
    ent.inclusion_reunion_bilan_saisir_for_actor(
        etab,
        prof,
        "prof",
        r.id,
        bilan("Histoire", "Rend ses travaux en retard"),
    )
    .await
    .unwrap();
    let stocke: String =
        sqlx::query_scalar("SELECT texte FROM ent_inc_reunion_bilan WHERE id = $1")
            .bind(b)
            .fetch_one(pool)
            .await
            .unwrap();
    assert!(
        stocke.starts_with("enc:v1:") && !stocke.contains("consignes"),
        "texte scellé au repos"
    );
    let a = ent
        .inclusion_mes_bilans_a_rediger_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert_eq!(
        a[0].deja_rediges,
        vec!["Histoire".to_string(), "Maths".to_string()]
    );

    // Lecture : référent ou direction seulement ; tracée ; jamais de modification.
    assert!(interdit(
        ent.inclusion_reunion_bilans_for_actor(etab, prof, "prof", r.id)
            .await
    ));
    assert!(interdit(
        ent.inclusion_reunion_bilans_for_actor(etab, par, "parent", r.id)
            .await
    ));
    let lus = ent
        .inclusion_reunion_bilans_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert_eq!(
        (lus.bilans.len(), lus.demande.as_ref().map(|d| d.limite)),
        (2, Some(Some(limite)))
    );
    assert!(lus
        .bilans
        .iter()
        .any(|x| x.id == b && x.auteur == prof && x.texte.contains("consignes écrites")));
    let traces: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_acces WHERE etablissement_id = $1 AND objet = 'reunion' AND action = 'lire' AND eleve_id = $2")
        .bind(etab).bind(lea).fetch_one(pool).await.unwrap();
    assert!(traces >= 1);
    assert!(
        sqlx::query("UPDATE ent_inc_reunion_bilan SET matiere = 'X' WHERE id = $1")
            .bind(b)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_bilan_demande WHERE reunion_id = $1")
            .bind(r.id)
            .execute(pool)
            .await
            .is_err()
    );

    // Texte de 4000 caractères accentués : accepté (la contrainte SQL suit le scellement), puis plafond par auteur.
    ent.inclusion_reunion_bilan_saisir_for_actor(
        etab,
        prof,
        "prof",
        r.id,
        bilan("Français", &"é".repeat(4000)),
    )
    .await
    .unwrap();
    for m in 0..7 {
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan(&format!("Matière {m}"), "Écoute"),
        )
        .await
        .unwrap();
    }
    assert!(
        refus(
            ent.inclusion_reunion_bilan_saisir_for_actor(
                etab,
                prof,
                "prof",
                r.id,
                bilan("Une de trop", "Écoute")
            )
            .await
        ),
        "dix au plus"
    );

    // Réunion annulée : plus de bilan, plus de demande à rédiger ; la limite dépassée clôt aussi la collecte.
    ent.inclusion_reunion_annuler_for_actor(
        etab,
        dir,
        "direction",
        r.id,
        AnnulerReunion {
            motif: "sans_objet".into(),
        },
    )
    .await
    .unwrap();
    assert!(refus(
        ent.inclusion_reunion_bilan_saisir_for_actor(
            etab,
            prof,
            "prof",
            r.id,
            bilan("Sciences", "Curieux")
        )
        .await
    ));
    assert!(ent
        .inclusion_mes_bilans_a_rediger_for_actor(etab, prof, "prof")
        .await
        .unwrap()
        .is_empty());
    let r2 = ent
        .inclusion_reunion_planifier_for_actor(
            etab,
            dir,
            "direction",
            plan(aujourdhui + Duration::days(3)),
        )
        .await
        .unwrap();
    ent.inclusion_reunion_bilans_demander_for_actor(
        etab,
        dir,
        "direction",
        r2.id,
        DemanderBilans {
            limite: Some(aujourdhui),
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.inclusion_mes_bilans_a_rediger_for_actor(etab, prof, "prof")
            .await
            .unwrap()
            .len(),
        1,
        "limite = aujourd'hui : encore ouverte"
    );
}
