//! Audit de sécurité du 2026-12-22 : lien suspendu ineffaçable (02-04) et élève protégé introuvable par l'emploi du temps
//! et la structure (12-01). Contre PostgreSQL (feature `labo`).

use crate::edt_admin::CibleEdt;
use crate::eleve_confidentialite::PoserConfidentialite;
use crate::service::EntDbError;
use crate::tests_sante_s3::labo;
use crate::Acteur;
use chrono::Utc;
use domain_eleve::DomainError;

/// Le secrétariat n'efface pas un lien suspendu par la direction : le recréer rendrait l'accès sans trace.
#[tokio::test]
async fn un_lien_suspendu_ne_s_efface_pas() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, sec, dir) = (
        c.etablissement_id,
        c.administratif.user_id,
        c.direction.user_id,
    );
    let lien = ent
        .lien_parent_eleve(etab, c.parent_lea.user_id, c.eleve_lea_id)
        .await
        .unwrap()
        .expect("lien de la famille");
    ent.suspendre_lien_for_actor(etab, dir, "direction", lien.id, "Ordonnance du juge", None)
        .await
        .unwrap();
    for (role, qui) in [("administratif", sec), ("direction", dir)] {
        let r = ent
            .delete_lien_eleve_for_actor(role, etab, Some(c.eleve_lea_id), lien.id, qui)
            .await;
        assert!(
            matches!(r, Err(EntDbError::ConflitDossier(_))),
            "{role} : {r:?}"
        );
    }
    let reste: bool =
        sqlx::query_scalar("SELECT suspendu_le IS NOT NULL FROM ent_eleve_lien WHERE id = $1")
            .bind(lien.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(reste, "la suspension et son motif restent au dossier");
}

/// Sans autorité parentale, effacer puis recréer donnerait l'autorité par défaut : seul qui peut suspendre l'efface.
#[tokio::test]
async fn un_lien_sans_autorite_ne_s_efface_pas_par_le_secretariat() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let lien = ent
        .lien_parent_eleve(etab, c.parent_lea.user_id, c.eleve_lea_id)
        .await
        .unwrap()
        .expect("lien de la famille");
    sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = false WHERE id = $1")
        .bind(lien.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .delete_lien_eleve_for_actor(
            "administratif",
            etab,
            Some(c.eleve_lea_id),
            lien.id,
            c.administratif.user_id,
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}

/// Un élève sous confidentialité renforcée est introuvable pour un tiers, quel que soit le chemin.
#[tokio::test]
async fn l_emploi_du_temps_d_un_eleve_protege_est_introuvable_pour_un_tiers() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, lea) = (c.etablissement_id, c.eleve_lea_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let lire = |qui, role: &'static str| {
        let ent = &ent;
        async move {
            ent.edt_semaine(
                &Acteur {
                    etablissement_id: etab,
                    user_id: qui,
                    role,
                },
                CibleEdt::Eleve(lea),
                jour,
            )
            .await
        }
    };
    for (qui, role) in [(c.cpe.user_id, "cpe"), (c.compta.user_id, "compta")] {
        lire(qui, role).await.expect("élève ordinaire");
    }
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: lea,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: Some(jour),
            au: None,
            acteur: c.direction.user_id,
        },
        Utc::now(),
    )
    .await
    .unwrap();
    for (qui, role) in [(c.cpe.user_id, "cpe"), (c.compta.user_id, "compta")] {
        let r = lire(qui, role).await.map(|_| ());
        assert!(
            matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
            "{role} : {r:?}"
        );
    }
    lire(c.direction.user_id, "direction")
        .await
        .expect("la direction le lit");
}
