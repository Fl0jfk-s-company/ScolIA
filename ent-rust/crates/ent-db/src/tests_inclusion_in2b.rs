//! Socle 35 inclusion, lot IN2b : versions figées, signatures, mise en vigueur, révision, reconduction (R-INC4, R-INC9),
//! éprouvés contre PostgreSQL (feature `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{cercle, evenements, interdit, labo, refus, INF};
use crate::inclusion_in2::{ClorePayload, OuvrirDossier, RendreAvisInclusion};
use crate::inclusion_in2b::{CreerVersion, SignerVersion};
use crate::service::EntDbError;
use chrono::NaiveDate;
use uuid::Uuid;

fn ouvrir(eleve: Uuid, piste: &str) -> OuvrirDossier {
    OuvrirDossier {
        eleve_id: eleve,
        piste: piste.into(),
        echeance: None,
        besoin_id: None,
    }
}

fn codes(c: &[&str]) -> CreerVersion {
    CreerVersion {
        codes: c.iter().map(|x| x.to_string()).collect(),
    }
}

fn signe(partie: &str, empreinte: &str) -> SignerVersion {
    SignerVersion {
        partie: partie.into(),
        empreinte: empreinte.into(),
    }
}

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

async fn naissance(ent: &crate::service::PgEnt, eleve: Uuid, d: Option<NaiveDate>) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = $2 WHERE id = $1")
        .bind(eleve)
        .bind(d)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn in2b_version_signatures_mise_en_vigueur_revision_cloture() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, prof) = (cast.direction.user_id, cast.prof.user_id);
    let (par, par_tom) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let lea = cast.eleve_lea_id;
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();

    // Dossier PAP en rédaction (avis favorable du médecin).
    let (_inf, med) = cercle(&ent, &cast).await;
    let pap = ent
        .inclusion_dossier_ouvrir_for_actor(etab, dir, "direction", ouvrir(lea, "pap"))
        .await
        .unwrap();
    assert!(
        refus(
            ent.inclusion_version_creer_for_actor(
                etab,
                dir,
                "direction",
                pap.id,
                codes(&["tiers_temps"])
            )
            .await
        ),
        "pas encore en rédaction"
    );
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

    // Création : gestionnaires seulement ; mesures du catalogue, sans doublon.
    assert!(interdit(
        ent.inclusion_version_creer_for_actor(etab, prof, "prof", pap.id, codes(&["tiers_temps"]))
            .await
    ));
    assert!(interdit(
        ent.inclusion_version_creer_for_actor(etab, par, "parent", pap.id, codes(&["tiers_temps"]))
            .await
    ));
    assert!(refus(
        ent.inclusion_version_creer_for_actor(etab, dir, "direction", pap.id, codes(&[]))
            .await
    ));
    assert!(refus(
        ent.inclusion_version_creer_for_actor(etab, dir, "direction", pap.id, codes(&["dyslexie"]))
            .await
    ));
    assert!(refus(
        ent.inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            codes(&["tiers_temps", "tiers_temps"])
        )
        .await
    ));
    let v1 = ent
        .inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            codes(&["tiers_temps", "calculatrice"]),
        )
        .await
        .unwrap();
    assert_eq!(
        (v1.numero, v1.empreinte.len(), v1.mesures.len()),
        (1, 64, 2)
    );
    assert_eq!(v1.parties_manquantes, vec!["chef", "titulaire"]);
    assert!(
        refus(
            ent.inclusion_version_creer_for_actor(
                etab,
                dir,
                "direction",
                pap.id,
                codes(&["lecteur"])
            )
            .await
        ),
        "une version en cours"
    );
    // Non soumise : invisible de la famille ; rien à signer ; non signable.
    assert!(introuvable(
        ent.inclusion_version_for_actor(etab, par, "parent", v1.id)
            .await
    ));
    assert!(ent
        .inclusion_a_signer_for_actor(etab, par, "parent")
        .await
        .unwrap()
        .is_empty());
    assert!(refus(
        ent.inclusion_version_signer_for_actor(
            etab,
            dir,
            "direction",
            v1.id,
            signe("chef", &v1.empreinte)
        )
        .await
    ));

    // Soumission : gestionnaires ; le dossier passe à la signature ; une fois.
    assert!(interdit(
        ent.inclusion_version_soumettre_for_actor(etab, prof, "prof", v1.id)
            .await
    ));
    let s = ent
        .inclusion_version_soumettre_for_actor(etab, dir, "direction", v1.id)
        .await
        .unwrap();
    assert!(s.soumise_le.is_some());
    assert!(refus(
        ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v1.id)
            .await
    ));
    assert_eq!(
        ent.inclusion_dossier_for_actor(etab, dir, "direction", pap.id)
            .await
            .unwrap()
            .etape,
        "signature"
    );
    assert_eq!(evenements(&ent, etab, "inclusion.a_signer").await, 1);
    // La version est figée en base.
    assert!(sqlx::query("INSERT INTO ent_inc_version_mesure (id, etablissement_id, version_id, code) VALUES (gen_random_uuid(), $1, $2, 'lecteur')")
        .bind(etab).bind(v1.id).execute(pool).await.is_err());
    assert!(
        sqlx::query("UPDATE ent_inc_version SET empreinte = repeat('a', 64) WHERE id = $1")
            .bind(v1.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_inc_version SET soumise_le = now() - interval '1 day' WHERE id = $1"
    )
    .bind(v1.id)
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query("DELETE FROM ent_inc_version WHERE id = $1")
        .bind(v1.id)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_inc_version_mesure WHERE version_id = $1")
            .bind(v1.id)
            .execute(pool)
            .await
            .is_err()
    );

    // À signer : la famille de Léa et la direction ; pas la famille de Tom ni un professeur.
    assert_eq!(
        ent.inclusion_a_signer_for_actor(etab, par, "parent")
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.inclusion_a_signer_for_actor(etab, dir, "direction")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .inclusion_a_signer_for_actor(etab, par_tom, "parent")
        .await
        .unwrap()
        .is_empty());
    assert!(interdit(
        ent.inclusion_a_signer_for_actor(etab, prof, "prof").await
    ));
    assert!(interdit(
        ent.inclusion_version_for_actor(etab, par_tom, "parent", v1.id)
            .await
    ));
    assert!(interdit(
        ent.inclusion_version_for_actor(etab, prof, "prof", v1.id)
            .await
    ));
    let lue = ent
        .inclusion_version_for_actor(etab, par, "parent", v1.id)
        .await
        .unwrap();
    assert_eq!(lue.empreinte, v1.empreinte);

    // Signer : sa propre partie, l'empreinte lue.
    assert!(interdit(
        ent.inclusion_version_signer_for_actor(
            etab,
            prof,
            "prof",
            v1.id,
            signe("chef", &v1.empreinte)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_version_signer_for_actor(
            etab,
            par,
            "parent",
            v1.id,
            signe("chef", &v1.empreinte)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_version_signer_for_actor(
            etab,
            dir,
            "direction",
            v1.id,
            signe("titulaire", &v1.empreinte)
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_version_signer_for_actor(
            etab,
            par_tom,
            "parent",
            v1.id,
            signe("titulaire", &v1.empreinte)
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_version_signer_for_actor(
            etab,
            par,
            "parent",
            v1.id,
            signe("titulaire", &"0".repeat(64))
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_version_signer_for_actor(
            etab,
            par,
            "parent",
            v1.id,
            signe("autre", &v1.empreinte)
        )
        .await
    ));
    let apres = ent
        .inclusion_version_signer_for_actor(
            etab,
            par,
            "parent",
            v1.id,
            signe("titulaire", &v1.empreinte.to_uppercase()),
        )
        .await
        .unwrap();
    assert_eq!(apres.parties_manquantes, vec!["chef"]);
    assert!(apres.vous_avez_signe && apres.en_vigueur_du.is_none());
    assert!(
        refus(
            ent.inclusion_version_signer_for_actor(
                etab,
                par,
                "parent",
                v1.id,
                signe("titulaire", &v1.empreinte)
            )
            .await
        ),
        "une fois"
    );
    assert!(ent
        .inclusion_a_signer_for_actor(etab, par, "parent")
        .await
        .unwrap()
        .is_empty());
    // Le chef signe : mise en vigueur automatique, ce jour.
    let vig = ent
        .inclusion_version_signer_for_actor(
            etab,
            dir,
            "direction",
            v1.id,
            signe("chef", &v1.empreinte),
        )
        .await
        .unwrap();
    assert_eq!(vig.en_vigueur_du, Some(jour));
    assert!(vig.parties_manquantes.is_empty());
    // Diffusion (R-INC5) : les mesures entrent dans les aménagements lus par l'appel, le cahier et les évaluations.
    let actifs = |code: &'static str| async move {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_amenagement WHERE eleve_id = $1 AND code = $2 AND actif",
        )
        .bind(lea)
        .bind(code)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(
        (
            actifs("tiers_temps").await,
            actifs("calculatrice").await,
            actifs("lecteur").await
        ),
        (1, 1, 0)
    );
    // Un aménagement saisi à la main n'est jamais retiré par la fin de vigueur.
    sqlx::query("INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
                 VALUES (gen_random_uuid(), $1, $2, 'ordinateur', 'cours', ent_aujourdhui_etab($1), $3)")
        .bind(etab).bind(lea).bind(dir).execute(pool).await.unwrap();
    let d = ent
        .inclusion_dossier_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    assert_eq!(
        d.etapes
            .iter()
            .map(|e| e.etape.as_str())
            .collect::<Vec<_>>(),
        vec![
            "preparation",
            "avis",
            "redaction",
            "signature",
            "en_vigueur"
        ]
    );
    assert_eq!(evenements(&ent, etab, "inclusion.en_vigueur").await, 1);
    assert!(
        refus(
            ent.inclusion_version_signer_for_actor(
                etab,
                dir,
                "direction",
                v1.id,
                signe("chef", &v1.empreinte)
            )
            .await
        ),
        "plus à signer"
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_signature WHERE version_id = $1")
            .bind(v1.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_inc_signature SET empreinte = repeat('b', 64) WHERE version_id = $1"
    )
    .bind(v1.id)
    .execute(pool)
    .await
    .is_err());
    // La famille lit la version en vigueur.
    assert_eq!(
        ent.inclusion_version_for_actor(etab, par, "parent", v1.id)
            .await
            .unwrap()
            .signatures
            .len(),
        2
    );

    // Révision : l'ancienne reste en vigueur ; abandon : retour à l'étape stable ; la nouvelle remplace l'ancienne.
    assert!(interdit(
        ent.inclusion_version_creer_for_actor(etab, prof, "prof", pap.id, codes(&["lecteur"]))
            .await
    ));
    let v2 = ent
        .inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            codes(&["tiers_temps", "lecteur"]),
        )
        .await
        .unwrap();
    assert_eq!(v2.numero, 2);
    assert_eq!(
        ent.inclusion_dossier_for_actor(etab, dir, "direction", pap.id)
            .await
            .unwrap()
            .etape,
        "revision"
    );
    let ab = ent
        .inclusion_version_abandonner_for_actor(etab, dir, "direction", v2.id)
        .await
        .unwrap();
    assert!(ab.abandonnee_le.is_some());
    assert_eq!(
        ent.inclusion_dossier_for_actor(etab, dir, "direction", pap.id)
            .await
            .unwrap()
            .etape,
        "en_vigueur"
    );
    assert!(refus(
        ent.inclusion_version_abandonner_for_actor(etab, dir, "direction", v2.id)
            .await
    ));
    assert!(
        refus(
            ent.inclusion_version_abandonner_for_actor(etab, dir, "direction", v1.id)
                .await
        ),
        "en vigueur : pas d'abandon"
    );
    assert!(
        refus(
            ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v2.id)
                .await
        ),
        "abandonnée"
    );
    // Reconduction : recopie les mesures de la version en vigueur ; relecture et signatures exigées.
    let v3 = ent
        .inclusion_version_reconduire_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    assert_eq!((v3.numero, v3.mesures.len()), (3, 2));
    assert_ne!(v3.empreinte, v1.empreinte);
    ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v3.id)
        .await
        .unwrap();
    ent.inclusion_version_signer_for_actor(
        etab,
        dir,
        "direction",
        v3.id,
        signe("chef", &v3.empreinte),
    )
    .await
    .unwrap();
    assert!(
        ent.inclusion_version_for_actor(etab, dir, "direction", v1.id)
            .await
            .unwrap()
            .en_vigueur_au
            .is_none(),
        "pas de vigueur sans famille"
    );
    ent.inclusion_version_signer_for_actor(
        etab,
        par,
        "parent",
        v3.id,
        signe("titulaire", &v3.empreinte),
    )
    .await
    .unwrap();
    let v1_apres = ent
        .inclusion_version_for_actor(etab, dir, "direction", v1.id)
        .await
        .unwrap();
    assert_eq!(v1_apres.en_vigueur_au, Some(jour));
    assert_eq!(
        ent.inclusion_version_for_actor(etab, dir, "direction", v3.id)
            .await
            .unwrap()
            .en_vigueur_du,
        Some(jour)
    );
    let en_vigueur: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_version WHERE dossier_id = $1 AND en_vigueur_du IS NOT NULL AND en_vigueur_au IS NULL")
        .bind(pap.id).fetch_one(pool).await.unwrap();
    assert_eq!(en_vigueur, 1);
    assert_eq!(
        ent.inclusion_dossier_for_actor(etab, dir, "direction", pap.id)
            .await
            .unwrap()
            .versions
            .len(),
        3
    );

    // Une révision qui change les mesures : calculatrice sort, lecteur entre, tiers-temps reste.
    let v5 = ent
        .inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            pap.id,
            codes(&["tiers_temps", "lecteur"]),
        )
        .await
        .unwrap();
    ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v5.id)
        .await
        .unwrap();
    ent.inclusion_version_signer_for_actor(
        etab,
        dir,
        "direction",
        v5.id,
        signe("chef", &v5.empreinte),
    )
    .await
    .unwrap();
    ent.inclusion_version_signer_for_actor(
        etab,
        par,
        "parent",
        v5.id,
        signe("titulaire", &v5.empreinte),
    )
    .await
    .unwrap();
    assert_eq!(
        (
            actifs("tiers_temps").await,
            actifs("calculatrice").await,
            actifs("lecteur").await,
            actifs("ordinateur").await
        ),
        (1, 0, 1, 1)
    );
    let v3 = v5;
    // Clôture : les mesures cessent ce jour ; plus aucune version.
    let v4 = ent
        .inclusion_version_reconduire_for_actor(etab, dir, "direction", pap.id)
        .await
        .unwrap();
    ent.inclusion_dossier_clore_for_actor(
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
    let fin: Option<NaiveDate> =
        sqlx::query_scalar("SELECT en_vigueur_au FROM ent_inc_version WHERE id = $1")
            .bind(v3.id)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(fin, Some(jour));
    assert_eq!(
        (
            actifs("tiers_temps").await,
            actifs("lecteur").await,
            actifs("ordinateur").await
        ),
        (0, 0, 1),
        "diffusion retirée, saisie manuelle gardée"
    );
    assert!(ent
        .inclusion_version_for_actor(etab, dir, "direction", v4.id)
        .await
        .unwrap()
        .abandonnee_le
        .is_some());
    assert!(refus(
        ent.inclusion_version_creer_for_actor(etab, dir, "direction", pap.id, codes(&["lecteur"]))
            .await
    ));
}

