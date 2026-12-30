//! Socle 36, lot SO2 (information préoccupante et signalement). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{agent, labo, objet};
use chrono::Duration;
use uuid::Uuid;

const CELLULE: [&str; 8] = [
    "suivi.cellule_protection.gerer",
    "suivi.ip.lire",
    "suivi.ip.valider",
    "suivi.ip.transmettre",
    "suivi.ip.rediger",
    "suivi.signalement.rediger",
    "suivi.signalement.transmettre",
    "suivi.journal.lire",
];

fn aujourdhui() -> chrono::NaiveDate {
    domain_eleve::horloge::jour_paris()
}

/// Chef (titulaire) = direction, délégué = administratif, membre = CPE ; rédacteur = prof (droit de rédiger seulement).
pub(crate) async fn preparer(ent: &PgEnt, cast: &LaboCast) -> (Uuid, Uuid, Uuid, Uuid) {
    let etab = cast.etablissement_id;
    for u in [
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
    ] {
        donner(ent, etab, u, &CELLULE).await;
    }
    donner(
        ent,
        etab,
        cast.prof.user_id,
        &["suivi.ip.rediger", "suivi.signalement.rediger"],
    )
    .await;
    let dir = cast.direction.user_id;
    let a_chef = agent(ent, etab, dir).await;
    let a_del = agent(ent, etab, cast.administratif.user_id).await;
    let a_cpe = agent(ent, etab, cast.cpe.user_id).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a_chef, "titulaire")
        .await
        .unwrap();
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a_del, "delegue")
        .await
        .unwrap();
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", a_cpe, "membre")
        .await
        .unwrap();
    agent(ent, etab, cast.prof.user_id).await;
    (a_chef, a_del, a_cpe, Uuid::new_v4())
}

#[tokio::test]
async fn aucun_droit_par_defaut_et_un_redacteur_ne_voit_pas_les_suites() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleve_lea_id;
    assert!(matches!(
        ent.ip_ouvrir(etab, cast.prof.user_id, "prof", eleve, "ip")
            .await,
        Err(EntDbError::Forbidden)
    ));
    preparer(&ent, &cast).await;
    let prof = cast.prof.user_id;
    let id = ent
        .ip_ouvrir(etab, prof, "prof", eleve, "ip")
        .await
        .unwrap();
    ent.ip_version_ajouter(etab, prof, "prof", id, "Faits datés : « il m'a dit… »")
        .await
        .unwrap();
    // Le rédacteur voit son dossier et son statut, sans suites.
    let d = ent.ip_dossier_lire(etab, prof, "prof", id).await.unwrap();
    assert_eq!(d.dossier.etat, "redaction");
    assert!(d.suites.is_none());
    assert_eq!(
        ent.ip_dossiers_lister(etab, prof, "prof", None)
            .await
            .unwrap()
            .len(),
        1
    );
    // Le rédacteur ne valide pas, ne transmet pas, ne clôt pas.
    assert!(ent
        .ip_valider(etab, prof, "prof", id, Uuid::new_v4(), true)
        .await
        .is_err());
    assert!(ent
        .ip_cloturer(etab, prof, "prof", id, "erreur")
        .await
        .is_err());
    // Un autre porteur du droit de rédiger, hors cellule et hors dossier : introuvable.
    assert!(ent
        .ip_dossier_lire(etab, cast.compta.user_id, "compta", id)
        .await
        .is_err());
    // La cellule voit tout.
    let dir = cast.direction.user_id;
    assert!(ent
        .ip_dossier_lire(etab, dir, "direction", id)
        .await
        .unwrap()
        .suites
        .is_some());
}

