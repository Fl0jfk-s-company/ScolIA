//! Socle 12, AS13 : l'absence annoncée à l'accueil, contre la base locale de test (feature `labo`).

use crate::ia_commandes::{IssueConfirmation, COMMANDE_ABSENCE_DECLARER};
use crate::ia_repo::IaReglageModif;
use crate::tests_messagerie_m1::labo;
use crate::tests_paie_rh1::donner;
use domain_eleve::brouillon::{Parametre, Valeur};
use uuid::Uuid;

#[tokio::test]
async fn l_absence_annoncee_se_lit_puis_se_confirme() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, cpe) = (cast.admin.user_id, cast.cpe.user_id);
    donner(&ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    donner(&ent, etab, cpe, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    // La famille ne passe pas par l'assistant.
    assert!(ent
        .ia_extraire_declaration(etab, cast.parent_lea.user_id, "parent", "Absence demain")
        .await
        .is_err());

    let prenom = {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        let r: (String,) = sqlx::query_as(
            "SELECT btrim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        r.0
    };
    let p = ent
        .ia_extraire_declaration(
            etab,
            cpe,
            "cpe",
            &format!("{prenom} sera absent demain matin"),
        )
        .await
        .expect("phrase lue");
    assert_eq!(p.refus, None);
    let lea = p
        .eleves
        .iter()
        .find(|e| e.id == cast.eleve_lea_id)
        .expect("élève proposé");
    assert!(lea
        .appelants
        .iter()
        .any(|(id, _)| *id == cast.parent_lea.user_id));
    let jour = p.debut.expect("jour lu");
    assert_eq!(p.moment, "matin");

    let refus = ent
        .ia_extraire_declaration(etab, cpe, "cpe", "Justifie toutes les absences")
        .await
        .unwrap();
    assert_eq!(refus.refus, Some("qualification"));
    assert!(refus.eleves.is_empty());

    let param = |nom: &str, valeur: Valeur| Parametre {
        nom: nom.to_owned(),
        valeur,
    };
    let parametres = |appelant: Uuid| {
        vec![
            param("eleve_id", Valeur::Uuid(cast.eleve_lea_id)),
            param("appelant_id", Valeur::Uuid(appelant)),
            param("debut", Valeur::Date(jour)),
            param("fin", Valeur::Date(jour)),
            param("moment", Valeur::Code("matin".to_owned())),
            param("motif", Valeur::Code("autre".to_owned())),
        ]
    };
    // Une personne qui n'est pas responsable de l'élève ne peut pas être désignée.
    assert!(ent
        .ia_brouillon_preparer(
            etab,
            cpe,
            "cpe",
            COMMANDE_ABSENCE_DECLARER,
            parametres(adm),
            None
        )
        .await
        .is_err());
    let carte = ent
        .ia_brouillon_preparer(
            etab,
            cpe,
            "cpe",
            COMMANDE_ABSENCE_DECLARER,
            parametres(cast.parent_lea.user_id),
            None,
        )
        .await
        .expect("carte préparée");
    let compter = || async {
        ent.ia_extraire_declaration(etab, cpe, "cpe", "rien")
            .await
            .unwrap();
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        let n: (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_absence_declaration WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'active'",
        )
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap();
        n.0
    };
    assert_eq!(compter().await, 0, "rien avant la confirmation");
    assert!(matches!(
        ent.ia_brouillon_confirmer(etab, cpe, "cpe", carte, false)
            .await
            .unwrap(),
        IssueConfirmation::Execute { rejeu: false, .. }
    ));
    assert_eq!(compter().await, 1);
    // La même absence ne se prépare pas deux fois.
    assert!(ent
        .ia_brouillon_preparer(
            etab,
            cpe,
            "cpe",
            COMMANDE_ABSENCE_DECLARER,
            parametres(cast.parent_lea.user_id),
            None,
        )
        .await
        .is_err());

    // Un dernier jour avant le premier est refusé dès la carte.
    let mut inverse = parametres(cast.parent_lea.user_id);
    inverse[3] = param("fin", Valeur::Date(jour.pred_opt().unwrap()));
    inverse[4] = param("moment", Valeur::Code("journee".to_owned()));
    assert!(ent
        .ia_brouillon_preparer(etab, cpe, "cpe", COMMANDE_ABSENCE_DECLARER, inverse, None)
        .await
        .is_err());

    // Une fiche protégée n'est ni proposée ni acceptée pour qui ne la voit pas.
    let mut autre = parametres(cast.parent_lea.user_id);
    let lendemain = Valeur::Date(jour.succ_opt().unwrap());
    autre[2] = param("debut", lendemain.clone());
    autre[3] = param("fin", lendemain);
    crate::tests_eleve_revue_securite::proteger(&ent, &cast, cast.eleve_lea_id, &[]).await;
    let p = ent
        .ia_extraire_declaration(etab, cpe, "cpe", &format!("{prenom} sera absent demain"))
        .await
        .unwrap();
    assert!(p.eleves.iter().all(|e| e.id != cast.eleve_lea_id));
    assert!(ent
        .ia_brouillon_preparer(etab, cpe, "cpe", COMMANDE_ABSENCE_DECLARER, autre, None)
        .await
        .is_err());
}

#[tokio::test]
async fn l_appel_dicte_propose_sans_rien_pointer() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (adm, prof) = (cast.admin.user_id, cast.prof.user_id);
    donner(&ent, etab, adm, &["ia.parametrer", "ia.utiliser"]).await;
    donner(&ent, etab, prof, &["ia.utiliser"]).await;
    ent.ia_parametrer(
        etab,
        adm,
        "admin",
        &IaReglageModif {
            actif: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let jour = domain_eleve::horloge::jour_paris();
    let t = |h| chrono::NaiveTime::from_hms_opt(h, 0, 0).unwrap();
    let c = ent
        .seed_creneau_du_jour(etab, "4B", "AS13", prof, jour, t(8), t(9), None)
        .await
        .expect("créneau");
    let (appel, _) = ent
        .ouvrir_appel(etab, c.id, jour, prof, "prof")
        .await
        .expect("ouvrir");
    let prenom: (String,) = {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
            .await
            .unwrap();
        sqlx::query_as(
            "SELECT btrim(prenom || ' ' || nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap()
    };
    let p = ent
        .ia_dicter_appel(
            etab,
            prof,
            "prof",
            appel.id,
            &format!("Tous présents sauf {}, en retard de dix minutes", prenom.0),
        )
        .await
        .expect("phrase lue");
    assert!(p.tous_presents);
    assert_eq!(p.marques.len(), 1, "{p:?}");
    assert_eq!(p.marques[0].eleve_id, cast.eleve_lea_id);
    assert_eq!(
        (p.marques[0].etat, p.marques[0].minutes),
        ("retard", Some(10))
    );
    // Rien n'est pointé par la dictée.
    let apres = ent.appel_v2_lu(etab, appel.id, prof, "prof").await.unwrap();
    assert!(apres.lignes.iter().all(|l| l.etat != "retard"));
    // Sans l'assistant ouvert à la personne, rien n'est lu.
    assert!(ent
        .ia_dicter_appel(etab, cast.parent_lea.user_id, "parent", appel.id, "x")
        .await
        .is_err());
}
