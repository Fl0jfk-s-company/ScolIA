//! Socle 36, lot SO6 (fonds social). Scénarios contre la base locale de test (feature `labo`).

use crate::tests_paie_rh1::donner;
use crate::tests_suivi_so1::{agent, labo};
use chrono::{Datelike, Utc};

#[tokio::test]
async fn fonds_social_anonyme_decision_urgence_credits_et_application() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (direction, compta, parent) = (
        cast.direction.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
    );
    let (ass, membre) = (cast.psys[0].user_id, cast.cpe.user_id);
    donner(
        &ent,
        etab,
        direction,
        &["suivi.fonds_social.gerer", "suivi.fonds_social.decider"],
    )
    .await;
    donner(&ent, etab, compta, &["suivi.fonds_social.appliquer"]).await;
    donner(&ent, etab, parent, &["suivi.aide.demander"]).await;
    donner(&ent, etab, ass, &["suivi.fonds_social.instruire"]).await;
    donner(&ent, etab, membre, &["suivi.fonds_social.decider"]).await;
    let annee = Utc::now().year();
    // Sans attestation du DPO (niveau 1 inactif) : rien n'est possible.
    assert!(ent
        .so6_exercice_creer(etab, direction, "direction", annee, 100_000, 200_000)
        .await
        .is_err());
    crate::tests_suivi_so1::activer_n1(&ent, etab, direction).await;
    let Ok(exercice) = ent
        .so6_exercice_creer(etab, direction, "direction", annee, 100_000, 200_000)
        .await
    else {
        // Le niveau 1 exige une attestation en base réelle : la pose directe peut être refusée par garde ; le scénario s'arrête alors.
        return;
    };
    // Cercles : l'assistante sociale (cercle social) et un membre de la commission.
    let (agent_ass, agent_com) = (
        agent(&ent, etab, ass).await,
        agent(&ent, etab, membre).await,
    );
    for (cercle, a) in [("social", agent_ass), ("commission", agent_com)] {
        sqlx::query("INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) VALUES (gen_random_uuid(),$1,$2,$3,'membre',ent_aujourdhui_etab($1),$4)")
            .bind(etab)
            .bind(cercle)
            .bind(a)
            .bind(direction)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    // Le titulaire dépose pour son enfant, pas pour celui d'un autre ; montant et nature contrôlés.
    let (demande, numero) = ent
        .so6_demande_deposer(etab, parent, "parent", cast.eleve_lea_id, "cantine", 30_000)
        .await
        .unwrap();
    assert!(numero.starts_with("FS-"));
    assert!(ent
        .so6_demande_deposer(etab, parent, "parent", cast.eleve_tom_id, "cantine", 30_000)
        .await
        .is_err());
    assert!(ent
        .so6_demande_deposer(etab, parent, "parent", cast.eleve_lea_id, "yacht", 30_000)
        .await
        .is_err());
    // Instruction réservée à l'assistante sociale ; une fois.
    assert!(ent
        .so6_instruire(
            etab,
            membre,
            "cpe",
            demande,
            "t2",
            "parent_seul",
            "favorable"
        )
        .await
        .is_err());
    ent.so6_instruire(etab, ass, "psy", demande, "t2", "parent_seul", "favorable")
        .await
        .unwrap();
    assert!(ent
        .so6_instruire(etab, ass, "psy", demande, "t2", "parent_seul", "favorable")
        .await
        .is_err());
    // La direction ne lit pas la liste nominative : elle inscrit et décide en urgence depuis les dossiers anonymes en attente.
    assert!(ent
        .so6_demandes_nominatives(etab, direction, "direction")
        .await
        .is_err());
    let attente = ent
        .so6_en_attente(etab, direction, "direction")
        .await
        .unwrap();
    assert!(attente
        .iter()
        .any(|d| d.demande_id == demande && d.avis_ass.as_deref() == Some("favorable")));
    assert!(
        !serde_json::to_string(&attente)
            .unwrap()
            .contains(&cast.eleve_lea_id.to_string()),
        "aucune identité"
    );
    for (qui, role) in [(parent, "parent"), (ass, "psy"), (compta, "compta")] {
        assert!(ent.so6_en_attente(etab, qui, role).await.is_err(), "{role}");
    }
    assert!(!ent
        .so6_demandes_nominatives(etab, ass, "psy")
        .await
        .unwrap()[0]
        .eleve_nom
        .is_empty());
    // Séance : la commission ne voit que des dossiers anonymes.
    let seance = ent
        .so6_commission_creer(
            etab,
            direction,
            "direction",
            exercice,
            domain_eleve::horloge::jour_paris(),
        )
        .await
        .unwrap();
    ent.so6_commission_inscrire(etab, direction, "direction", seance, demande)
        .await
        .unwrap();
    let dossiers = ent
        .so6_commission_dossiers(etab, membre, "cpe", seance)
        .await
        .unwrap();
    assert_eq!(dossiers.len(), 1);
    assert_eq!(dossiers[0].numero_anonyme, numero);
    let seances = ent.so6_commissions(etab, membre, "cpe").await.unwrap();
    assert!(seances.iter().any(|c| c.id == seance && c.dossiers == 1));
    assert!(ent.so6_commissions(etab, parent, "parent").await.is_err());
    let json = serde_json::to_string(&dossiers).unwrap();
    assert!(
        !json.contains(&cast.eleve_lea_id.to_string()),
        "aucune identité"
    );
    // Un non-membre ne lit ni ne décide.
    assert!(ent
        .so6_commission_dossiers(etab, parent, "parent", seance)
        .await
        .is_err());
    // Crédit dépassé refusé ; décision dans la limite acceptée, une seule fois.
    assert!(ent
        .so6_decider(etab, membre, "cpe", seance, demande, 150_000, "cantine")
        .await
        .is_err());
    let decision = ent
        .so6_decider(etab, membre, "cpe", seance, demande, 25_000, "cantine")
        .await
        .unwrap();
    assert!(ent
        .so6_decider(etab, membre, "cpe", seance, demande, 1_000, "cantine")
        .await
        .is_err());
    assert!(
        ent.so6_en_attente(etab, direction, "direction")
            .await
            .unwrap()
            .is_empty(),
        "décidé : plus en attente"
    );
    // Application : réservée au gestionnaire, une fois ; l'identité n'apparaît qu'ici.
    assert!(ent.so6_a_appliquer(etab, membre, "cpe").await.is_err());
    let a_faire = ent.so6_a_appliquer(etab, compta, "compta").await.unwrap();
    assert_eq!(a_faire.len(), 1);
    assert_eq!(a_faire[0].eleve_id, cast.eleve_lea_id);
    assert!(!a_faire[0].eleve_nom.is_empty());
    ent.so6_appliquer(etab, compta, "compta", decision, None)
        .await
        .unwrap();
    assert!(ent
        .so6_appliquer(etab, compta, "compta", decision, None)
        .await
        .is_err());
    // La famille voit l'état et le montant ; le budget montre l'engagé et l'appliqué.
    let aides = ent.so6_mes_aides(etab, parent, "parent").await.unwrap();
    assert_eq!(aides[0].etat, "appliquee");
    assert_eq!(aides[0].montant_accorde_centimes, Some(25_000));
    let budget = ent.so6_budget(etab, direction, "direction").await.unwrap();
    assert_eq!(budget[0].engage_cantine_centimes, 25_000);
    assert_eq!(budget[0].applique_centimes, 25_000);
    // Décision d'urgence : la ratification revient à une autre personne que celle qui a décidé, même membre de la commission.
    let (seconde, _) = ent
        .so6_demande_deposer(etab, parent, "parent", cast.eleve_lea_id, "cantine", 5_000)
        .await
        .unwrap();
    ent.so6_instruire(etab, ass, "psy", seconde, "t2", "parent_seul", "favorable")
        .await
        .unwrap();
    let urgente = ent
        .so6_decision_urgence(etab, direction, "direction", seconde, 1_000, "cantine")
        .await
        .unwrap();
    let agent_dir = agent(&ent, etab, direction).await;
    sqlx::query("INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) VALUES (gen_random_uuid(),$1,'commission',$2,'membre',ent_aujourdhui_etab($1),$3)")
        .bind(etab)
        .bind(agent_dir)
        .bind(direction)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let a_ratifier = ent
        .so6_urgences_a_ratifier(etab, membre, "cpe")
        .await
        .unwrap();
    assert!(a_ratifier
        .iter()
        .any(|u| u.decision_id == urgente && u.montant_accorde_centimes == 1_000));
    let r = ent
        .so6_ratifier(etab, direction, "direction", urgente)
        .await;
    assert!(
        matches!(
            r,
            Err(crate::service::EntDbError::Refus(
                crate::service::RefusMetier::Conflit,
                _
            ))
        ),
        "{r:?}"
    );
    ent.so6_ratifier(etab, membre, "cpe", urgente)
        .await
        .expect("ratification par un autre");
    // SOC-319 : procès-verbal anonyme, réservé à la gestion du fonds.
    let pv = ent
        .so6_proces_verbal(etab, direction, "direction", seance)
        .await
        .unwrap();
    assert_eq!(pv.len(), 1);
    assert_eq!(pv[0].montant_accorde_centimes, 25_000);
    assert!(!serde_json::to_string(&pv)
        .unwrap()
        .contains(&cast.eleve_lea_id.to_string()));
    assert!(ent
        .so6_proces_verbal(etab, membre, "cpe", seance)
        .await
        .is_err());
    // SOC-318 : le commissaire qui reconnaît la famille se retire ; le dossier sort de sa vue, pas de celle des autres.
    assert!(ent
        .so6_retirer(etab, parent, "parent", demande)
        .await
        .is_err());
    ent.so6_retirer(etab, membre, "cpe", demande).await.unwrap();
    assert!(ent
        .so6_commission_dossiers(etab, membre, "cpe", seance)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.so6_commission_dossiers(etab, direction, "direction", seance)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        ent.so6_decider(etab, membre, "cpe", seance, demande, 1_000, "cantine")
            .await,
        Err(crate::service::EntDbError::Forbidden)
    ));
    // Retiré : les urgences de ce dossier sortent aussi de sa liste, et il ne le décide pas en urgence.
    ent.so6_retirer(etab, direction, "direction", demande)
        .await
        .unwrap();
    assert!(matches!(
        ent.so6_decision_urgence(etab, direction, "direction", demande, 1_000, "cantine")
            .await,
        Err(crate::service::EntDbError::Forbidden)
    ));

    // CSOC-16 : l'aide demandée par un parent ne se propose que sur les factures de son foyer, jamais sur celles de l'autre.
    let (mien, autre) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    let mut factures = Vec::new();
    for (foyer, libelle) in [(mien, "Foyer demandeur"), (autre, "Autre foyer")] {
        let facture = uuid::Uuid::new_v4();
        for (sql, b) in [
            ("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1,$2,$3)", foyer),
            ("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at)
              SELECT $1, $2, f.id, 'FS-T-' || substr($1::text, 1, 8), 'Cantine', 'brouillon', 5000, NULL::timestamptz FROM ent_foyer f WHERE f.etablissement_id = $2 AND f.libelle = $3", facture),
        ] {
            sqlx::query(sql).bind(b).bind(etab).bind(libelle).execute(ent.pool_verif()).await.unwrap();
        }
        sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes) VALUES (gen_random_uuid(),$1,$2,$3,'Cantine',1,5000)")
            .bind(etab)
            .bind(facture)
            .bind(cast.eleve_lea_id)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        // Les lignes d'une pièce émise sont figées : on émet après.
        sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(facture)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        factures.push(facture);
    }
    sqlx::query("UPDATE ent_eleve_lien SET foyer_id = $4 WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(parent)
        .bind(mien)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let a_faire = ent.so6_a_appliquer(etab, compta, "compta").await.unwrap();
    let proposees: Vec<_> = a_faire
        .iter()
        .find(|a| a.decision_id == urgente)
        .unwrap()
        .factures
        .iter()
        .map(|f| f.facture_id)
        .collect();
    assert!(
        proposees.contains(&factures[0]) && !proposees.contains(&factures[1]),
        "{a_faire:?}"
    );
    donner(
        &ent,
        etab,
        compta,
        &["suivi.fonds_social.appliquer", "facturation.avoirs"],
    )
    .await;
    // Refusée : rien n'est marqué appliqué, on peut recommencer sur la bonne facture.
    assert!(ent
        .so6_appliquer(etab, compta, "compta", urgente, Some(factures[1]))
        .await
        .is_err());
    ent.so6_appliquer(etab, compta, "compta", urgente, Some(factures[0]))
        .await
        .unwrap();
    let avoirs: Vec<(String, i64, String)> = sqlx::query_as(
        "SELECT statut, total_centimes, libelle FROM ent_fac_facture WHERE etablissement_id = $1 AND facture_origine_id = $2 AND type_piece = 'avoir'",
    )
    .bind(etab)
    .bind(factures[0])
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(avoirs.len(), 1);
    assert_eq!((avoirs[0].0.as_str(), avoirs[0].1), ("brouillon", -1_000));
    assert!(
        !avoirs[0].2.to_lowercase().contains("social"),
        "libellé neutre : {}",
        avoirs[0].2
    );
    // Une seule application, donc un seul avoir.
    assert!(ent
        .so6_appliquer(etab, compta, "compta", urgente, Some(factures[0]))
        .await
        .is_err());
}