#[tokio::test]
async fn circuit_complet_ip_validation_passkey_information_transmission_retour_cloture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleve_tom_id;
    let (dir, del, cpe) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
    );
    preparer(&ent, &cast).await;
    let id = ent.ip_ouvrir(etab, cpe, "cpe", eleve, "ip").await.unwrap();
    let v1 = ent
        .ip_version_ajouter(etab, cpe, "cpe", id, "Premier jet.")
        .await
        .unwrap();
    let v2 = ent
        .ip_version_ajouter(
            etab,
            cpe,
            "cpe",
            id,
            "Texte final, propos entre guillemets.",
        )
        .await
        .unwrap();
    // Le texte est scellé en base ; l'empreinte est celle du clair.
    let (stocke, emp): (String, String) =
        sqlx::query_as("SELECT texte, empreinte FROM ent_ip_version WHERE id = $1")
            .bind(v2)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(stocke.starts_with("enc:") && !stocke.contains("guillemets") && emp.len() == 64);
    let versions = ent.ip_versions_lire(etab, cpe, "cpe", id).await.unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1].texte, "Texte final, propos entre guillemets.");
    let _ = v1;
    // Ajout seul.
    assert!(
        sqlx::query("UPDATE ent_ip_version SET empreinte = $2 WHERE id = $1")
            .bind(v2)
            .bind("0".repeat(64))
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Validation : passkey exigée, décideur seulement (le membre simple ne valide pas).
    assert!(ent
        .ip_valider(etab, del, "administratif", id, Uuid::new_v4(), false)
        .await
        .is_err());
    assert!(
        ent.ip_valider(etab, cpe, "cpe", id, Uuid::new_v4(), true)
            .await
            .is_err(),
        "membre simple"
    );
    ent.ip_valider(etab, del, "administratif", id, Uuid::new_v4(), true)
        .await
        .unwrap();
    assert!(
        ent.ip_valider(etab, dir, "direction", id, Uuid::new_v4(), true)
            .await
            .is_err(),
        "déjà validée"
    );
    // Transmission sans décision sur l'information des titulaires : refus (R-SOC9).
    assert!(ent
        .ip_transmettre(
            etab,
            dir,
            "direction",
            id,
            "courriel_securise",
            false,
            false
        )
        .await
        .is_err());
    // Décision humaine motivée : « non informés » exige un motif.
    assert!(ent
        .ip_titulaires_consigner(etab, dir, "direction", id, false, None, None)
        .await
        .is_err());
    ent.ip_titulaires_consigner(
        etab,
        dir,
        "direction",
        id,
        false,
        Some("risque_de_pression"),
        None,
    )
    .await
    .unwrap();
    assert!(
        ent.ip_titulaires_consigner(etab, dir, "direction", id, true, None, Some("entretien"))
            .await
            .is_err(),
        "une seule décision"
    );
    let t = ent
        .ip_transmettre(
            etab,
            dir,
            "direction",
            id,
            "courriel_securise",
            false,
            false,
        )
        .await
        .unwrap();
    assert_eq!(t.len(), 1);
    assert!(
        ent.ip_transmettre(etab, dir, "direction", id, "courrier", false, false)
            .await
            .is_err(),
        "déjà transmise"
    );
    // Accusé une fois ; retour ; relances.
    let o = objet(&ent, etab).await;
    ent.ip_accuse_deposer(etab, dir, "direction", t[0], o)
        .await
        .unwrap();
    assert!(ent
        .ip_accuse_deposer(etab, dir, "direction", t[0], o)
        .await
        .is_err());
    assert!(
        ent.ip_relances_dues(etab, dir, "direction")
            .await
            .unwrap()
            .is_empty(),
        "transmis aujourd'hui"
    );
    ent.ip_retour_enregistrer(
        etab,
        dir,
        "direction",
        id,
        "evaluation_en_cours",
        aujourdhui(),
        None,
    )
    .await
    .unwrap();
    assert!(ent
        .ip_retour_enregistrer(
            etab,
            dir,
            "direction",
            id,
            "mesure",
            aujourdhui() + Duration::days(2),
            None
        )
        .await
        .is_err());
    // Complément après transmission : nouvelle version marquée, dossier toujours transmis.
    ent.ip_version_ajouter(etab, cpe, "cpe", id, "Fait nouveau.")
        .await
        .unwrap();
    let d = ent
        .ip_dossier_lire(etab, dir, "direction", id)
        .await
        .unwrap();
    assert_eq!(d.dossier.etat, "transmise");
    assert!(!d.dossier.derniere_validee);
    // Le complément se valide, puis part à son tour ; le dossier reste transmis.
    ent.ip_valider(etab, del, "administratif", id, Uuid::new_v4(), true)
        .await
        .unwrap();
    assert_eq!(
        ent.ip_transmettre(etab, dir, "direction", id, "courrier", false, false)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        ent.ip_dossier_lire(etab, dir, "direction", id)
            .await
            .unwrap()
            .dossier
            .etat,
        "transmise"
    );
    ent.ip_cloturer(etab, dir, "direction", id, "suite_donnee")
        .await
        .unwrap();
    assert!(ent
        .ip_version_ajouter(etab, cpe, "cpe", id, "Trop tard.")
        .await
        .is_err());
    // Les gestes sont tracés dans le journal, sans contenu.
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_sui_acces WHERE etablissement_id = $1 AND cercle = 'protection' AND categorie LIKE 'ip_%'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(n >= 10);
}

