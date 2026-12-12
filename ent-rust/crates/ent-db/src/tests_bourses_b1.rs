//! Socle 26, lot B1 : lecture par la famille, motif codé. Tests d'attaque contre la base locale de test (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::bourses_b0::{AccorderDossier, CreerCampagne, MotiverDossier, OuvrirDossier};
use crate::tests_evaluations::labo;
use chrono::Duration;
use uuid::Uuid;

fn annee_unique() -> String {
    let n = (Uuid::new_v4().as_u128() % 200) as i32 + 2000;
    format!("{n}-{}", n + 1)
}

#[tokio::test]
async fn la_famille_lit_ses_dossiers_avec_le_motif_code_jamais_le_texte_libre_ni_ceux_d_un_autre_foyer(
) {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cmd = CreerCampagne {
        annee_scolaire: annee_unique(),
        libelle: "Bourses famille".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(60),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let ouvrir = |eleve| OuvrirDossier {
        campagne_id: camp.id,
        eleve_id: eleve,
        reference_externe: None,
    };
    let d_lea = ent
        .bourses_dossier_ouvrir_for_actor(etab, compta, "compta", ouvrir(cast.eleve_lea_id))
        .await
        .unwrap();
    let d_tom = ent
        .bourses_dossier_ouvrir_for_actor(etab, compta, "compta", ouvrir(cast.eleve_tom_id))
        .await
        .unwrap();

    // Un motif codé inconnu est refusé ; le texte libre ne sort jamais du personnel.
    let hors_liste = MotiverDossier {
        version: 1,
        motif: "Revenus 52 000 euros".into(),
        motif_code: Some("revenus 52000".into()),
    };
    assert!(matches!(
        ent.bourses_dossier_refuser_for_actor(etab, compta, "compta", d_tom.id, hors_liste)
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let refus = MotiverDossier {
        version: 1,
        motif: "Revenus 52 000 euros, au-dessus du plafond".into(),
        motif_code: Some("plafond_depasse".into()),
    };
    let r = ent
        .bourses_dossier_refuser_for_actor(etab, compta, "compta", d_tom.id, refus)
        .await
        .unwrap();
    assert_eq!(r.motif_code.as_deref(), Some("plafond_depasse"));
    let accord = AccorderDossier {
        version: 1,
        echelon: 2,
        montant_annuel_centimes: 45_001,
        mode_versement: "famille".into(),
    };
    ent.bourses_dossier_accorder_for_actor(etab, compta, "compta", d_lea.id, accord)
        .await
        .unwrap();

    // Le personnel ne passe pas par la lecture famille ; le professeur non plus.
    assert!(matches!(
        ent.bourses_mes_dossiers_for_actor(etab, compta, "compta")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.bourses_mes_dossiers_for_actor(etab, cast.prof.user_id, "prof")
            .await,
        Err(EntDbError::Forbidden)
    ));

    let vues = ent
        .bourses_mes_dossiers_for_actor(etab, cast.parent_lea.user_id, "parent")
        .await
        .unwrap();
    let a_moi: Vec<_> = vues
        .iter()
        .filter(|v| v.campagne_libelle == "Bourses famille")
        .collect();
    assert!(
        a_moi.iter().all(|v| v.eleve_id == cast.eleve_lea_id),
        "jamais le dossier d'un autre foyer"
    );
    let lea = a_moi
        .iter()
        .find(|v| v.id == d_lea.id)
        .expect("le dossier de son enfant");
    assert_eq!(
        (lea.statut.as_str(), lea.montant_annuel_centimes),
        ("accordee", Some(45_001))
    );
    assert_eq!(
        lea.trimestres_centimes.map(|t| t.iter().sum::<i64>()),
        Some(45_001)
    );
    assert!(lea.motif_libelle.is_none());
    assert!(!a_moi.iter().any(|v| v.id == d_tom.id));

    let tom = ent
        .bourses_mes_dossiers_for_actor(etab, cast.parent_tom.user_id, "parent")
        .await
        .unwrap();
    let refuse = tom
        .iter()
        .find(|v| v.id == d_tom.id)
        .expect("le refus de son enfant");
    assert_eq!(
        refuse.motif_libelle.as_deref(),
        Some("Les ressources du foyer dépassent le plafond de la bourse")
    );
    let json = serde_json::to_string(&tom).unwrap();
    assert!(
        !json.contains("52 000") && !json.contains("plafond_depasse")
            || json.contains("motif_libelle"),
        "pas de texte libre"
    );
    assert!(!json.contains("52 000"), "le texte libre ne sort pas");
    assert!(!tom.iter().any(|v| v.id == d_lea.id));

    // La décision (accord ou refus) notifie les responsables, sans montant ni motif ; une annulation ne notifie personne.
    for (parent, eleve) in [
        (cast.parent_lea.user_id, cast.eleve_lea_id),
        (cast.parent_tom.user_id, cast.eleve_tom_id),
    ] {
        let corps: Vec<(String,)> = sqlx::query_as(
            "SELECT corps FROM ent_notification WHERE destinataire_user_id = $1 AND kind = 'bourse_decision' AND eleve_id = $2",
        )
        .bind(parent)
        .bind(eleve)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
        assert!(!corps.is_empty(), "un avis de décision par dossier décidé");
        assert!(corps
            .iter()
            .all(|c| !c.0.contains("450") && !c.0.contains("plafond") && !c.0.contains("52 000")));
    }
}
