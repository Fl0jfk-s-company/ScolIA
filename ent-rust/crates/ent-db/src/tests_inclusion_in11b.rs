//! Socle 35 inclusion, lot IN11b : mes mesures expliquées et retour de l'élève (INC-282, 283), éprouvés contre PostgreSQL
//! (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{evenements, interdit, labo, refus};
use crate::inclusion_in11b::DonnerRetour;
use crate::inclusion_in2::OuvrirDossier;
use crate::inclusion_in2b::{CreerVersion, SignerVersion};
use crate::service::EntDbError;
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn retour(eleve: Uuid, code: &str, avis: &str) -> DonnerRetour {
    DonnerRetour {
        eleve_id: eleve,
        code: code.into(),
        avis: avis.into(),
    }
}

#[tokio::test]
async fn in11b_mes_mesures_expliquees_et_retour_de_l_eleve() {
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

    // Le compte de l'élève.
    let eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Élève', now(), now())")
        .bind(eleve).bind(format!("eleve-{}@ent.lab", eleve.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())")
        .bind(eleve).bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())
                 ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id")
        .bind(etab).bind(lea).bind(eleve).execute(pool).await.unwrap();

    // Avant toute mesure en vigueur : rien à expliquer, rien à noter.
    assert!(ent
        .inclusion_mes_mesures_for_actor(etab, par, "parent", lea)
        .await
        .unwrap()
        .is_empty());
    assert!(introuvable(
        ent.inclusion_retour_eleve_donner_for_actor(
            etab,
            eleve,
            "eleve",
            retour(lea, "tiers_temps", "aide")
        )
        .await
    ));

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

    // Mes mesures : l'élève et son titulaire, avec une explication adaptée ; personne d'autre.
    let m = ent
        .inclusion_mes_mesures_for_actor(etab, eleve, "eleve", lea)
        .await
        .unwrap();
    assert_eq!(m.len(), 2);
    assert!(m.iter().any(|x| x.code == "tiers_temps"
        && x.explication.contains("plus de temps")
        && x.avis.is_none()));
    assert!(m
        .iter()
        .all(|x| !x.explication.to_lowercase().contains("dys")
            && !x.explication.to_lowercase().contains("handicap")));
    assert_eq!(
        ent.inclusion_mes_mesures_for_actor(etab, par, "parent", lea)
            .await
            .unwrap()
            .len(),
        2
    );
    assert!(interdit(
        ent.inclusion_mes_mesures_for_actor(etab, par_tom, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_mes_mesures_for_actor(etab, prof, "prof", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_mes_mesures_for_actor(etab, compta, "compta", lea)
            .await
    ));
    assert!(
        interdit(
            ent.inclusion_mes_mesures_for_actor(etab, eleve, "eleve", cast.eleve_tom_id)
                .await
        ),
        "pas le dossier d'un autre élève"
    );

    // Retour : seul l'élève, une mesure qui lui est appliquée, un avis codé.
    assert!(interdit(
        ent.inclusion_retour_eleve_donner_for_actor(
            etab,
            par,
            "parent",
            retour(lea, "tiers_temps", "gene")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_retour_eleve_donner_for_actor(
            etab,
            prof,
            "prof",
            retour(lea, "tiers_temps", "gene")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_retour_eleve_donner_for_actor(
            etab,
            dir,
            "direction",
            retour(lea, "tiers_temps", "gene")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_retour_eleve_donner_for_actor(
            etab,
            eleve,
            "eleve",
            retour(cast.eleve_tom_id, "tiers_temps", "gene")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_retour_eleve_donner_for_actor(
            etab,
            eleve,
            "eleve",
            retour(lea, "tiers_temps", "bof")
        )
        .await
    ));
    assert!(
        interdit(
            ent.inclusion_retour_eleve_donner_for_actor(
                etab,
                par,
                "parent",
                retour(lea, "tiers_temps", "bof")
            )
            .await
        ),
        "le rôle est contrôlé avant l'avis"
    );
    assert!(
        introuvable(
            ent.inclusion_retour_eleve_donner_for_actor(
                etab,
                eleve,
                "eleve",
                retour(lea, "calculatrice", "gene")
            )
            .await
        ),
        "mesure non appliquée"
    );
    let avant = evenements(&ent, etab, "inclusion.retour_eleve").await;
    ent.inclusion_retour_eleve_donner_for_actor(
        etab,
        eleve,
        "eleve",
        retour(lea, "tiers_temps", "gene"),
    )
    .await
    .unwrap();
    ent.inclusion_retour_eleve_donner_for_actor(
        etab,
        eleve,
        "eleve",
        retour(lea, "lecteur", "aide"),
    )
    .await
    .unwrap();
    ent.inclusion_retour_eleve_donner_for_actor(
        etab,
        eleve,
        "eleve",
        retour(lea, "tiers_temps", "ne_sait_pas"),
    )
    .await
    .unwrap();
    assert_eq!(
        evenements(&ent, etab, "inclusion.retour_eleve").await - avant,
        3
    );
    let m = ent
        .inclusion_mes_mesures_for_actor(etab, par, "parent", lea)
        .await
        .unwrap();
    assert!(
        m.iter().all(|x| x.avis.is_none()),
        "le titulaire ne lit pas les avis de l'élève"
    );
    let m = ent
        .inclusion_mes_mesures_for_actor(etab, eleve, "eleve", lea)
        .await
        .unwrap();
    assert!(
        m.iter()
            .any(|x| x.code == "tiers_temps" && x.avis.as_deref() == Some("ne_sait_pas")),
        "le dernier avis fait foi"
    );
    // Un avis sur une mesure qui n'est plus appliquée n'apparaît plus chez le référent.
    sqlx::query(
        "UPDATE ent_amenagement SET actif = false WHERE eleve_id = $1 AND code = 'lecteur'",
    )
    .bind(lea)
    .execute(pool)
    .await
    .unwrap();
    let r0 = ent
        .inclusion_retours_eleve_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert!(r0.iter().all(|x| x.code != "lecteur"), "mesure retirée");
    sqlx::query("UPDATE ent_amenagement SET actif = true WHERE eleve_id = $1 AND code = 'lecteur'")
        .bind(lea)
        .execute(pool)
        .await
        .unwrap();

    // Lecture du référent : le dernier avis par mesure, l'historique compté ; ni professeur, ni famille, ni élève.
    assert!(interdit(
        ent.inclusion_retours_eleve_for_actor(etab, prof, "prof", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_retours_eleve_for_actor(etab, par, "parent", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_retours_eleve_for_actor(etab, eleve, "eleve", lea)
            .await
    ));
    assert!(interdit(
        ent.inclusion_retours_eleve_for_actor(etab, compta, "compta", lea)
            .await
    ));
    assert!(introuvable(
        ent.inclusion_retours_eleve_for_actor(etab, dir, "direction", Uuid::new_v4())
            .await
    ));
    let r = ent
        .inclusion_retours_eleve_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert_eq!(r.len(), 2);
    let tt = r.iter().find(|x| x.code == "tiers_temps").unwrap();
    assert_eq!((tt.avis.as_str(), tt.avis_donnes), ("ne_sait_pas", 2));
    ent.inclusion_retour_eleve_donner_for_actor(
        etab,
        eleve,
        "eleve",
        retour(lea, "lecteur", "gene"),
    )
    .await
    .unwrap();
    let r = ent
        .inclusion_retours_eleve_for_actor(etab, dir, "direction", lea)
        .await
        .unwrap();
    assert_eq!(r[0].code, "lecteur", "les mesures qui gênent d'abord");

    // Ajout seul, et événement sans contenu.
    assert!(
        sqlx::query("UPDATE ent_inc_retour_eleve SET avis = 'aide' WHERE eleve_id = $1")
            .bind(lea)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_retour_eleve WHERE eleve_id = $1")
            .bind(lea)
            .execute(pool)
            .await
            .is_err()
    );
}

/// INC-317 : rechercher les élèves à qui une mesure est diffusée (référent et direction, tracé, sans contenu).
#[tokio::test]
async fn in11b_inc317_eleves_par_mesure() {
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

    // Un PPRE en vigueur pour Léa : tiers-temps seulement.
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
                codes: vec!["tiers_temps".into()],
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

    // Droits : ni famille, ni professeur, ni comptabilité ; un code hors catalogue est refusé.
    assert!(interdit(
        ent.inclusion_eleves_par_mesure_for_actor(etab, par, "parent", "tiers_temps")
            .await
    ));
    assert!(interdit(
        ent.inclusion_eleves_par_mesure_for_actor(etab, prof, "prof", "tiers_temps")
            .await
    ));
    assert!(interdit(
        ent.inclusion_eleves_par_mesure_for_actor(etab, compta, "compta", "tiers_temps")
            .await
    ));
    assert!(refus(
        ent.inclusion_eleves_par_mesure_for_actor(etab, dir, "direction", "mesure_inventee")
            .await
    ));
    // La direction trouve Léa pour le tiers-temps, personne pour une mesure non diffusée.
    let l = ent
        .inclusion_eleves_par_mesure_for_actor(etab, dir, "direction", "tiers_temps")
        .await
        .unwrap();
    assert!(l.iter().any(|x| x.eleve_id == lea));
    assert!(ent
        .inclusion_eleves_par_mesure_for_actor(etab, dir, "direction", "calculatrice")
        .await
        .unwrap()
        .iter()
        .all(|x| x.eleve_id != lea));
}
