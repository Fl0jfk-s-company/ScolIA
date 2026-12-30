//! Socle 18, lot FO5 — usages déclarés et incohérences, contre la base locale de test (§14, CK-64, CK-67). Sans
//! `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use crate::accords::*;
use crate::accords_fo5::UsageEffectif;
use crate::accords_signature::decision_posterieure;
use crate::tenant_tx::TenantTx;
use crate::tests_accords_fo1::{objet_propre, objet_publie, saisie, verdict, vider_accords};
use crate::tests_formulaires_fo0::{
    classe_4b, labo, objet_aleatoire, parent_en_plus, retirer_parent,
};
use chrono::{TimeZone, Utc};
use ent_types::accords_coherence::{DeclarerUsagesBody, TraiterIncoherenceBody};
use uuid::Uuid;

const DIR: &str = "direction";

#[tokio::test]
async fn fo5_usage_declare_retrait_incoherence_et_traitement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let (lea, harry) = (cast.parent_lea.user_id, cast.eleve_lea_id);
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(
            &code,
            "consentement",
            "un",
            Some("signer_documents"),
            &["fil_classe"],
        ),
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
        assert!(
            matches!(
                ent.accords_coherence(etab, u, r).await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.accords_coherence_controler(etab, u, r).await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
    }

    // Avec l'accord : aucun écart, et la famille voit où il sert.
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true))
        .await
        .unwrap();
    ent.accords_declarer_usage(etab, dir, usage(Uuid::new_v4()))
        .await
        .unwrap();
    assert!(ent
        .accords_coherence(etab, dir, DIR)
        .await
        .unwrap()
        .ouvertes
        .is_empty());
    assert_eq!(ent.accords_mes_usages(etab, lea).await.unwrap().len(), 1);

    // Retrait : l'incohérence s'ouvre aussitôt, et ne se justifie pas.
    ent.accords_retirer(etab, lea, &code, Some(harry), None)
        .await
        .unwrap();
    let t = ent.accords_coherence(etab, dir, DIR).await.unwrap();
    assert_eq!(t.ouvertes.len(), 1);
    assert_eq!(
        (t.ouvertes[0].verdict.as_str(), t.ouvertes[0].justifiable),
        ("refuse", false)
    );
    let id = t.ouvertes[0].id;
    let justifier = TraiterIncoherenceBody {
        issue: "justifier".into(),
        motif: Some("Accord oral du parent".into()),
    };
    let r = ent
        .accords_traiter_incoherence(etab, dir, DIR, id, justifier)
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    // Le contrôle à la demande ne double pas l'alerte.
    assert_eq!(
        ent.accords_coherence_controler(etab, dir, DIR)
            .await
            .unwrap()
            .nouvelles,
        0
    );

    // Retrait de l'usage : tout est clos.
    let retirer = TraiterIncoherenceBody {
        issue: "retirer".into(),
        motif: None,
    };
    ent.accords_traiter_incoherence(etab, dir, DIR, id, retirer)
        .await
        .unwrap();
    let t = ent.accords_coherence(etab, dir, DIR).await.unwrap();
    assert!(t.ouvertes.is_empty() && t.usages.is_empty());
    assert!(ent.accords_mes_usages(etab, lea).await.unwrap().is_empty());

    // Usage déclaré sans accord (CK-67), puis accord régularisé : l'incohérence se ferme seule.
    ent.accords_declarer_usage(etab, dir, usage(Uuid::new_v4()))
        .await
        .unwrap();
    assert_eq!(
        ent.accords_coherence(etab, dir, DIR)
            .await
            .unwrap()
            .ouvertes
            .len(),
        1
    );
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true))
        .await
        .unwrap();
    assert!(ent
        .accords_coherence(etab, dir, DIR)
        .await
        .unwrap()
        .ouvertes
        .is_empty());
    vider_accords(&ent, etab).await;
}

fn usage_fil_classe(code: &str, eleve: Uuid) -> UsageEffectif {
    UsageEffectif {
        objet_code: code.into(),
        usage_code: "fil_classe".into(),
        sujet: Sujet::Eleve(eleve),
        contexte_type: "publication_image".into(),
        contexte_id: Uuid::new_v4(),
        intitule: "Photo de la classe".into(),
        au: None,
    }
}

/// Un parent visé par une interdiction garde le retrait de son accord, mais ne voit pas où l'enfant apparaît.
#[tokio::test]
async fn fo5_un_parent_interdit_ne_voit_pas_les_usages_de_l_enfant() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, harry) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.eleve_lea_id,
    );
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(
            &code,
            "consentement",
            "un",
            Some("signer_documents"),
            &["fil_classe"],
        ),
    )
    .await;
    let pere = parent_en_plus(&ent, etab, harry, true, true).await;
    ent.accords_decider(etab, pere, saisie(&code, harry, &["fil_classe"], true))
        .await
        .unwrap();
    ent.accords_declarer_usage(etab, dir, usage_fil_classe(&code, harry))
        .await
        .unwrap();
    assert_eq!(ent.accords_mes_usages(etab, pere).await.unwrap().len(), 1);
    let (personne,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3",
    )
    .bind(etab)
    .bind(pere)
    .bind(harry)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4, ARRAY['communication'], 'decision_justice', 'fo5-test', ent_aujourdhui_etab($2) - 1, $5)",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(harry)
    .bind(personne)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.accords_mes_usages(etab, pere).await.unwrap().is_empty());
    assert_eq!(
        ent.accords_mes_usages(etab, cast.parent_lea.user_id)
            .await
            .unwrap()
            .len(),
        1
    );
    sqlx::query("UPDATE ent_eleve_interdiction SET levee_le = now(), levee_par = $2 WHERE id = $1")
        .bind(interdiction)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    retirer_parent(&ent, etab, pere).await;
    vider_accords(&ent, etab).await;
}

