//! Visites de suivi des stages (socle 39, lot ST4) : droits, contacts exigés, retards, compte rendu, accueil.

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use ent_types::stages_visites::*;
use uuid::Uuid;

fn plan(
    t: &str,
    m: &str,
    jour: chrono::NaiveDate,
    motif: Option<&str>,
) -> PlanifierVisiteStageBody {
    PlanifierVisiteStageBody {
        type_visite: t.into(),
        modalite: m.into(),
        prevue_le: jour,
        motif: motif.map(str::to_string),
    }
}

#[tokio::test]
async fn visites_compte_rendu_retards_et_accueil() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = Acteur {
        etablissement_id: etab,
        user_id: cast.administratif.user_id,
        role: "administratif",
    };
    let prof = Acteur {
        etablissement_id: etab,
        user_id: cast.prof.user_id,
        role: "prof",
    };
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            corps_creation(&cast, &dec),
        )
        .await
        .unwrap();
    let s = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            s.id,
            corps_fiche(1, &dec),
        )
        .await
        .unwrap();
    let stage = s.id;
    sqlx::query("UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();
    let debut = d(2098, 12, 8);
    // Le professeur n'est rien pour ce dossier tant qu'il n'en est pas le référent.
    assert!(matches!(
        ent.planifier_visite_stage_for_actor(&prof, stage, plan("debut", "telephone", debut, None))
            .await,
        Err(EntDbError::Forbidden)
    ));
    let personne: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(prof.user_id)
            .fetch_optional(&pool)
            .await
            .unwrap();
    let referent = match personne {
        Some((p,)) => p,
        None => {
            sqlx::query(
                "UPDATE ent_personne SET user_id = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(dec.referent)
            .bind(prof.user_id)
            .execute(&pool)
            .await
            .unwrap();
            dec.referent
        }
    };
    sqlx::query(
        "UPDATE ent_stage SET referent_personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(stage)
    .bind(referent)
    .execute(&pool)
    .await
    .unwrap();
    let vu = ent.visites_stage_for_actor(&prof, stage).await.unwrap();
    assert!(vu.peut_agir && vu.visites.is_empty() && vu.manquantes == ["debut", "rencontre"]);

    // Une rencontre à distance se motive ; une visite supplémentaire aussi.
    assert!(ent
        .planifier_visite_stage_for_actor(&prof, stage, plan("rencontre", "visio", debut, None))
        .await
        .is_err());
    assert!(ent
        .planifier_visite_stage_for_actor(
            &prof,
            stage,
            plan("supplementaire", "sur_place", debut, None)
        )
        .await
        .is_err());
    let contact = ent
        .planifier_visite_stage_for_actor(&prof, stage, plan("debut", "telephone", debut, None))
        .await
        .unwrap();
    let rencontre = ent
        .planifier_visite_stage_for_actor(&prof, stage, plan("rencontre", "sur_place", debut, None))
        .await
        .unwrap();
    let a_faire = ent.visites_a_faire_for_actor(&prof).await.unwrap();
    assert_eq!(a_faire.iter().filter(|v| v.stage_id == stage).count(), 2);
    // La date passée, la visite est en retard.
    sqlx::query("UPDATE ent_stage_visite SET prevue_le = DATE '2020-01-01' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(rencontre)
        .execute(&pool)
        .await
        .unwrap();
    let a_faire = ent.visites_a_faire_for_actor(&adm).await.unwrap();
    assert!(a_faire
        .iter()
        .any(|v| v.visite_id == Some(rencontre) && v.en_retard));

    ent.remplacer_visite_stage_for_actor(
        &prof,
        stage,
        rencontre,
        RemplacerVisiteStageBody {
            modalite: "visio".into(),
            motif: "Entreprise à 200 km".into(),
        },
    )
    .await
    .unwrap();
    let cr = CompteRenduVisiteBody {
        faite_le: None,
        compte_rendu: "Accueil en place".into(),
        presence_constatee: Some(true),
        securite_ok: Some(true),
    };
    ent.compte_rendu_visite_stage_for_actor(&prof, stage, contact, cr.clone())
        .await
        .unwrap();
    // Le même envoi rejoué passe ; un autre texte est refusé.
    ent.compte_rendu_visite_stage_for_actor(&prof, stage, contact, cr.clone())
        .await
        .unwrap();
    let autre = CompteRenduVisiteBody {
        compte_rendu: "Autre".into(),
        ..cr
    };
    assert!(ent
        .compte_rendu_visite_stage_for_actor(&prof, stage, contact, autre)
        .await
        .is_err());
    ent.annuler_visite_stage_for_actor(
        &prof,
        stage,
        rencontre,
        AnnulerVisiteStageBody {
            motif: "Doublon".into(),
        },
    )
    .await
    .unwrap();
    let vu = ent.visites_stage_for_actor(&prof, stage).await.unwrap();
    assert_eq!(vu.visites.len(), 2);
    assert_eq!(vu.manquantes, ["rencontre"]);

    let note = AccueilStageDto {
        encadrement: 4,
        securite: 3,
        activites: 3,
        commentaire: None,
    };
    assert!(matches!(
        ent.evaluer_accueil_stage_for_actor(&adm, stage, note.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.evaluer_accueil_stage_for_actor(&prof, stage, note.clone())
        .await
        .unwrap();
    ent.evaluer_accueil_stage_for_actor(&prof, stage, note.clone())
        .await
        .unwrap();
    assert_eq!(
        ent.visites_stage_for_actor(&prof, stage)
            .await
            .unwrap()
            .accueil,
        Some(note)
    );
}
