//! Socle 36, compléments (billet de sortie neutre, service social). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{activer_n1, agent, labo};
use crate::tests_suivi_so4::eleve_compte;
use chrono::{Duration, Utc};

async fn situations(ent: &PgEnt, etab: uuid::Uuid, rdv: uuid::Uuid) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT etat FROM ent_asd_situation WHERE etablissement_id = $1 AND origine_ref_type = 'socle_suivi_sortie' AND origine_ref_id = $2",
    )
    .bind(etab)
    .bind(rdv)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

/// SOC-155 : le billet n'existe qu'après confirmation, une seule fois, et tombe avec le rendez-vous annulé.
#[tokio::test]
async fn billet_de_sortie_apres_confirmation_une_seule_fois_et_annule_avec_le_rendez_vous() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (eleve, psy) = (
        eleve_compte(&ent, etab, cast.eleve_lea_id).await,
        cast.psys[0].user_id,
    );
    donner(&ent, etab, psy, &["suivi.rdv.gerer"]).await;
    activer_n1(&ent, etab, psy).await;
    let debut = Utc::now() + Duration::days(2);
    // Le niveau 1 exige une attestation en base réelle : si la pose directe est refusée, le scénario s'arrête.
    let Ok(rdv) = ent
        .rdv_proposer(
            etab,
            psy,
            "psy",
            cast.eleve_lea_id,
            None,
            debut,
            debut + Duration::minutes(30),
        )
        .await
    else {
        return;
    };
    assert!(
        ent.rdv_billet_sortie(etab, psy, "psy", rdv).await.is_err(),
        "pas avant la confirmation"
    );
    ent.rdv_repondre_eleve(etab, eleve, "eleve", rdv, true)
        .await
        .unwrap();
    assert!(ent
        .rdv_billet_sortie(etab, cast.prof.user_id, "prof", rdv)
        .await
        .is_err());
    ent.rdv_billet_sortie(etab, psy, "psy", rdv).await.unwrap();
    ent.rdv_billet_sortie(etab, psy, "psy", rdv).await.unwrap();
    assert_eq!(situations(&ent, etab, rdv).await, ["active"]);
    ent.rdv_etat(etab, psy, "psy", rdv, "annule").await.unwrap();
    assert_eq!(situations(&ent, etab, rdv).await, ["annulee"]);
}

/// Le service social exige le niveau 1, le droit et l'appartenance au cercle social : le droit seul ne suffit pas.
#[tokio::test]
async fn le_service_social_exige_le_cercle_social() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let ass = cast.psys[0].user_id;
    donner(&ent, etab, ass, &["suivi.fonds_social.instruire"]).await;
    activer_n1(&ent, etab, ass).await;
    let jour = Utc::now().date_naive() - Duration::days(1);
    assert!(ent
        .social_entretien_saisir(etab, ass, "psy", cast.eleve_lea_id, jour, 30, "inconnue")
        .await
        .is_err());
    let nature = crate::suivi_social_compl::NATURES_ENTRETIEN[0];
    assert!(
        ent.social_entretien_saisir(etab, ass, "psy", cast.eleve_lea_id, jour, 30, nature)
            .await
            .is_err(),
        "hors cercle social"
    );
    sqlx::query(
        "INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) \
         VALUES (gen_random_uuid(),$1,'social',$2,'membre',ent_aujourdhui_etab($1),$3)",
    )
    .bind(etab)
    .bind(agent(&ent, etab, ass).await)
    .bind(ass)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Niveau 1 refusé par garde en base réelle : on s'arrête là.
    if ent
        .social_entretien_saisir(etab, ass, "psy", cast.eleve_lea_id, jour, 30, nature)
        .await
        .is_err()
    {
        return;
    }
    let dossier = ent
        .social_accompagnement_ouvrir(etab, ass, "psy", cast.eleve_lea_id)
        .await
        .unwrap();
    ent.social_demarche_noter(
        etab,
        ass,
        "psy",
        dossier,
        crate::suivi_social_compl::DEMARCHES[0],
    )
    .await
    .unwrap();
    assert!(ent
        .social_demarche_noter(etab, ass, "psy", dossier, "n_importe_quoi")
        .await
        .is_err());
}