/// Un refus reste un refus quand la vérification rend `inconnu` (accord désactivé).
#[tokio::test]
async fn fo5_un_refus_ne_devient_pas_justifiable_quand_le_verdict_est_inconnu() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, harry) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.eleve_lea_id,
    );
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(
            &code,
            "consentement",
            "un",
            Some("signer_documents"),
            &["fil_classe"],
        ),
    )
    .await;
    ent.accords_decider(
        etab,
        cast.parent_lea.user_id,
        saisie(&code, harry, &["fil_classe"], false),
    )
    .await
    .unwrap();
    ent.accords_declarer_usage(etab, dir, usage_fil_classe(&code, harry))
        .await
        .unwrap();
    ent.accords_desactiver_objet(etab, dir, DIR, &code)
        .await
        .unwrap();
    assert_eq!(
        verdict(&ent, etab, &code, "fil_classe", harry).await,
        Verdict::Inconnu
    );
    ent.accords_coherence_controler(etab, dir, DIR)
        .await
        .unwrap();
    let t = ent.accords_coherence(etab, dir, DIR).await.unwrap();
    assert_eq!(
        (t.ouvertes[0].verdict.as_str(), t.ouvertes[0].justifiable),
        ("inconnu", false)
    );
    let justifier = TraiterIncoherenceBody {
        issue: "justifier".into(),
        motif: Some("Accord oral du parent".into()),
    };
    let r = ent
        .accords_traiter_incoherence(etab, dir, DIR, t.ouvertes[0].id, justifier)
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    vider_accords(&ent, etab).await;
}

/// « Vérifier et déclarer » : un élève déjà déclaré qui a refusé depuis ressort dans les écartés.
#[tokio::test]
async fn fo5_un_eleve_deja_declare_est_reverifie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, harry) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.eleve_lea_id,
    );
    let lea = cast.parent_lea.user_id;
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(
            &code,
            "consentement",
            "un",
            Some("signer_documents"),
            &["fil_classe"],
        ),
    )
    .await;
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true))
        .await
        .unwrap();
    let classe = classe_4b(&ent, etab).await;
    let corps = || DeclarerUsagesBody {
        objet_code: code.clone(),
        usage_code: "fil_classe".into(),
        classe_id: classe,
        contexte_type: "transmission_association".into(),
        intitule: "Liste de la classe".into(),
        au: None,
    };
    let avant = ent
        .accords_declarer_classe(etab, dir, DIR, corps())
        .await
        .unwrap();
    assert_eq!(avant.declares, 1);
    ent.accords_retirer(etab, lea, &code, Some(harry), None)
        .await
        .unwrap();
    let apres = ent
        .accords_declarer_classe(etab, dir, DIR, corps())
        .await
        .unwrap();
    assert_eq!(
        (apres.declares, apres.ecartes.len()),
        (0, avant.ecartes.len() + 1)
    );
    vider_accords(&ent, etab).await;
}

/// Signature dépassée ou demande déjà conclue : rien ne se réaccorde. Instants fixes, sans horloge.
#[tokio::test]
async fn fo5_une_signature_depassee_ou_conclue_ne_redonne_rien() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, harry) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.eleve_lea_id,
    );
    let lea = cast.parent_lea.user_id;
    vider_accords(&ent, etab).await;
    let code = objet_aleatoire();
    let o = objet_publie(
        &ent,
        etab,
        dir,
        objet_propre(
            &code,
            "consentement",
            "un",
            Some("signer_documents"),
            &["fil_classe"],
        ),
    )
    .await;
    ent.accords_decider(etab, lea, saisie(&code, harry, &["fil_classe"], true))
        .await
        .unwrap();
    ent.accords_retirer(etab, lea, &code, Some(harry), None)
        .await
        .unwrap();
    let avant = Utc.with_ymd_and_hms(2000, 1, 1, 0, 0, 0).unwrap();
    let apres = Utc.with_ymd_and_hms(2200, 1, 1, 0, 0, 0).unwrap();
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert!(decision_posterieure(&mut tx, etab, lea, o.id, harry, avant)
        .await
        .unwrap());
    assert!(
        !decision_posterieure(&mut tx, etab, lea, o.id, harry, apres)
            .await
            .unwrap()
    );
    assert!(
        !decision_posterieure(&mut tx, etab, dir, o.id, harry, avant)
            .await
            .unwrap(),
        "un autre décideur"
    );
    drop(tx);

    let demande = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_acc_signature_demande
            (id, etablissement_id, objet_id, version_id, sujet_eleve_id, demandeur_user_id, document_id, signataire_id,
             choix, conclue_le)
         SELECT $1, $2, $3, v.id, $4, $5, $6, $7, 'fil_classe=1', '2000-01-01T00:00:00Z'
           FROM ent_acc_version v WHERE v.etablissement_id = $2 AND v.objet_id = $3 AND v.publiee_le IS NOT NULL",
    )
    .bind(demande)
    .bind(etab)
    .bind(o.id)
    .bind(harry)
    .bind(lea)
    .bind(Uuid::new_v4())
    .bind(Uuid::new_v4())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent.accords_conclure_signature(etab, lea, demande).await;
    assert!(
        matches!(r, Err(EntDbError::ConflitDossier(m)) if m.contains("déjà")),
        "{r:?}"
    );
    assert_eq!(
        verdict(&ent, etab, &code, "fil_classe", harry).await,
        Verdict::Refuse
    );
    vider_accords(&ent, etab).await;
}
