//! Socle 49, RH19d : virement des nets, IBAN demandé par le salarié, taux nationaux (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | droits, IBAN demandé par le salarié seul pour sa fiche, sans IBAN nommé et écarté | `lot_des_nets` |
//! | préparer ≠ valider, jamais son propre virement, jamais deux fois, annulation, cloisonnement | `lot_des_nets` |
//! | taux : droit, saisie ≠ validation | `taux_nationaux_deux_personnes` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh16::{annee_neuve, banc, bulletin};
use ent_types::comptabilite_achats::DefinirEmetteurBody;
use ent_types::paie_rh::{DecisionIbanBody, SaisirParametreBody};
use ent_types::paie_virements::*;
use uuid::Uuid;

#[tokio::test]
async fn lot_des_nets() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest, valid) = (b.c.etab, b.c.gest, b.c.valid);
    donner(&ent, etab, gest, &["paie.payer", "comptabilite.parametrer"]).await;
    let entite = ent_types::comptabilite::CreerEntiteBody {
        raison_sociale: "OGEC".into(),
        siren: None,
        regime: None,
        seuil_double_validation_centimes: None,
    };
    ent.cg_creer_entite_a(etab, gest, SEC, &entite, t(7, 9))
        .await
        .unwrap();
    ent.cg_definir_emetteur_a(
        etab,
        gest,
        SEC,
        &DefinirEmetteurBody {
            libelle: "Compte courant".into(),
            iban: "FR76 3000 6000 0112 3456 7890 189".into(),
            bic: None,
            titulaire: "OGEC de test".into(),
        },
        t(7, 9),
    )
    .await
    .unwrap();

    let annee = annee_neuve();
    bulletin(&ent, &b, annee, 1, true, b.moi, b.contrat_moi, 152_000).await;
    let calcul: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_paie_calcul WHERE etablissement_id = $1 AND employeur_id = $2 AND annee = $3",
    )
    .bind(etab)
    .bind(b.c.employeur)
    .bind(annee)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();

    // IBAN : le salarié ne demande que pour sa fiche, mot de passe confirmé.
    let prof = cast.prof.user_id;
    let corps = DemanderMonIbanBody {
        iban: "DE89 3704 0044 0532 0130 00".into(),
        mot_de_passe: crate::seed::LABO_PASSWORD.into(),
    };
    assert!(ent
        .rh_demander_mon_iban_a(etab, prof, b.autre, &corps, t(8, 9))
        .await
        .is_err());
    ent.rh_demander_mon_iban_a(etab, prof, b.moi, &corps, t(8, 9))
        .await
        .unwrap();
    interdit(ent.rh_ibans_a_valider_a(etab, prof, "prof").await);
    let d = ent.rh_ibans_a_valider_a(etab, valid, COMPTA).await.unwrap();
    assert!(d.iter().any(|x| x.salarie_id == b.moi && x.par_le_salarie));

    // Avant validation de l'IBAN : rien à virer, le salarié est nommé et écarté.
    interdit(ent.paie_virements_nets_a(etab, prof, "prof").await);
    let vue = ent.paie_virements_nets_a(etab, gest, SEC).await.unwrap();
    let c = vue.calculs.iter().find(|x| x.calcul_id == calcul).unwrap();
    assert!(c.a_payer.is_empty());
    assert_eq!(c.ecartes[0].motif.as_deref(), Some("sans_iban"));
    let preparer = PreparerLotNetsBody {
        calcul_id: calcul,
        date_execution: None,
    };
    en_conflit(
        ent.paie_lot_nets_preparer_a(etab, gest, SEC, &preparer, t(8, 10))
            .await,
    );

    let demande = d.iter().find(|x| x.salarie_id == b.moi).unwrap().id;
    ent.rh_decider_iban_a(
        etab,
        valid,
        COMPTA,
        demande,
        &DecisionIbanBody {
            accepter: true,
            motif: None,
        },
        t(8, 11),
    )
    .await
    .unwrap();
    let lot = ent
        .paie_lot_nets_preparer_a(etab, gest, SEC, &preparer, t(8, 12))
        .await
        .unwrap();
    assert_eq!((lot.lot.nb_paiements, lot.lot.total_centimes), (1, 152_000));
    // Jamais deux fois le même bulletin.
    en_conflit(
        ent.paie_lot_nets_preparer_a(etab, gest, SEC, &preparer, t(8, 12))
            .await,
    );
    let id = lot.lot.id;
    let mdp = ValiderLotNetsBody {
        mot_de_passe: crate::seed::LABO_PASSWORD.into(),
    };
    // Préparer n'est pas valider ; le bénéficiaire ne valide pas, même avec le droit.
    en_conflit(
        ent.paie_lot_nets_valider_a(etab, gest, SEC, id, &mdp, t(8, 13))
            .await,
    );
    donner(&ent, etab, prof, &["paie.payer"]).await;
    en_conflit(
        ent.paie_lot_nets_valider_a(etab, prof, "prof", id, &mdp, t(8, 13))
            .await,
    );
    // R-RH58 : le fichier porte le net de chacun, `paie.payer` seul ne suffit pas.
    interdit(
        ent.paie_lot_nets_fichier_a(etab, gest, SEC, id, t(8, 13))
            .await,
    );
    donner(&ent, etab, gest, &["paie.calculer"]).await;
    en_conflit(
        ent.paie_lot_nets_fichier_a(etab, gest, SEC, id, t(8, 13))
            .await,
    );
    let v = ent
        .paie_lot_nets_valider_a(etab, valid, COMPTA, id, &mdp, t(8, 14))
        .await
        .unwrap();
    assert_eq!(v.lot.etat, "valide");
    let f = ent
        .paie_lot_nets_fichier_a(etab, gest, SEC, id, t(8, 15))
        .await
        .unwrap();
    assert!(
        f.contenu.contains("pain.001.001.03") && f.contenu.contains("<CtrlSum>1520.00</CtrlSum>")
    );
    assert!(f.contenu.contains("DE89370400440532013000"));

    // Un fichier téléchargé ne s'annule qu'avec la confirmation qu'il n'est pas parti.
    let annuler = |confirme| AnnulerLotNetsBody {
        motif: "compte émetteur erroné".into(),
        confirme_non_transmis: confirme,
    };
    en_conflit(
        ent.paie_lot_nets_annuler_a(etab, gest, SEC, id, &annuler(false), t(8, 16))
            .await,
    );
    ent.paie_lot_nets_annuler_a(etab, gest, SEC, id, &annuler(true), t(8, 16))
        .await
        .unwrap();
    ent.paie_lot_nets_preparer_a(etab, gest, SEC, &preparer, t(8, 17))
        .await
        .unwrap();

    // Cloisonnement : un autre établissement ne voit ni le lot ni le calcul.
    let autre = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let x = autre.administratif.user_id;
    donner(&ent, autre.etablissement_id, x, &["paie.payer"]).await;
    let e = autre.etablissement_id;
    assert!(ent.paie_lot_nets_a(e, x, SEC, id).await.is_err());
    assert!(ent
        .paie_lot_nets_preparer_a(e, x, SEC, &preparer, t(8, 18))
        .await
        .is_err());
    interdit(ent.paie_lot_nets_a(etab, x, SEC, id).await);
}

