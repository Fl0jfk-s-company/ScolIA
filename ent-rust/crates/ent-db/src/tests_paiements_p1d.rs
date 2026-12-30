//! Socle 25, lot P1d : règlements, imputation désignée, reçus et quittances stockés, chèques en série, annulation
//! (PAY-153, PAY-163, PAY-165, PAY-219 ; R-P11, R-P18). Migration 5503.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use ent_auth::Role;
use ent_types::paiements_caisse::CreerRemiseBody;
use ent_types::paiements_reglement::*;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(
        crate::tests_rls_stricte::labo_selon_mode(&url, |e| {
            e.install_mail_dry_run();
        })
        .await,
    )
}

/// Une facture émise (pièce du foyer), sans passer par la génération annuelle.
async fn facture(ent: &PgEnt, etab: Uuid, foyer: Uuid, total: i64, ancienne_de_jours: i32) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at)
         VALUES ($1, $2, $3, $4, 'Pièce de test', 'emise', $5, now() - ($6 || ' days')::interval)",
    )
    .bind(id)
    .bind(etab)
    .bind(foyer)
    .bind(format!("T{}", &id.simple().to_string()[..10]))
    .bind(total)
    .bind(ancienne_de_jours.to_string())
    .execute(ent.pool_verif())
    .await
    .expect("facture de test");
    id
}

