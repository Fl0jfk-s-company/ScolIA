//! Socle 25, lots P9 (porte-monnaie de cantine) et P10 (attestations) : R-F20, R-P24, CF-72, PAY-180 à PAY-182, PAY-205 à PAY-208.
//! Migrations 5512 et 5513. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::NaiveDate;
use ent_auth::Role;
use ent_types::paiements_attestation::*;
use ent_types::paiements_porte_monnaie::*;
use ent_types::paiements_reglement::EncaisserBody;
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

async fn solde_de(ent: &PgEnt, etab: Uuid, u: Uuid, r: &str, pm: Uuid) -> i64 {
    ent.porte_monnaies_for_actor(etab, u, r, None)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.id == pm)
        .unwrap()
        .solde_centimes
}

/// Date de naissance par la projection autorisée (l'identité de l'élève est gardée contre l'écriture directe).
async fn naissance_il_y_a(ent: &PgEnt, eleve: Uuid, annees: i32) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = (now() - ($2 || ' years')::interval)::date WHERE id = $1")
        .bind(eleve)
        .bind(annees.to_string())
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn porte_monnaie_jamais_de_refus_de_repas_et_l_eleve_ne_voit_que_son_solde() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let (eleve, foyer) = (c.eleve_lea_id, c.foyer_lea_id);
    // Ouverture (une seule fois par élève : le rejeu retombe sur l'existant).
    let pm = match ent
        .porte_monnaie_ouvrir_for_actor(
            etab,
            u,
            r,
            &OuvrirPorteMonnaieBody {
                eleve_id: eleve,
                foyer_id: foyer,
                seuil_bas_centimes: None,
                plancher_centimes: None,
            },
        )
        .await
    {
        Ok(p) => p,
        Err(EntDbError::ConflitDossier(_)) => ent
            .porte_monnaies_for_actor(etab, u, r, Some(foyer))
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.eleve_id == eleve)
            .unwrap(),
        Err(e) => panic!("ouverture : {e:?}"),
    };
    // Un élève d'un autre foyer ne s'ouvre pas sur ce compte.
    assert!(matches!(
        ent.porte_monnaie_ouvrir_for_actor(
            etab,
            u,
            r,
            &OuvrirPorteMonnaieBody {
                eleve_id: c.eleve_tom_id,
                foyer_id: foyer,
                seuil_bas_centimes: None,
                plancher_centimes: None
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    // Droits : ni le parent ni le professeur ne rechargent ni ne fixent un tarif.
    let rech = RechargeBody {
        montant_centimes: 2_000,
        moyen: "cheque".into(),
        reference: Some("CHQ 77".into()),
        jour: None,
        cle_idempotence: None,
    };
    assert!(matches!(
        ent.porte_monnaie_recharger_for_actor(
            etab,
            c.parent_lea.user_id,
            Role::Parent.as_str(),
            pm.id,
            &rech
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.porte_monnaie_tarif_poser_for_actor(
            etab,
            c.prof.user_id,
            Role::Prof.as_str(),
            &TarifBody {
                kind: "midi".into(),
                tarif_centimes: 450
            }
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.porte_monnaie_tarif_poser_for_actor(
        etab,
        u,
        r,
        &TarifBody {
            kind: "midi".into(),
            tarif_centimes: 450,
        },
    )
    .await
    .expect("tarif");
    assert!(matches!(
        ent.porte_monnaie_tarif_poser_for_actor(
            etab,
            u,
            r,
            &TarifBody {
                kind: "dessert".into(),
                tarif_centimes: 1
            }
        )
        .await,
        Err(EntDbError::SaisieInvalide(_))
    ));

    let avant = solde_de(&ent, etab, u, r, pm.id).await;
    let m = ent
        .porte_monnaie_recharger_for_actor(etab, u, r, pm.id, &rech)
        .await
        .expect("recharge");
    assert!(m.numero.starts_with('M') && m.solde_apres_centimes == avant + 2_000);
    // Débits à la consommation, idempotents par passage.
    let jour = NaiveDate::from_ymd_opt(2026, 9, 14).unwrap();
    let p1 = Uuid::new_v4();
    assert!(ent
        .porte_monnaie_debiter_passage(etab, eleve, p1, "midi", jour)
        .await
        .unwrap());
    assert!(
        !ent.porte_monnaie_debiter_passage(etab, eleve, p1, "midi", jour)
            .await
            .unwrap(),
        "rejeu du même passage : sans effet"
    );
    assert_eq!(solde_de(&ent, etab, u, r, pm.id).await, avant + 2_000 - 450);
    // Aucun tarif pour ce type : aucun débit.
    assert!(!ent
        .porte_monnaie_debiter_passage(etab, eleve, Uuid::new_v4(), "soir", jour)
        .await
        .unwrap());
    // R-F20 : bien en dessous du plancher, le débit s'inscrit toujours (jamais de refus de repas) ; l'état le dit.
    for _ in 0..12 {
        assert!(ent
            .porte_monnaie_debiter_passage(etab, eleve, Uuid::new_v4(), "midi", jour)
            .await
            .expect("jamais de refus"));
    }
    let liste = ent
        .porte_monnaies_for_actor(etab, u, r, Some(foyer))
        .await
        .unwrap();
    let p = liste.iter().find(|p| p.id == pm.id).unwrap();
    assert!(p.solde_centimes < p.plancher_centimes && p.etat == EtatSolde::SousPlancher);
    // P9 : la famille est prévenue au franchissement (seuil puis plancher), pas à chaque repas.
    let avis = ent
        .mes_notifications(etab, c.parent_lea.user_id, 200)
        .await
        .unwrap()
        .into_iter()
        .filter(|n| n.kind == "fin.porte_monnaie_solde_bas")
        .count();
    assert!((1..=2).contains(&avis), "{avis} avis");
    // P9 : une recharge en espèces attend la caisse, y entre une fois, au montant exact.
    let especes = RechargeBody {
        montant_centimes: 1_500,
        moyen: "especes".into(),
        reference: None,
        jour: None,
        cle_idempotence: None,
    };
    let m_esp = ent
        .porte_monnaie_recharger_for_actor(etab, u, r, pm.id, &especes)
        .await
        .expect("recharge en espèces");
    let caisse = ent
        .creer_caisse_for_actor(
            etab,
            u,
            r,
            &ent_types::paiements_caisse::CreerCaisseBody {
                libelle: format!("Self {}", m_esp.numero),
                lieu: Some("Self".into()),
                nature: None,
            },
        )
        .await
        .expect("caisse");
    ent.ouvrir_caisse_for_actor(etab, u, r, caisse.id)
        .await
        .expect("ouverture");
    let attente = ent
        .recharges_a_entrer_en_caisse_for_actor(etab, u, r)
        .await
        .unwrap();
    assert!(attente
        .iter()
        .any(|x| x.id == m_esp.id && x.montant_centimes == 1_500));
    let entree = ent_types::paiements_caisse::MouvementBody {
        nature: "encaissement".into(),
        montant_centimes: None,
        reglement_id: None,
        recharge_id: Some(m_esp.id),
        reference: None,
        motif: None,
    };
    assert_eq!(
        ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &entree)
            .await
            .expect("entrée")
            .montant_centimes,
        1_500
    );
    assert!(matches!(
        ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &entree)
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let cheque = ent_types::paiements_caisse::MouvementBody {
        recharge_id: Some(m.id),
        ..entree.clone()
    };
    assert!(matches!(
        ent.mouvement_caisse_for_actor(etab, u, r, caisse.id, &cheque)
            .await,
        Err(EntDbError::SaisieInvalide(_))
    ));
    assert!(!ent
        .recharges_a_entrer_en_caisse_for_actor(etab, u, r)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == m_esp.id));
    // Une recharge ne s'annule pas si le solde passait sous le plancher (la dette ne se masque pas).
    assert!(matches!(
        ent.porte_monnaie_annuler_mouvement_for_actor(
            etab,
            u,
            Role::Compta.as_str(),
            pm.id,
            m.id,
            "chèque annulé par erreur"
        )
        .await,
        Err(EntDbError::ConflitDossier(_)) | Err(EntDbError::Forbidden)
    ));
    // Passage annulé : son débit est contre-passé, une seule fois.
    let avant_annul = solde_de(&ent, etab, u, r, pm.id).await;
    assert!(ent
        .porte_monnaie_rembourser_passage(etab, p1)
        .await
        .unwrap());
    assert!(!ent
        .porte_monnaie_rembourser_passage(etab, p1)
        .await
        .unwrap());
    assert_eq!(solde_de(&ent, etab, u, r, pm.id).await, avant_annul + 450);
    // Ajout seul : aucun mouvement ne se modifie ni ne se supprime.
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "UPDATE ent_fin_porte_monnaie_mouvement SET montant_centimes = 1 WHERE id = $1"
    )
    .bind(m.id)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_fin_porte_monnaie_mouvement WHERE id = $1")
            .bind(m.id)
            .execute(pool)
            .await
            .is_err()
    );
    // Famille : le payeur voit solde et mouvements ; un autre payeur, rien ; l'élève (s'il a un compte) : son solde seul (R-P24).
    let lea = ent
        .mon_porte_monnaie(etab, c.parent_lea.user_id)
        .await
        .unwrap();
    let mien = lea
        .iter()
        .find(|x| x.eleve_id == eleve)
        .expect("le payeur voit le porte-monnaie de son enfant");
    assert!(!mien.mouvements.is_empty());
    assert!(!ent
        .mon_porte_monnaie(etab, c.parent_tom.user_id)
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve_id == eleve));
    if let Some(compte) = c
        .eleves
        .iter()
        .find(|e| e.id == eleve)
        .and_then(|e| e.compte.as_ref())
    {
        let eleve_vue = ent.mon_porte_monnaie(etab, compte.user_id).await.unwrap();
        let v = eleve_vue
            .iter()
            .find(|x| x.eleve_id == eleve)
            .expect("l'élève voit son solde");
        assert!(
            v.mouvements.is_empty(),
            "l'élève ne voit que son solde, jamais les paiements (CF-72)"
        );
    }
}

#[tokio::test]
async fn attestations_montants_seuls_par_eleve_et_par_categorie() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, u, r) = (c.etablissement_id, c.compta.user_id, Role::Compta.as_str());
    let (eleve, foyer) = (c.eleve_tom_id, c.foyer_tom_id);
    let pool = ent.pool_verif();
    naissance_il_y_a(&ent, eleve, 3).await;
    // Pièce de 1 000 € : scolarité 600, garderie 200 (garde), cantine 200 (nourriture, exclue des frais de garde).
    let fid = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_fac_facture (id, etablissement_id, foyer_id, numero, libelle, statut, total_centimes, emise_at) VALUES ($1,$2,$3,$4,'Pièce P10','brouillon',100000, NULL)")
        .bind(fid).bind(etab).bind(foyer).bind(format!("P10{}", &fid.simple().to_string()[..9])).execute(pool).await.unwrap();
    for (cat, m) in [
        ("scolarite", 60_000_i64),
        ("garderie", 20_000),
        ("cantine", 20_000),
    ] {
        sqlx::query("INSERT INTO ent_fac_ligne (id, etablissement_id, facture_id, eleve_id, libelle, quantite, montant_unitaire_centimes, categorie) VALUES ($1,$2,$3,$4,$5,1,$6,$5)")
            .bind(Uuid::new_v4()).bind(etab).bind(fid).bind(eleve).bind(cat).bind(m).execute(pool).await.unwrap();
    }
    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', emise_at = now() WHERE id = $1")
        .bind(fid)
        .execute(pool)
        .await
        .unwrap();
    // Un règlement de 500 € sur cette pièce (imputation désignée).
    ent.encaisser_for_actor(
        etab,
        u,
        r,
        &EncaisserBody {
            foyer_id: foyer,
            moyen: "virement".into(),
            montant_centimes: 50_000,
            recu_le: None,
            reference: None,
            payeur_libelle: None,
            imputations: Some(vec![ent_types::paiements_reglement::ImputationDemandee {
                facture_id: fid,
                montant_centimes: 50_000,
            }]),
            cle_idempotence: None,
        },
    )
    .await
    .expect("règlement");
    let auj = crate::finances::aujourd_hui();
    let demande = |t: &str| AttestationDemande {
        foyer_id: Some(foyer),
        type_attestation: t.into(),
        eleve_id: Some(eleve),
        debut: Some(auj),
        fin: Some(auj),
    };

    // Le payeur du compte l'obtient en libre-service ; au prorata des lignes : 300 / 100 / 100 €.
    let a = ent
        .attestation_delivrer_for_actor(
            etab,
            c.parent_tom.user_id,
            Role::Parent.as_str(),
            &demande("paiement"),
        )
        .await
        .expect("attestation");
    let cat = |n: &str| {
        a.lignes
            .iter()
            .find(|l| l.categorie == n)
            .map(|l| l.montant_centimes)
    };
    assert_eq!(
        (cat("garderie"), cat("cantine")),
        (Some(10_000), Some(10_000))
    );
    assert!(a.numero.starts_with("AT") && a.conforme && a.empreinte.len() == 64);
    assert_eq!(
        a.total_centimes,
        a.lignes.iter().map(|l| l.montant_centimes).sum::<i64>()
    );
    // Frais de garde : la garde seule (garderie), la cantine et la scolarité sont exclues.
    let g = ent
        .attestation_delivrer_for_actor(etab, u, r, &demande("frais_garde"))
        .await
        .expect("frais de garde");
    assert!(
        g.lignes.iter().all(|l| l.categorie == "garderie")
            && g.lignes.iter().map(|l| l.montant_centimes).sum::<i64>() >= 10_000
    );
    // Un enfant de 8 ans n'a pas droit à l'attestation de frais de garde.
    naissance_il_y_a(&ent, eleve, 8).await;
    assert!(matches!(
        ent.attestation_delivrer_for_actor(etab, u, r, &demande("frais_garde"))
            .await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Un payeur ne délivre jamais l'attestation d'un autre compte (PAY-220, CF-93).
    let mut autre = demande("paiement");
    autre.foyer_id = Some(foyer);
    assert!(matches!(
        ent.attestation_delivrer_for_actor(
            etab,
            c.parent_lea.user_id,
            Role::Parent.as_str(),
            &autre
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.attestation_for_actor(etab, c.parent_lea.user_id, Role::Parent.as_str(), a.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .mes_attestations(etab, c.parent_lea.user_id)
        .await
        .unwrap()
        .iter()
        .all(|x| x.foyer_id != foyer));
    assert!(ent
        .mes_attestations(etab, c.parent_tom.user_id)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == a.id));
    // Quitus : refusé tant qu'une somme est due (il reste 500 € sur la pièce).
    assert!(matches!(
        ent.attestation_delivrer_for_actor(etab, u, r, &demande("quitus"))
            .await,
        Err(EntDbError::ConflitDossierDetail(_))
    ));
    // Relevé : factures et paiements dans l'ordre du temps.
    let rel = ent
        .attestation_delivrer_for_actor(etab, u, r, &demande("releve"))
        .await
        .expect("relevé");
    assert!(
        rel.lignes
            .iter()
            .any(|l| l.categorie.starts_with("Facture"))
            && rel
                .lignes
                .iter()
                .any(|l| l.categorie.starts_with("Paiement"))
    );
    // Ajout seul, scellé.
    assert!(
        sqlx::query("UPDATE ent_fin_attestation SET total_centimes = 1 WHERE id = $1")
            .bind(a.id)
            .execute(pool)
            .await
            .is_err()
    );
    let relue = ent.attestation_for_actor(etab, u, r, a.id).await.unwrap();
    assert_eq!(relue.empreinte, a.empreinte);
    assert!(relue.conforme);
}