#[tokio::test]
async fn in2b_eleve_majeur_signe_a_la_place_de_la_famille_et_mdph_exclue() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, tom, par_tom) = (
        cast.direction.user_id,
        cast.eleve_tom_id,
        cast.parent_tom.user_id,
    );
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();

    // MDPH : pas de version signée dans ScolIA.
    let mdph = ent
        .inclusion_dossier_ouvrir_for_actor(etab, dir, "direction", ouvrir(tom, "mdph"))
        .await
        .unwrap();
    ent.inclusion_dossier_redaction_for_actor(etab, dir, "direction", mdph.id)
        .await
        .unwrap();
    assert!(refus(
        ent.inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            mdph.id,
            codes(&["tiers_temps"])
        )
        .await
    ));

    // PPRE : rédaction sans avis.
    let ppre = ent
        .inclusion_dossier_ouvrir_for_actor(etab, dir, "direction", ouvrir(tom, "ppre"))
        .await
        .unwrap();
    ent.inclusion_dossier_redaction_for_actor(etab, dir, "direction", ppre.id)
        .await
        .unwrap();
    let v = ent
        .inclusion_version_creer_for_actor(
            etab,
            dir,
            "direction",
            ppre.id,
            codes(&["polycopies_fournis", "lecteur"]),
        )
        .await
        .unwrap();
    // Un aménagement manuel du même code qu'une mesure de la version reste à la main : jamais repris ni retiré.
    sqlx::query("INSERT INTO ent_amenagement (id, etablissement_id, eleve_id, code, portee, date_debut, defini_par_user_id)
                 VALUES (gen_random_uuid(), $1, $2, 'polycopies_fournis', 'examen', ent_aujourdhui_etab($1), $3)")
        .bind(etab).bind(tom).bind(dir).execute(pool).await.unwrap();
    ent.inclusion_version_soumettre_for_actor(etab, dir, "direction", v.id)
        .await
        .unwrap();

    // Compte de l'élève ; Tom devient majeur : la famille ne signe plus, l'élève signe.
    let user = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Élève', now(), now())")
        .bind(user).bind(format!("eleve-{}@ent.lab", user.simple())).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())")
        .bind(user).bind(etab).execute(pool).await.unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())
                 ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET user_id = EXCLUDED.user_id")
        .bind(etab).bind(tom).bind(user).execute(pool).await.unwrap();
    let ancienne: Option<NaiveDate> =
        sqlx::query_scalar("SELECT date_naissance FROM ent_eleve WHERE id = $1")
            .bind(tom)
            .fetch_one(pool)
            .await
            .unwrap();
    // Mineur : le chef signe, il manque un titulaire ; l'élève voit la version à signer.
    assert_eq!(
        ent.inclusion_a_signer_for_actor(etab, user, "eleve")
            .await
            .unwrap()
            .len(),
        1
    );
    let apres_chef = ent
        .inclusion_version_signer_for_actor(
            etab,
            dir,
            "direction",
            v.id,
            signe("chef", &v.empreinte),
        )
        .await
        .unwrap();
    assert_eq!(apres_chef.parties_manquantes, vec!["titulaire"]);
    // Majeur : la famille ne signe plus, l'élève signe et la version entre en vigueur.
    naissance(&ent, tom, Some(jour - chrono::Duration::days(365 * 20))).await;
    assert!(interdit(
        ent.inclusion_version_signer_for_actor(
            etab,
            par_tom,
            "parent",
            v.id,
            signe("titulaire", &v.empreinte)
        )
        .await
    ));
    assert!(
        interdit(
            ent.inclusion_version_for_actor(etab, par_tom, "parent", v.id)
                .await
        ),
        "majeur : la famille ne lit plus"
    );
    let fin = ent
        .inclusion_version_signer_for_actor(etab, user, "eleve", v.id, signe("eleve", &v.empreinte))
        .await
        .unwrap();
    assert_eq!(fin.en_vigueur_du, Some(jour));
    let lignes: Vec<(String, String, bool)> = sqlx::query_as(
        "SELECT code, portee, inc_version_id IS NOT NULL FROM ent_amenagement WHERE eleve_id = $1 AND actif ORDER BY code")
        .bind(tom).fetch_all(pool).await.unwrap();
    assert_eq!(
        lignes,
        vec![
            ("lecteur".to_string(), "les_deux".to_string(), true),
            (
                "polycopies_fournis".to_string(),
                "examen".to_string(),
                false
            )
        ]
    );
    // Une mesure diffusée ne se retire ni ne se redéfinit à la main.
    let diffusee: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_amenagement WHERE eleve_id = $1 AND code = 'lecteur' AND actif",
    )
    .bind(tom)
    .fetch_one(pool)
    .await
    .unwrap();
    assert!(ent
        .retirer_amenagement_for_actor(etab, dir, "direction", diffusee)
        .await
        .is_err());
    let encore: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_amenagement WHERE id = $1 AND actif")
            .bind(diffusee)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(encore, 1);
    naissance(&ent, tom, ancienne).await;
}
