//! Ce qui était figé et se règle par établissement : sorties au portail, interlocuteurs proposés aux élèves,
//! justificatifs traités par un rôle créé par l'établissement. Base locale de test (feature `labo`).

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::labo;
use crate::tests_suivi_so4::eleve_compte;
use domain_eleve::{ControleSortieVerdict, SortieCreneau, UpsertSortieRegleNiveau};

/// Le jeu de labo saisit un accord pour cet élève : on repart d'une famille qui n'a rien répondu.
async fn sans_accord(ent: &PgEnt, etab: uuid::Uuid, eleve: uuid::Uuid) {
    sqlx::query("DELETE FROM ent_sortie_autorisation WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

async fn regler(ent: &PgEnt, cast: &LaboCast, cle: &str, v: bool) {
    let a = Acteur {
        etablissement_id: cast.etablissement_id,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    ent.structure_parametre_definir(&a, cle, serde_json::json!(v), None)
        .await
        .unwrap();
}

#[tokio::test]
async fn sans_reponse_de_la_famille_le_portail_refuse_sauf_reglage_et_regle() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve, cpe) = (cast.etablissement_id, cast.eleve_lea_id, cast.cpe.user_id);
    sans_accord(&ent, etab, eleve).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let midi = async || {
        ent.controle_sortie_for_actor(
            etab,
            "cpe",
            cpe,
            eleve,
            jour,
            SortieCreneau::Midi,
            None,
            None,
        )
        .await
        .unwrap()
        .verdict
    };
    assert_eq!(
        midi().await,
        ControleSortieVerdict::Refusee,
        "défaut inchangé"
    );
    regler(&ent, &cast, "sorties.sans_choix_suit_regle", true).await;
    assert_eq!(
        midi().await,
        ControleSortieVerdict::Refusee,
        "sans règle, rien ne s'ouvre"
    );
    let classe = ent
        .eleves
        .get(etab, eleve)
        .await
        .unwrap()
        .unwrap()
        .classe
        .unwrap();
    let niveau = domain_eleve::niveau_depuis_classe_ou_mef(Some(&classe), None).unwrap();
    ent.upsert_sortie_regle_niveau_for_actor(
        "cpe",
        UpsertSortieRegleNiveau {
            etablissement_id: etab,
            niveau,
            matin_autorise: false,
            midi_autorise: true,
            soir_autorise: true,
            choix_parent_interdit: false,
            actor_user_id: cpe,
        },
    )
    .await
    .unwrap();
    assert_eq!(midi().await, ControleSortieVerdict::Autorisee);
}

#[tokio::test]
async fn un_eleve_majeur_sort_librement_seulement_si_l_etablissement_le_regle() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, eleve, cpe) = (cast.etablissement_id, cast.eleve_lea_id, cast.cpe.user_id);
    sans_accord(&ent, etab, eleve).await;
    sqlx::query(
        "UPDATE ent_eleve SET date_naissance = (ent_aujourdhui_etab(etablissement_id) - INTERVAL '19 years')::date \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    assert!(ent.eleve_est_majeur(etab, eleve, jour).await.unwrap());
    let soir = async || {
        ent.controle_sortie_for_actor(
            etab,
            "cpe",
            cpe,
            eleve,
            jour,
            SortieCreneau::Soir,
            None,
            None,
        )
        .await
        .unwrap()
        .verdict
    };
    assert_eq!(soir().await, ControleSortieVerdict::Refusee);
    regler(&ent, &cast, "sorties.majeur_libre", true).await;
    assert_eq!(soir().await, ControleSortieVerdict::Autorisee);
}

#[tokio::test]
async fn un_interlocuteur_decoche_n_est_plus_propose_ni_accepte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = eleve_compte(&ent, etab, cast.eleve_lea_id).await;
    regler(&ent, &cast, "suivi.parler_psy", false).await;
    let proposes = ent
        .demande_destinataires_proposes(etab, eleve, "eleve")
        .await
        .unwrap();
    assert!(!proposes.contains(&"psy".to_string()) && proposes.contains(&"cpe".to_string()));
    assert!(ent
        .demande_emettre(etab, eleve, "eleve", "psy", None, false, None)
        .await
        .is_err());
    for c in ["social", "infirmerie", "cpe", "adulte_confiance"] {
        regler(&ent, &cast, &format!("suivi.parler_{c}"), false).await;
    }
    assert_eq!(
        ent.demande_destinataires_proposes(etab, eleve, "eleve")
            .await
            .unwrap(),
        ["cpe"],
        "il reste toujours quelqu'un pour lire"
    );
}

#[tokio::test]
async fn un_role_cree_par_l_etablissement_qui_a_le_droit_traite_les_justificatifs() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, prof) = (cast.etablissement_id, cast.prof.user_id);
    assert!(!ent
        .peut_trancher_justificatif(etab, prof, "prof")
        .await
        .unwrap());
    donner(&ent, etab, prof, &["absences.justifier"]).await;
    assert!(ent
        .peut_trancher_justificatif(etab, prof, "prof")
        .await
        .unwrap());
    assert!(ent
        .peut_trancher_justificatif(etab, cast.cpe.user_id, "cpe")
        .await
        .unwrap());
    let parent = cast.parent_lea.user_id;
    assert!(!ent
        .peut_trancher_justificatif(etab, parent, "parent")
        .await
        .unwrap());
}
