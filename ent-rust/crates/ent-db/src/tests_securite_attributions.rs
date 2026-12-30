//! Audit de sécurité du 2026-12-22 : personne ne s'accorde un droit protégé, ne lève son propre empêchement ni ne décide
//! pour soi (01-03, 03-03, 03-04, 06-02, 08-01, 09-02). Contre PostgreSQL (feature `labo`).

use crate::droits_repo::RoleSaisie;
use crate::service::EntDbError;
use crate::tests_paie_rh1::{agent_de, cadre, donner, salarie, SEC};
use crate::tests_paie_rh2::{cdi, signature};
use crate::tests_sante_s3::labo;
use crate::Droit;
use domain_eleve::{DeciderGrant, DeposerDocument, DocConfidentialite, DocTiroir};
use ent_auth::{Action, Portee};
use uuid::Uuid;

fn role_avec(actions: &[Action]) -> RoleSaisie {
    RoleSaisie {
        nom: format!("Rôle {}", Uuid::new_v4().simple()),
        description: None,
        modele: None,
        droits: actions
            .iter()
            .map(|a| Droit {
                action: *a,
                portee: Portee::Etablissement,
                cibles: vec![],
            })
            .collect(),
    }
}

fn interdit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

/// L'administrateur compose les rôles, mais ne se donne ni la santé, ni le psychologue, ni la protection de l'enfance.
#[tokio::test]
async fn l_administrateur_ne_s_accorde_pas_un_secret_professionnel() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, a) = (c.etablissement_id, c.admin.user_id);
    for action in [
        Action::SanteLire,
        Action::PsyLire,
        Action::DocumentsLireSante,
        Action::SuiviIpLire,
        Action::AccompagnementGerer,
    ] {
        let r = ent
            .creer_role_for_actor(etab, a, "admin", role_avec(&[action]))
            .await
            .unwrap();
        assert!(
            interdit(
                ent.attribuer_role_for_actor(etab, a, "admin", r.id, a, None)
                    .await
            ),
            "{action:?}"
        );
        ent.attribuer_role_for_actor(etab, a, "admin", r.id, c.infirmieres[0].user_id, None)
            .await
            .unwrap();
    }
    // Ni en ajoutant le droit à un rôle qu'il porte déjà.
    let r = ent
        .creer_role_for_actor(etab, a, "admin", role_avec(&[Action::ReferentielLire]))
        .await
        .unwrap();
    ent.attribuer_role_for_actor(etab, a, "admin", r.id, a, None)
        .await
        .expect("un droit ordinaire reste possible");
    let plus = role_avec(&[Action::ReferentielLire, Action::SanteLire]);
    assert!(interdit(
        ent.modifier_role_for_actor(etab, a, "admin", r.id, plus)
            .await
    ));
}

/// Une demande d'accès ne s'accepte pas soi-même ; une pièce de santé se décide par qui peut la lire.
#[tokio::test]
async fn acces_a_une_piece_de_sante_decide_par_un_tiers_habilite() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, sec, dir) = (
        c.etablissement_id,
        c.administratif.user_id,
        c.direction.user_id,
    );
    let deposer = |confidentialite| {
        ent.deposer_document_with_contenu(
            DeposerDocument {
                etablissement_id: etab,
                eleve_id: c.eleve_lea_id,
                tiroir: DocTiroir::Scolaire,
                titre: format!("Pièce {}", Uuid::new_v4().simple()),
                code: None,
                mime_type: Some("application/pdf".into()),
                storage_key: None,
                confidentialite,
                actor_user_id: dir,
            },
            Some(b"%PDF-1.4 test"),
        )
    };
    let decider = |grant_id, qui, role: &'static str| {
        ent.decider_grant_for_actor(
            role,
            DeciderGrant {
                etablissement_id: etab,
                grant_id,
                accepter: true,
                actor_user_id: qui,
                note: None,
            },
        )
    };
    let sante = deposer(DocConfidentialite::Sante).await.unwrap();
    let g = ent
        .demander_grant_for_actor("administratif", etab, sante.id, sec, 365, None)
        .await
        .unwrap();
    assert!(
        interdit(decider(g.id, sec, "administratif").await),
        "sa propre demande"
    );
    assert!(
        interdit(decider(g.id, dir, "direction").await),
        "la direction ne lit pas la santé"
    );
    let restreint = deposer(DocConfidentialite::Restreint).await.unwrap();
    let g = ent
        .demander_grant_for_actor("administratif", etab, restreint.id, sec, 30, None)
        .await
        .unwrap();
    decider(g.id, dir, "direction")
        .await
        .expect("une pièce ordinaire se décide par la direction");
}

/// La gestionnaire de paie, salariée, ne fixe pas son salaire et n'écrit pas dans ses compteurs.
#[tokio::test]
async fn personne_ne_fixe_sa_propre_remuneration() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    crate::tests_paie_rh2::droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.temps.gerer"]).await;
    let agent = agent_de(&ent, c.etab, c.valid).await;
    let moi = salarie(&ent, &c, agent).await;
    let du = chrono::NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
    let quand = |j| {
        chrono::NaiveDate::from_ymd_opt(2026, 9, j)
            .unwrap()
            .and_hms_opt(9, 0, 0)
            .unwrap()
            .and_utc()
    };
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, moi.id, &cdi(du), quand(7))
        .await
        .unwrap()
        .id;
    let decembre = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
    assert!(
        interdit(
            ent.rh_signer_contrat_a(
                c.etab,
                c.valid,
                "compta",
                k,
                &signature(),
                quand(8),
                decembre
            )
            .await
        ),
        "son propre contrat"
    );
    let dir = cast.direction.user_id;
    donner(&ent, c.etab, dir, &["rh.contrat.signer"]).await;
    ent.rh_signer_contrat_a(
        c.etab,
        dir,
        "direction",
        k,
        &signature(),
        quand(8),
        decembre,
    )
    .await
    .unwrap();
    let r = ent
        .rh_fixer_remuneration_a(
            c.etab,
            c.valid,
            "compta",
            k,
            &ent_types::paie_rh::FixerRemunerationBody {
                du,
                salaire_base_mensuel_centimes: 900_000,
                taux_horaire_centimes: None,
            },
            chrono::Utc::now(),
        )
        .await;
    crate::tests_paie_rh3::preparer(&ent, &c).await;
    let conges = ent
        .rh_mouvement_compteur_a(
            c.etab,
            c.valid,
            "compta",
            moi.id,
            "cp",
            &crate::tests_paie_rh3::mvt("acquisition", 2_500, None),
            chrono::Utc::now(),
        )
        .await;
    assert_eq!(
        (interdit(r), interdit(conges)),
        (true, true),
        "(rémunération, congés) refusés à l'intéressée"
    );
}