#[tokio::test]
async fn taux_nationaux_deux_personnes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    // Un autre établissement existe : sans compte d'opérateur, personne d'un établissement ne change le référentiel commun.
    let autre = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, 'taux-' || substr($1::text, 1, 8), 'Autre')")
        .bind(autre)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let annee = annee_neuve();
    let corps = SaisirParametreBody {
        code: "ccn_contingent_heures_sup".into(),
        cle: String::new(),
        idcc: Some("3218".into()),
        valeur: 130,
        du: chrono::NaiveDate::from_ymd_opt(annee, 1, 1).unwrap(),
        au: Some(chrono::NaiveDate::from_ymd_opt(annee, 12, 31).unwrap()),
        source_texte: "essai de saisie".into(),
        source_url: None,
    };
    interdit(
        ent.rh_taux_saisir_a(c.etab, c.gest, SEC, &corps, t(9, 8))
            .await,
    );
    for u in [c.gest, c.valid] {
        sqlx::query(
            "INSERT INTO plt_operateur (user_id, role, confidentialite_signee_le, actif) VALUES ($1, 'operateur', now(), true) \
             ON CONFLICT (user_id) DO UPDATE SET actif = true, role = 'operateur'",
        )
        .bind(u)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    }
    interdit(
        ent.rh_taux_saisir_a(c.etab, cast.prof.user_id, "prof", &corps, t(9, 8))
            .await,
    );
    let id = ent
        .rh_taux_saisir_a(c.etab, c.gest, SEC, &corps, t(9, 8))
        .await
        .unwrap();
    en_conflit(
        ent.rh_taux_valider_a(c.etab, c.gest, SEC, id, t(9, 9))
            .await,
    );
    ent.rh_taux_valider_a(c.etab, c.valid, COMPTA, id, t(9, 9))
        .await
        .unwrap();
    en_conflit(
        ent.rh_taux_retirer_a(c.etab, c.gest, SEC, id, t(9, 9))
            .await,
    );
}
