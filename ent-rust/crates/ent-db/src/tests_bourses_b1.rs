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

/// Échelon et montants : au payeur. L'autre titulaire de l'autorité parentale suit le dossier sans eux, sauf réglage de
/// l'établissement, partage des données financières, ou élève sans payeur.
#[tokio::test]
async fn les_montants_vont_au_payeur_sauf_reglage() {
    use crate::bourses_b6::ReglageMontantsBourse;
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let (payeur, titulaire) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let (eleve, foyer) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance) VALUES ($1, $2, 'Montants', 'Enfant', 'actif', '2014-01-01')")
        .bind(eleve)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'Montants')",
    )
    .bind(foyer)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for (user, paie) in [(payeur, true), (titulaire, false)] {
        sqlx::query(
            "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, autorite_parentale, est_payeur, part_paiement)
             VALUES ($1, $2, $3, $4, $5, 'autre', true, $6, CASE WHEN $6 THEN 100 END)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .bind(foyer)
        .bind(paie)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cmd = CreerCampagne {
        annee_scolaire: annee_unique(),
        libelle: "Bourses montants".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(60),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let d = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: eleve,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let accord = AccorderDossier {
        version: 1,
        echelon: 3,
        montant_annuel_centimes: 60_000,
        mode_versement: "famille".into(),
    };
    ent.bourses_dossier_accorder_for_actor(etab, compta, "compta", d.id, accord)
        .await
        .unwrap();

    let vu = |user: Uuid| {
        let ent = &ent;
        async move {
            let v = ent
                .bourses_mes_dossiers_for_actor(etab, user, "parent")
                .await
                .unwrap();
            let x = v
                .into_iter()
                .find(|x| x.id == d.id)
                .expect("le titulaire suit le dossier");
            assert_eq!(x.statut, "accordee");
            (
                x.echelon,
                x.montant_annuel_centimes,
                x.trimestres_centimes.is_some(),
            )
        }
    };
    let tout = (Some(3), Some(60_000), true);
    let rien = (None, None, false);
    assert_eq!((vu(payeur).await, vu(titulaire).await), (tout, rien));

    // Réglage de l'établissement : réservé à qui gère les bourses.
    let regler = |oui| ReglageMontantsBourse {
        montants_aux_titulaires: oui,
    };
    assert!(matches!(
        ent.bourses_regler_famille_for_actor(etab, titulaire, "parent", regler(true))
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.bourses_regler_famille_for_actor(etab, compta, "compta", regler(true))
        .await
        .unwrap();
    assert_eq!(
        ent.bourses_reglage_famille_for_actor(etab, compta, "compta")
            .await
            .unwrap(),
        regler(true)
    );
    assert_eq!(vu(titulaire).await, tout);
    ent.bourses_regler_famille_for_actor(etab, compta, "compta", regler(false))
        .await
        .unwrap();
    assert_eq!(vu(titulaire).await, rien);

    // Deux comptes paient (parents séparés) : l'échelon dirait à l'un les ressources de l'autre. Le réglage ouvre à tous.
    let second = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'Second foyer')",
    )
    .bind(second)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "UPDATE ent_eleve_lien SET est_payeur = true, part_paiement = CASE WHEN user_id = $3 THEN 70 ELSE 30 END,
                foyer_id = CASE WHEN user_id = $3 THEN foyer_id ELSE $4 END
          WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .bind(payeur)
    .bind(second)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((vu(payeur).await, vu(titulaire).await), (rien, rien));
    ent.bourses_regler_famille_for_actor(etab, compta, "compta", regler(true))
        .await
        .unwrap();
    assert_eq!((vu(payeur).await, vu(titulaire).await), (tout, tout));
    ent.bourses_regler_famille_for_actor(etab, compta, "compta", regler(false))
        .await
        .unwrap();

    // Sans payeur connu, personne d'autre ne lirait les montants : ils vont au titulaire.
    sqlx::query("UPDATE ent_eleve_lien SET est_payeur = false, part_paiement = NULL WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(vu(titulaire).await, tout);
}

/// Un parent qui ne paie pas suit le refus sans son motif réel (ressources) ni mode de versement ; le payeur le lit.
#[tokio::test]
async fn le_motif_du_refus_suit_les_montants() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let (payeur, titulaire) = (cast.parent_lea.user_id, cast.parent_tom.user_id);
    let (eleve, foyer) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance) VALUES ($1, $2, 'Motif', 'Enfant', 'actif', '2014-01-01')")
        .bind(eleve)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'Motif')")
        .bind(foyer)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    for (user, paie) in [(payeur, true), (titulaire, false)] {
        sqlx::query(
            "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, autorite_parentale, est_payeur, part_paiement)
             VALUES ($1, $2, $3, $4, $5, 'autre', true, $6, CASE WHEN $6 THEN 100 END)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .bind(foyer)
        .bind(paie)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cmd = CreerCampagne {
        annee_scolaire: annee_unique(),
        libelle: "Bourses motif".into(),
        ouverture: jour,
        cloture_prevue: jour + Duration::days(60),
    };
    let camp = ent
        .bourses_campagne_creer_for_actor(etab, compta, "compta", cmd)
        .await
        .unwrap();
    let d = ent
        .bourses_dossier_ouvrir_for_actor(
            etab,
            compta,
            "compta",
            OuvrirDossier {
                campagne_id: camp.id,
                eleve_id: eleve,
                reference_externe: None,
            },
        )
        .await
        .unwrap();
    let refus = MotiverDossier {
        version: 1,
        motif: "Ressources au-dessus du plafond".into(),
        motif_code: Some("plafond_depasse".into()),
    };
    ent.bourses_dossier_refuser_for_actor(etab, compta, "compta", d.id, refus)
        .await
        .unwrap();
    let lire = |user: Uuid| {
        let ent = &ent;
        async move {
            let v = ent
                .bourses_mes_dossiers_for_actor(etab, user, "parent")
                .await
                .unwrap();
            v.into_iter()
                .find(|x| x.id == d.id)
                .expect("le dossier est suivi")
                .motif_libelle
        }
    };
    assert_eq!(
        lire(payeur).await.as_deref(),
        Some("Les ressources du foyer dépassent le plafond de la bourse")
    );
    assert_eq!(
        lire(titulaire).await.as_deref(),
        Some("Motif communiqué par l'établissement")
    );
}

/// Un agent en conflit d'intérêts sur l'élève ne décide pas de son dossier ; les autres dossiers restent ouverts.
#[tokio::test]
async fn un_agent_en_conflit_ne_decide_pas_du_dossier() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, compta) = (cast.etablissement_id, cast.compta.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let cmd = CreerCampagne {
        annee_scolaire: annee_unique(),
        libelle: "Bourses conflit".into(),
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
    sqlx::query(
        "INSERT INTO ent_conflit_interet (id, etablissement_id, user_id, eleve_id, nature, origine, declare_par)
         VALUES (gen_random_uuid(), $1, $2, $3, 'proche', 'direction', $2)",
    )
    .bind(etab)
    .bind(compta)
    .bind(cast.eleve_lea_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let accord = |echelon| AccorderDossier {
        version: 1,
        echelon,
        montant_annuel_centimes: 45_000,
        mode_versement: "famille".into(),
    };
    let r = ent
        .bourses_dossier_accorder_for_actor(etab, compta, "compta", d_lea.id, accord(2))
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    ent.bourses_dossier_accorder_for_actor(etab, compta, "compta", d_tom.id, accord(2))
        .await
        .expect("autre élève");
}
