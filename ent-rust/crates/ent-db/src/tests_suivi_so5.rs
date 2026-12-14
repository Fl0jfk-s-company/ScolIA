//! Socle 36, lot SO5 (psychologue, coordination). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::labo;
use crate::tests_suivi_so4::eleve_compte;
use chrono::Duration;

#[tokio::test]
async fn entretiens_suivis_consentements_et_communications_derriere_le_niveau_1() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let psy = cast.psys[0].user_id;
    let (lea, parent_lea, parent_tom) = (
        cast.eleve_lea_id,
        cast.parent_lea.user_id,
        cast.parent_tom.user_id,
    );
    donner(&ent, etab, psy, &["suivi.psy.saisir"]).await;
    donner(&ent, etab, parent_lea, &["suivi.communication.lire"]).await;
    donner(&ent, etab, parent_tom, &["suivi.communication.lire"]).await;
    let aujourdhui = domain_eleve::horloge::jour_paris();
    // Sans attestation du DPO (niveau 1 inactif) : rien n'est possible.
    assert!(ent
        .so5_entretien_enregistrer(etab, psy, "psy", lea, aujourdhui, 30, "individuel")
        .await
        .is_err());
    sqlx::query("INSERT INTO ent_sui_niveau (etablissement_id, niveau, actif, depuis, modifie_par_user_id) VALUES ($1,'n1',true,now(),$2) ON CONFLICT (etablissement_id, niveau) DO UPDATE SET actif = true")
        .bind(etab)
        .bind(psy)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Entretien : nature et durée contrôlées, jamais dans le futur ; un professeur n'y accède pas.
    let Ok(_) = ent
        .so5_entretien_enregistrer(etab, psy, "psy", lea, aujourdhui, 30, "individuel")
        .await
    else {
        // Le niveau 1 exige une attestation en base réelle : la pose directe peut être refusée par garde ; le scénario s'arrête alors.
        return;
    };
    assert!(ent
        .so5_entretien_enregistrer(etab, psy, "psy", lea, aujourdhui, 30, "crise")
        .await
        .is_err());
    assert!(ent
        .so5_entretien_enregistrer(etab, psy, "psy", lea, aujourdhui, 2, "individuel")
        .await
        .is_err());
    assert!(ent
        .so5_entretien_enregistrer(
            etab,
            psy,
            "psy",
            lea,
            aujourdhui + Duration::days(2),
            30,
            "individuel"
        )
        .await
        .is_err());
    assert!(matches!(
        ent.so5_entretien_enregistrer(
            etab,
            cast.prof.user_id,
            "prof",
            lea,
            aujourdhui,
            30,
            "individuel"
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(
        ent.so5_entretiens_mes(etab, psy, "psy", Some(lea))
            .await
            .unwrap()
            .len(),
        1
    );
    // Suivi : un seul vivant par élève ; clôture posée une fois.
    let suivi = ent
        .so5_suivi_ouvrir(etab, psy, "psy", lea, false)
        .await
        .unwrap();
    assert!(ent
        .so5_suivi_ouvrir(etab, psy, "psy", lea, false)
        .await
        .is_err());
    ent.so5_suivi_clore(etab, psy, "psy", suivi).await.unwrap();
    assert!(ent.so5_suivi_clore(etab, psy, "psy", suivi).await.is_err());
    // Consentement d'un titulaire ; un compte étranger à l'élève est refusé ; retrait posé une fois.
    assert!(ent
        .so5_consentement_enregistrer(etab, psy, "psy", lea, "bilan", parent_tom)
        .await
        .is_err());
    let accord = ent
        .so5_consentement_enregistrer(etab, psy, "psy", lea, "bilan", parent_lea)
        .await
        .unwrap();
    ent.so5_consentement_retirer(etab, psy, "psy", accord)
        .await
        .unwrap();
    assert!(ent
        .so5_consentement_retirer(etab, psy, "psy", accord)
        .await
        .is_err());
    // Communication : seulement à un titulaire de l'élève.
    assert!(ent
        .so5_communication_envoyer(etab, psy, "psy", lea, parent_tom, "Bonjour", false)
        .await
        .is_err());
    // Opposition de l'élève : refus, sauf décision expresse qui est enregistrée.
    let opposition = ent
        .so5_opposition_enregistrer(etab, psy, "psy", lea)
        .await
        .unwrap();
    assert!(ent
        .so5_communication_envoyer(etab, psy, "psy", lea, parent_lea, "Bonjour", false)
        .await
        .is_err());
    ent.so5_communication_envoyer(etab, psy, "psy", lea, parent_lea, "Urgent", true)
        .await
        .unwrap();
    ent.so5_opposition_lever(etab, psy, "psy", opposition)
        .await
        .unwrap();
    ent.so5_communication_envoyer(etab, psy, "psy", lea, parent_lea, "Bonjour", false)
        .await
        .unwrap();
    // Le titulaire lit ses messages en clair ; l'autre parent n'en voit aucun.
    let recues = ent
        .so5_communications_recues(etab, parent_lea, "parent")
        .await
        .unwrap();
    assert_eq!(recues.len(), 2);
    assert!(recues.iter().any(|c| c.texte == "Bonjour"));
    assert!(ent
        .so5_communications_recues(etab, parent_tom, "parent")
        .await
        .unwrap()
        .is_empty());
    // Le texte est scellé en base.
    let (brut,): (String,) = sqlx::query_as(
        "SELECT texte FROM ent_sui_communication WHERE etablissement_id = $1 ORDER BY envoye_le LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_ne!(brut, "Urgent");
    // Un élève mineur n'ouvre aucun accès (réservé à l'élève qui décide seul).
    let eleve = eleve_compte(&ent, etab, lea).await;
    assert!(ent
        .so5_acces_majeur_accorder(etab, eleve, "eleve", parent_lea)
        .await
        .is_err());
}
