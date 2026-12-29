//! Ce qui était figé et se règle par établissement : sorties au portail, interlocuteurs proposés aux élèves,
//! justificatifs traités par un rôle créé par l'établissement. Base locale de test (feature `labo`).

use super::*;
use crate::ref_commun::Acteur;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::labo;
use crate::tests_suivi_so4::eleve_compte;
use domain_eleve::{
    ControleSortieVerdict, SortieCreneau, UpsertSortieRegleNiveau, UpsertSortieRegleRegime,
};

/// Le jeu de labo saisit un accord pour cet élève : on repart d'une famille qui n'a rien répondu.
async fn sans_accord(ent: &PgEnt, etab: uuid::Uuid, eleve: uuid::Uuid) {
    sqlx::query(
        "DELETE FROM ent_sortie_autorisation WHERE etablissement_id = $1 AND eleve_id = $2",
    )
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
    // Une date de naissance ne s'écrit que par la projection d'identité.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_eleve SET date_naissance = (ent_aujourdhui_etab(etablissement_id) - INTERVAL '19 years')::date \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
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
    let (perimee, _) = ent.precisions_accord(etab, eleve).await.unwrap();
    assert!(!perimee);
    let affiche = ent.accord_affiche(etab, eleve, None).await.unwrap();
    assert!(
        affiche.is_some_and(|a| a.soir),
        "l'élève lit la même chose que le portail"
    );
    // « Aucune sortie » pour son régime est une interdiction de l'établissement : elle l'emporte.
    sqlx::query("UPDATE ent_eleve SET regime = 'INT' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.upsert_sortie_regle_regime_for_actor(
        "cpe",
        UpsertSortieRegleRegime {
            etablissement_id: etab,
            regime: "INT".into(),
            matin_autorise: false,
            midi_autorise: false,
            soir_autorise: false,
            choix_parent_interdit: true,
            actor_user_id: cpe,
        },
    )
    .await
    .unwrap();
    assert_eq!(soir().await, ControleSortieVerdict::Refusee);
}

/// Une classe dont le nom ne dit pas le niveau (« CM2 A ») suit la règle du niveau auquel elle est rattachée, même
/// écrite autrement.
#[tokio::test]
async fn la_regle_d_un_niveau_d_ecole_s_applique_par_la_classe() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let niveau = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, 'CM2', 'Cours moyen 2')")
        .bind(niveau)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau_id) \
         SELECT gen_random_uuid(), $1, a.id, 'Colibris', 'Colibris', $2 FROM ent_annee_scolaire a \
          WHERE a.etablissement_id = $1 ORDER BY a.date_debut DESC LIMIT 1",
    )
    .bind(etab)
    .bind(niveau)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for (saisi, attendu) in [("cm2", "cm2"), ("6ème", "6e")] {
        let r = ent
            .upsert_sortie_regle_niveau_for_actor(
                "cpe",
                UpsertSortieRegleNiveau {
                    etablissement_id: etab,
                    niveau: saisi.into(),
                    matin_autorise: false,
                    midi_autorise: true,
                    soir_autorise: true,
                    choix_parent_interdit: false,
                    actor_user_id: cast.cpe.user_id,
                },
            )
            .await
            .unwrap();
        assert_eq!(r.niveau, attendu);
    }
    let (regle, _) = ent
        .regles_eleve(etab, Some("colibris"), None, None)
        .await
        .unwrap();
    assert!(regle.is_some_and(|r| !r.matin_autorise && r.midi_autorise));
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
    // Donné à un autre profil, le droit n'ouvre pas les élèves protégés ; la vie scolaire, elle, les suit toujours.
    let compta = cast.compta.user_id;
    donner(&ent, etab, compta, &["absences.justifier"]).await;
    let absence: uuid::Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_absence WHERE etablissement_id = $1 AND eleve_id = $2 LIMIT 1",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    crate::tests_eleve_revue_securite::proteger(&ent, &cast, cast.eleve_lea_id, &["hors_annuaire"])
        .await;
    let introuvable = |r: Result<_, EntDbError>| {
        matches!(
            r,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        )
    };
    let compta = ent
        .accepter_justificatif_for_actor(etab, compta, cast.compta.role.as_str(), absence, None)
        .await;
    assert!(introuvable(compta));
    let cpe = ent
        .accepter_justificatif_for_actor(etab, cast.cpe.user_id, "cpe", absence, None)
        .await;
    assert!(!introuvable(cpe));
}