#[tokio::test]
async fn signalement_au_procureur_passkey_et_copie_crip() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, del) = (cast.direction.user_id, cast.administratif.user_id);
    preparer(&ent, &cast).await;
    let id = ent
        .ip_ouvrir(etab, del, "administratif", cast.eleve_lea_id, "signalement")
        .await
        .unwrap();
    ent.ip_version_ajouter(etab, del, "administratif", id, "Faits graves (CPP 40).")
        .await
        .unwrap();
    ent.ip_valider(etab, dir, "direction", id, Uuid::new_v4(), true)
        .await
        .unwrap();
    // Pas de décision « titulaires » pour un signalement ; la transmission exige la passkey.
    assert!(ent
        .ip_titulaires_consigner(etab, dir, "direction", id, true, None, Some("entretien"))
        .await
        .is_err());
    assert!(ent
        .ip_transmettre(etab, dir, "direction", id, "courrier", true, false)
        .await
        .is_err());
    let t = ent
        .ip_transmettre(etab, dir, "direction", id, "courrier", true, true)
        .await
        .unwrap();
    assert_eq!(t.len(), 2, "parquet et copie CRIP");
    let d = ent
        .ip_dossier_lire(etab, dir, "direction", id)
        .await
        .unwrap();
    let dest: Vec<_> = d
        .suites
        .unwrap()
        .transmissions
        .into_iter()
        .map(|t| t.destinataire)
        .collect();
    assert!(dest.contains(&"parquet".to_string()) && dest.contains(&"crip".to_string()));
}

#[tokio::test]
async fn auteur_presume_n_a_aucun_acces_et_la_cellule_decide_sans_lui() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, del) = (cast.direction.user_id, cast.administratif.user_id);
    let (a_chef, _, _, _) = preparer(&ent, &cast).await;
    let id = ent
        .ip_ouvrir(etab, del, "administratif", cast.eleve_lea_id, "ip")
        .await
        .unwrap();
    ent.ip_version_ajouter(etab, del, "administratif", id, "Le chef est mis en cause.")
        .await
        .unwrap();
    // Le délégué déclare le chef empêché (auteur présumé) : le chef ne voit plus rien, le délégué valide.
    ent.suivi_empechement_declarer(etab, del, "administratif", a_chef, "auteur_presume", None)
        .await
        .unwrap();
    assert!(ent
        .ip_dossier_lire(etab, dir, "direction", id)
        .await
        .is_err());
    assert!(matches!(
        ent.ip_dossiers_lister(etab, dir, "direction", None).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .ip_ouvrir(etab, dir, "direction", cast.eleve_tom_id, "ip")
        .await
        .is_err());
    ent.ip_valider(etab, del, "administratif", id, Uuid::new_v4(), true)
        .await
        .unwrap();
}
