//! Socle 18, lot FO5 — usages déclarés et incohérences, contre la base locale de test (§14, CK-64, CK-67). Sans
//! `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::accords::*;
use crate::accords_fo5::UsageEffectif;
use crate::tests_accords_fo1::{objet_propre, objet_publie, saisie, vider_accords};
use crate::tests_formulaires_fo0::{labo, objet_aleatoire};
use ent_types::accords_coherence::TraiterIncoherenceBody;
use uuid::Uuid;

const DIR: &str = "direction";

#[tokio::test]
async fn fo5_usage_declare_retrait_incoherence_et_traitement() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let (lea, harry) = (cast.parent_lea.user_id, cast.eleve_lea_id);
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(&code, "consentement", "un", Some("signer_documents"), &["fil_classe"]),
    )
    .await;
    let usage = |contexte: Uuid| UsageEffectif {
        objet_code: code.clone(),
        usage_code: "fil_classe".into(),
        sujet: Sujet::Eleve(harry),
        contexte_type: "publication_image".into(),
        contexte_id: contexte,
        intitule: "Photo de la classe".into(),
        au: None,
    };

    // Droits : ni la famille ni un professeur.
    for (u, r) in [(lea, "parent"), (cast.prof.user_id, "prof")] {
        assert!(matches!(ent.accords_coherence(etab, u, r).await, Err(EntDbError::Forbidden)), "{r}");
        assert!(matches!(ent.accords_coherence_controler(etab, u, r).await, Err(EntDbError::Forbidden)), "{r}");
    }

    // Avec l'accord : aucun écart, et la famille voit où il sert.
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true)).await.unwrap();
    ent.accords_declarer_usage(etab, dir, usage(Uuid::new_v4())).await.unwrap();
    assert!(ent.accords_coherence(etab, dir, DIR).await.unwrap().ouvertes.is_empty());
    assert_eq!(ent.accords_mes_usages(etab, lea).await.unwrap().len(), 1);

    // Retrait : l'incohérence s'ouvre aussitôt, et ne se justifie pas.
    ent.accords_retirer(etab, lea, &code, Some(harry), None).await.unwrap();
    let t = ent.accords_coherence(etab, dir, DIR).await.unwrap();
    assert_eq!(t.ouvertes.len(), 1);
    assert_eq!((t.ouvertes[0].verdict.as_str(), t.ouvertes[0].justifiable), ("refuse", false));
    let id = t.ouvertes[0].id;
    let justifier = TraiterIncoherenceBody { issue: "justifier".into(), motif: Some("Accord oral du parent".into()) };
    let r = ent.accords_traiter_incoherence(etab, dir, DIR, id, justifier).await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    // Le contrôle à la demande ne double pas l'alerte.
    assert_eq!(ent.accords_coherence_controler(etab, dir, DIR).await.unwrap().nouvelles, 0);

    // Retrait de l'usage : tout est clos.
    let retirer = TraiterIncoherenceBody { issue: "retirer".into(), motif: None };
    ent.accords_traiter_incoherence(etab, dir, DIR, id, retirer).await.unwrap();
    let t = ent.accords_coherence(etab, dir, DIR).await.unwrap();
    assert!(t.ouvertes.is_empty() && t.usages.is_empty());
    assert!(ent.accords_mes_usages(etab, lea).await.unwrap().is_empty());

    // Usage déclaré sans accord (CK-67), puis accord régularisé : l'incohérence se ferme seule.
    ent.accords_declarer_usage(etab, dir, usage(Uuid::new_v4())).await.unwrap();
    assert_eq!(ent.accords_coherence(etab, dir, DIR).await.unwrap().ouvertes.len(), 1);
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true)).await.unwrap();
    assert!(ent.accords_coherence(etab, dir, DIR).await.unwrap().ouvertes.is_empty());
    vider_accords(&ent, etab).await;
}