#[tokio::test]
async fn une_demande_d_eleve_non_prise_apres_le_delai_regle_est_en_retard() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, psy) = (cast.etablissement_id, cast.psys[0].user_id);
    let eleve = eleve_compte(&ent, etab, cast.eleve_lea_id).await;
    donner(&ent, etab, psy, &["suivi.demande.traiter"]).await;
    donner(&ent, etab, cast.direction.user_id, &["suivi.parametrer"]).await;
    // La table est en ajout seul : la demande est posée directement avec sa date d'il y a trois heures.
    let id = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_sui_demande (id, etablissement_id, eleve_id, demandeur_user_id, pour_camarade, destinataire_type, le) \
         VALUES ($1, $2, $3, $4, false, 'psy', now() - interval '3 hours')",
    )
    .bind(id)
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let retard = async || {
        ent.demandes_file(etab, psy, "psy", true)
            .await
            .unwrap()
            .iter()
            .any(|l| l.id == id && l.en_retard)
    };
    assert!(!retard().await, "48 h par défaut");
    let mut p = ent
        .suivi_parametre_lire(etab, cast.direction.user_id, "direction")
        .await
        .unwrap();
    p.delai_reponse_demande_heures = 2;
    ent.suivi_parametre_ecrire(etab, cast.direction.user_id, "direction", &p)
        .await
        .unwrap();
    assert!(retard().await, "le délai réglé à 2 h est appliqué");
}

/// Heures calmes de la page « Réglages » : lues par le moteur d'avis, et appliquées aux autres envois sur demande.
#[tokio::test]
async fn les_heures_calmes_de_l_etablissement_sont_reglables_et_appliquees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let a = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: "direction",
    };
    let poser = async |cle: &str, v: serde_json::Value| {
        let ancienne = ent
            .structure_parametres(&a)
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.definition.cle == cle)
            .unwrap();
        let version = ancienne.personnalise.then_some(ancienne.version);
        ent.structure_parametre_definir(&a, cle, v, version).await.unwrap();
    };
    poser("notifications.calme_debut", serde_json::json!("19:00")).await;
    poser("notifications.calme_fin", serde_json::json!("08:00")).await;
    poser("notifications.calme_samedi", serde_json::json!(true)).await;
    poser("notifications.sms_alertes", serde_json::json!(true)).await;
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    let p = crate::ntf::reglages::lire_parametre(&mut tx, etab).await.unwrap();
    let plage = p.calme.plage.expect("plage");
    assert_eq!((plage.debut, plage.fin), (19 * 60, 8 * 60));
    assert_eq!(p.calme.jours, (1 << 5) | (1 << 6), "samedi ajouté, dimanche par défaut");
    assert!(crate::ntf::reglages::sms_alertes_actif(&mut tx, etab).await.unwrap());
    // Vendredi 20 h : le week-end calme repousse au lundi 8 h.
    let vendredi = chrono::NaiveDate::from_ymd_opt(2027, 3, 5).unwrap().and_hms_opt(20, 0, 0).unwrap();
    let lundi = chrono::NaiveDate::from_ymd_opt(2027, 3, 8).unwrap().and_hms_opt(8, 0, 0).unwrap();
    assert_eq!(crate::ntf::temps::sortir_du_calme(vendredi, p.calme), lundi);
    tx.commit().await.unwrap();

    // Appliquées aux autres envois seulement si l'établissement le demande, jamais à ce qui ne peut pas attendre, et sans faire
    // entrer dans les heures calmes de la personne (ici jusqu'à 9 h). Vendredi 5 mars 2027, 20 h à Paris.
    let maintenant = chrono::NaiveDate::from_ymd_opt(2027, 3, 5).unwrap().and_hms_opt(19, 0, 0).unwrap().and_utc();
    let parent = cast.parent_lea.user_id;
    let planifie = async |kind: &str| {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
        sqlx::query(
            "INSERT INTO ent_preference_notification (etablissement_id, user_id, canal_email, canal_sms, canal_push, resume, calme_debut, calme_fin)
             VALUES ($1, $2, true, false, false, 'immediat', 1260, 540)
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET canal_email = true, resume = 'immediat',
                 calme_debut = 1260, calme_fin = 540",
        )
        .bind(etab)
        .bind(parent)
        .execute(&mut *tx)
        .await
        .unwrap();
        let cle = format!("calme-etab-{}", uuid::Uuid::new_v4());
        let envoi = crate::notifications::EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: parent,
            kind,
            titre: "t",
            corps: "c",
            eleve_id: Some(cast.eleve_lea_id),
            notification_id: None,
            source_type: "systeme",
            source_id: uuid::Uuid::new_v4(),
            cle_dedup: cle.clone(),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email"],
        };
        let n = crate::notifications::planifier_envois(&mut tx, &envoi, maintenant).await.unwrap();
        assert_eq!(n, 1, "{kind}");
        let pour: chrono::DateTime<chrono::Utc> =
            sqlx::query_scalar("SELECT planifie_pour FROM ent_notification_envoi WHERE cle_dedup = $1")
                .bind(&cle)
                .fetch_one(&mut *tx)
                .await
                .unwrap();
        // Transaction abandonnée : rien ne reste dans le jeu partagé.
        pour
    };
    assert_eq!(planifie("copie_corrigee").await, maintenant, "case éteinte : envoi immédiat");
    poser("notifications.calme_tous_avis", serde_json::json!(true)).await;
    let lundi_9h = chrono::NaiveDate::from_ymd_opt(2027, 3, 8).unwrap().and_hms_opt(8, 0, 0).unwrap().and_utc();
    assert_eq!(planifie("copie_corrigee").await, lundi_9h, "lundi 9 h, heure de Paris");
    assert_eq!(planifie("absence_constatee").await, maintenant, "un élève absent n'attend pas");
}