async fn statut(ent: &PgEnt, f: Uuid) -> String {
    sqlx::query_scalar("SELECT statut FROM ent_fac_facture WHERE id = $1")
        .bind(f)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn corps(foyer: Uuid, moyen: &str, montant: i64) -> EncaisserBody {
    EncaisserBody {
        foyer_id: foyer,
        moyen: moyen.into(),
        montant_centimes: montant,
        recu_le: None,
        reference: None,
        payeur_libelle: None,
        imputations: None,
        cle_idempotence: None,
    }
}

#[tokio::test]
async fn imputation_designee_recu_et_quittance_scelles() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    // Un foyer dédié : aucune pièce ni règlement d'un autre test.
    let foyer = c.foyer_lea_id;
    let ancienne = facture(&ent, etab, foyer, 10_000, 40).await;
    let recente = facture(&ent, etab, foyer, 8_000, 5).await;
    // Désignation (PAY-219) : la famille veut solder d'abord la plus récente ; le reste va à la plus ancienne.
    let mut b = corps(foyer, "cheque", 12_000);
    b.reference = Some("CHQ 4512".into());
    b.payeur_libelle = Some("Grand-mère Durand".into());
    b.imputations = Some(vec![ImputationDemandee {
        facture_id: recente,
        montant_centimes: 8_000,
    }]);
    let e = ent
        .encaisser_for_actor(etab, u, r, &b)
        .await
        .expect("encaissement");
    assert_eq!(e.non_impute_centimes, 0);
    let part = |f: Uuid| {
        e.imputations
            .iter()
            .find(|i| i.facture_id == f)
            .map(|i| i.montant_centimes)
    };
    assert_eq!((part(recente), part(ancienne)), (Some(8_000), Some(4_000)));
    assert_eq!(statut(&ent, recente).await, "soldee");
    assert_eq!(statut(&ent, ancienne).await, "emise");
    // Reçu et quittance : stockés, numérotés, scellés ; le tiers est nommé sur la pièce.
    assert!(e.recu.numero.starts_with('R') && e.recu.conforme && e.recu.empreinte.len() == 64);
    assert_eq!(e.recu.payeur_libelle.as_deref(), Some("Grand-mère Durand"));
    assert_eq!(e.recu.lignes.len(), 2);
    assert_eq!(
        e.quittances.len(),
        1,
        "une quittance pour la seule pièce soldée"
    );
    assert_eq!(e.quittances[0].facture_id, Some(recente));
    assert!(e.quittances[0].numero.starts_with('Q'));
    // Relue : même contenu, même empreinte (PAY-165) ; jamais modifiée ni supprimée.
    let relue = ent
        .recu_for_actor(etab, u, r, e.quittances[0].id)
        .await
        .unwrap();
    assert_eq!(relue, e.quittances[0]);
    let pool = ent.pool_verif();
    assert!(
        sqlx::query("UPDATE ent_fin_recu SET montant_centimes = 1 WHERE id = $1")
            .bind(e.recu.id)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_fin_recu_ligne WHERE recu_id = $1")
            .bind(e.recu.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Désignations incohérentes : refusées, rien n'est écrit.
    let avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_fin_reglement WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(pool)
            .await
            .unwrap();
    let mut mauvais = corps(foyer, "virement", 5_000);
    mauvais.imputations = Some(vec![ImputationDemandee {
        facture_id: Uuid::new_v4(),
        montant_centimes: 100,
    }]);
    assert!(matches!(
        ent.encaisser_for_actor(etab, u, r, &mauvais).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let apres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_fin_reglement WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(avant, apres);
    // Droits : le professeur n'encaisse ni ne lit ; un autre établissement ne voit rien.
    assert!(matches!(
        ent.encaisser_for_actor(
            etab,
            c.prof.user_id,
            Role::Prof.as_str(),
            &corps(foyer, "cheque", 100)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.reglements_for_actor(etab, c.prof.user_id, Role::Prof.as_str(), None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let (_, autre) = labo().await.unwrap();
    assert!(ent
        .recu_for_actor(autre.etablissement_id, autre.compta.user_id, r, e.recu.id)
        .await
        .is_err());
    // Événements : jamais de montant.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'paiements.reglement_annule' AND payload::text ~* 'centimes|montant'")
        .bind(etab).fetch_one(pool).await.unwrap();
    assert_eq!(n, 0);
}

#[tokio::test]
async fn annulation_par_contre_passation_et_cheque_impaye() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let foyer = c.foyer_lea_id;
    let f = facture(&ent, etab, foyer, 7_000, 3).await;
    let motif = |t: &str| AnnulerReglementBody {
        nature: t.into(),
        motif: "chèque saisi deux fois".into(),
    };
    // Erreur de saisie avant remise : la pièce soldée se rouvre, le reçu et la quittance sont annulés par des pièces.
    let e = ent
        .encaisser_for_actor(
            etab,
            u,
            r,
            &EncaisserBody {
                imputations: Some(vec![ImputationDemandee {
                    facture_id: f,
                    montant_centimes: 7_000,
                }]),
                ..corps(foyer, "cheque", 7_000)
            },
        )
        .await
        .unwrap();
    assert_eq!(statut(&ent, f).await, "soldee");
    assert!(
        matches!(
            ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &motif("cheque_impaye"))
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "pas remis : pas impayé"
    );
    assert!(matches!(
        ent.annuler_reglement_for_actor(
            etab,
            u,
            r,
            e.reglement_id,
            &AnnulerReglementBody {
                nature: "erreur_saisie".into(),
                motif: "x".into()
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(matches!(
        ent.annuler_reglement_for_actor(
            etab,
            c.parent_lea.user_id,
            Role::Parent.as_str(),
            e.reglement_id,
            &motif("erreur_saisie")
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let a = ent
        .annuler_reglement_for_actor(etab, u, r, e.reglement_id, &motif("erreur_saisie"))
        .await
        .expect("annulation");
    assert_eq!(a.factures_rouvertes, vec![f]);
    assert_eq!(statut(&ent, f).await, "emise");
    assert!(
        a.recu.numero.starts_with('A')
            && a.recu.recu_annule_id == Some(e.recu.id)
            && a.recu.conforme
    );
    let toutes = ent
        .recus_reglement_for_actor(etab, u, r, e.reglement_id)
        .await
        .unwrap();
    assert_eq!(
        toutes.iter().filter(|x| x.nature == "annulation").count(),
        2,
        "reçu et quittance annulés par pièce"
    );
    assert!(toutes.iter().all(|x| x.conforme), "aucune pièce modifiée");
    // Le compte retrouve son dû ; la contre-passation est une ligne négative, jamais une suppression.
    let somme: i64 = sqlx::query_scalar("SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fac_encaissement WHERE reglement_id = $1")
        .bind(e.reglement_id).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(somme, 0);
    assert!(
        matches!(
            ent.annuler_reglement_for_actor(etab, u, r, e.reglement_id, &motif("erreur_saisie"))
                .await,
            Err(EntDbError::ConflitDossier(_))
        ),
        "une seule fois"
    );
    let liste = ent
        .reglements_for_actor(etab, u, r, Some(foyer))
        .await
        .unwrap();
    assert_eq!(
        liste
            .iter()
            .find(|x| x.id == e.reglement_id)
            .and_then(|x| x.annule.clone())
            .as_deref(),
        Some("erreur_saisie")
    );
    // Les espèces annulées ne comptent plus dans le plafond du jour.
    let esp = ent
        .encaisser_for_actor(etab, u, r, &corps(foyer, "especes", 90_000))
        .await
        .unwrap();
    ent.annuler_reglement_for_actor(etab, u, r, esp.reglement_id, &motif("erreur_saisie"))
        .await
        .unwrap();
    ent.encaisser_for_actor(etab, u, r, &corps(foyer, "especes", 90_000))
        .await
        .expect("plafond libéré par l'annulation");

    // Chèque remis en banque : plus d'annulation pour erreur, c'est un chèque impayé (R-transaction du guichet).
    let g = facture(&ent, etab, foyer, 4_000, 2).await;
    let e2 = ent
        .encaisser_for_actor(
            etab,
            u,
            r,
            &EncaisserBody {
                imputations: Some(vec![ImputationDemandee {
                    facture_id: g,
                    montant_centimes: 4_000,
                }]),
                ..corps(foyer, "cheque", 4_000)
            },
        )
        .await
        .unwrap();
    ent.creer_remise_for_actor(
        etab,
        u,
        r,
        &CreerRemiseBody {
            reglement_ids: vec![e2.reglement_id],
        },
    )
    .await
    .expect("remise");
    assert!(matches!(
        ent.annuler_reglement_for_actor(etab, u, r, e2.reglement_id, &motif("erreur_saisie"))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let imp = ent
        .annuler_reglement_for_actor(etab, u, r, e2.reglement_id, &motif("cheque_impaye"))
        .await
        .expect("chèque impayé");
    assert_eq!(imp.factures_rouvertes, vec![g]);
    assert_eq!(statut(&ent, g).await, "emise");
    // Garde SQL : une contre-passation reprend exactement l'encaissement d'une même pièce.
    let (enc,): (Uuid,) = sqlx::query_as(
        "SELECT id FROM ent_fac_encaissement WHERE reglement_id = $1 AND contre_passe_id IS NULL",
    )
    .bind(e2.reglement_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let hors = sqlx::query(
        "INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, reglement_id, contre_passe_id)
         VALUES ($1, $2, $3, -1, 'cheque', $4, $5)")
        .bind(Uuid::new_v4()).bind(etab).bind(g).bind(e2.reglement_id).bind(enc).execute(ent.pool_verif()).await;
    assert!(hors.is_err(), "montant différent de l'encaissement corrigé");
}

#[tokio::test]
async fn serie_de_cheques_total_controle_et_exceptions() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let foyer = c.foyer_lea_id;
    let l = |f: Uuid, m: i64| LigneSerie {
        foyer_id: f,
        montant_centimes: m,
        reference: Some(format!("CHQ-{m}")),
        payeur_libelle: None,
    };
    let avant: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_fin_reglement WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    // Total du bordereau faux : rien n'est écrit.
    let faux = SerieBody {
        total_bordereau_centimes: 9_999,
        recu_le: None,
        lignes: vec![l(foyer, 1_000), l(foyer, 2_000)],
        cle_idempotence: None,
    };
    assert!(matches!(
        ent.encaisser_serie_for_actor(etab, u, r, &faux).await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    let apres: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_fin_reglement WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(avant, apres);
    // Un foyer inconnu part en exceptions sans arrêter les autres chèques.
    let b = SerieBody {
        total_bordereau_centimes: 6_000,
        recu_le: None,
        lignes: vec![l(foyer, 1_000), l(Uuid::new_v4(), 2_000), l(foyer, 3_000)],
        cle_idempotence: None,
    };
    let s = ent
        .encaisser_serie_for_actor(etab, u, r, &b)
        .await
        .expect("série");
    assert_eq!(s.enregistres.len(), 2);
    assert_eq!(s.exceptions.len(), 1);
    assert_eq!(
        (s.exceptions[0].rang, s.total_enregistre_centimes),
        (2, 4_000)
    );
    assert!(s.enregistres.iter().all(|x| x.recu_numero.starts_with('R')));
    assert!(ent
        .encaisser_serie_for_actor(
            etab,
            u,
            r,
            &SerieBody {
                total_bordereau_centimes: 0,
                recu_le: None,
                lignes: vec![],
                cle_idempotence: None
            }
        )
        .await
        .is_err());
}

#[tokio::test]
async fn deux_guichets_simultanes_ne_depassent_pas_le_plafond() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    // Un foyer sans règlement en espèces ce jour : on prend le foyer de Tom.
    let foyer = c.foyer_tom_id;
    let (c1, c2) = (
        corps(foyer, "especes", 60_000),
        corps(foyer, "especes", 60_000),
    );
    let (a, b) = tokio::join!(
        ent.encaisser_for_actor(etab, u, r, &c1),
        ent.encaisser_for_actor(etab, u, r, &c2)
    );
    assert_eq!(
        [a.is_ok(), b.is_ok()].iter().filter(|x| **x).count(),
        1,
        "sous verrou : une seule saisie passe, jamais 1 200 €"
    );
    let total: i64 = sqlx::query_scalar(
        "SELECT COALESCE(sum(montant_centimes), 0)::bigint FROM ent_fin_reglement WHERE etablissement_id = $1 AND foyer_id = $2 AND moyen = 'especes'
            AND recu_le = (now() AT TIME ZONE 'Europe/Paris')::date")
        .bind(etab).bind(foyer)
        .fetch_one(ent.pool_verif()).await.unwrap();
    assert!(total <= 100_000, "{total}");
}

#[tokio::test]
async fn les_recus_de_la_famille_sont_ceux_de_son_compte() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let e = ent
        .encaisser_for_actor(etab, u, r, &corps(c.foyer_lea_id, "virement", 1_500))
        .await
        .unwrap();
    let lea = ent.mes_recus(etab, c.parent_lea.user_id).await.unwrap();
    assert!(
        lea.iter().any(|x| x.id == e.recu.id),
        "le payeur du compte voit son reçu"
    );
    let tom = ent.mes_recus(etab, c.parent_tom.user_id).await.unwrap();
    assert!(
        !tom.iter().any(|x| x.id == e.recu.id),
        "un autre payeur ne le voit pas"
    );
}
