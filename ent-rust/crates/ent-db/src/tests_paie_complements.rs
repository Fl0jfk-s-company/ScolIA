//! Socle 49, compléments RH2, RH6, RH7, RH19 et RH1 (feature `labo`) : délégation de pouvoir, période protégée, attestation santé
//! et sécurité, paiement des organismes.

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh16::{annee_neuve, banc, bulletin};
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_complements::*;
use ent_types::paie_rh::TerminerContratBody;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

#[tokio::test]
async fn delegation_de_pouvoir_exigee_pour_signer() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let prof = cast.prof.user_id;
    donner(&ent, c.etab, prof, &["rh.contrat.signer"]).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.cpe.user_id).await).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    let delegation = |delegataire_user_id: Uuid| EnregistrerDelegationBody {
        delegataire_user_id,
        objet: "contrats".into(),
        du: jour(1, 1),
        au: jour(12, 31),
        piece_ref: "décision du président".into(),
    };
    // Jamais à soi-même.
    assert!(ent
        .rh_enregistrer_delegation_pouvoir_a(c.etab, c.valid, COMPTA, &delegation(c.valid), t(7, 9))
        .await
        .is_err());
    ent.rh_enregistrer_delegation_pouvoir_a(c.etab, c.valid, COMPTA, &delegation(prof), t(7, 9))
        .await
        .unwrap();
    // Dès qu'une délégation existe, seul son titulaire signe.
    en_conflit(
        ent.rh_signer_contrat_a(
            c.etab,
            c.valid,
            COMPTA,
            k.id,
            &signature(),
            t(7, 10),
            jour(12, 7),
        )
        .await,
    );
    ent.rh_signer_contrat_a(
        c.etab,
        prof,
        "prof",
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn periode_protegee_bloque_le_licenciement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    let s = salarie(&ent, &c, agent_de(&ent, c.etab, cast.prof.user_id).await).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap();
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k.id,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    ent.rh_declarer_periode_protegee_a(
        c.etab,
        c.gest,
        SEC,
        &DeclarerPeriodeBody {
            salarie_id: s.id,
            motif: "maternite".into(),
            du: jour(9, 1),
            fin_fait: jour(12, 1),
            fin_protection: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();
    let fin = |motif: &str| TerminerContratBody {
        fin_le: jour(11, 30),
        motif: motif.into(),
    };
    en_conflit(
        ent.rh_terminer_contrat_a(
            c.etab,
            c.gest,
            SEC,
            k.id,
            &fin("licenciement"),
            t(7, 12),
            jour(12, 7),
        )
        .await,
    );
    // La démission n'est pas à l'initiative de l'employeur.
    ent.rh_terminer_contrat_a(
        c.etab,
        c.gest,
        SEC,
        k.id,
        &fin("demission"),
        t(7, 12),
        jour(12, 7),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn attestation_sst_signee_puis_recue_par_un_autre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    donner(&ent, c.etab, c.gest, &["rh.sst.gerer", "rh.rapports"]).await;
    donner(&ent, c.etab, c.valid, &["rh.rapports"]).await;
    let corps = SignerAttestationBody {
        annee: 2026,
        trimestre: 3,
        commentaire: None,
    };
    let en_cours = SignerAttestationBody {
        trimestre: 4,
        ..corps.clone()
    };
    en_conflit(
        ent.rh_signer_attestation_sst_a(c.etab, c.gest, SEC, &en_cours, t(7, 9))
            .await,
    );
    let id = ent
        .rh_signer_attestation_sst_a(c.etab, c.gest, SEC, &corps, t(7, 9))
        .await
        .unwrap();
    en_conflit(
        ent.rh_signer_attestation_sst_a(c.etab, c.gest, SEC, &corps, t(7, 9))
            .await,
    );
    en_conflit(
        ent.rh_recevoir_attestation_sst_a(c.etab, c.gest, SEC, id, t(7, 10))
            .await,
    );
    ent.rh_recevoir_attestation_sst_a(c.etab, c.valid, COMPTA, id, t(7, 10))
        .await
        .unwrap();
    let l = ent
        .rh_attestations_sst_a(c.etab, c.valid, COMPTA)
        .await
        .unwrap();
    assert!(l.iter().any(|x| x.id == id && x.recue_le.is_some()));
}

#[tokio::test]
async fn organisme_prepare_puis_valide_par_un_autre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let b = banc(&ent, &cast).await;
    let (etab, gest, valid) = (b.c.etab, b.c.gest, b.c.valid);
    donner(&ent, etab, gest, &["paie.payer"]).await;
    let annee = annee_neuve();
    bulletin(&ent, &b, annee, 1, true, b.moi, b.contrat_moi, 152_000).await;
    let (calcul, bulletin_id): (Uuid, Uuid) = sqlx::query_as(
        "SELECT c.id, b.id FROM ent_paie_calcul c JOIN ent_paie_bulletin b \
             ON b.etablissement_id = c.etablissement_id AND b.calcul_id = c.id \
          WHERE c.etablissement_id = $1 AND c.annee = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_paie_bulletin_ligne (id, etablissement_id, bulletin_id, ordre, rubrique, nature, base_centimes, \
            taux_sal_pm, taux_pat_pm, montant_sal_centimes, montant_pat_centimes) \
         VALUES ($1, $2, $3, 3, 'retraite_complementaire_t1', 'cotisation', 200000, 40100, 60100, 8020, 12020)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(bulletin_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    let vue = ent.paie_organismes_a(etab, gest, SEC).await.unwrap();
    let du = vue
        .a_payer
        .iter()
        .find(|x| x.calcul_id == calcul && x.famille == "retraite")
        .unwrap();
    assert_eq!(du.montant_centimes, 20_040);
    let corps = PreparerReglementBody {
        calcul_id: calcul,
        famille: "retraite".into(),
        mode: "prelevement".into(),
        echeance: jour(12, 15),
        beneficiaire: "Caisse de retraite".into(),
        reference: "DSN 01".into(),
        iban: None,
    };
    let r = ent
        .paie_organisme_preparer_a(etab, gest, SEC, &corps, t(8, 9))
        .await
        .unwrap();
    assert_eq!(r.montant_centimes, 20_040);
    en_conflit(
        ent.paie_organisme_preparer_a(etab, gest, SEC, &corps, t(8, 9))
            .await,
    );
    let mdp = MotDePasseBody {
        mot_de_passe: crate::seed::LABO_PASSWORD.into(),
    };
    en_conflit(
        ent.paie_organisme_valider_a(etab, gest, SEC, r.id, &mdp, t(8, 10))
            .await,
    );
    let v = ent
        .paie_organisme_valider_a(etab, valid, COMPTA, r.id, &mdp, t(8, 10))
        .await
        .unwrap();
    assert_eq!(v.etat, "valide");
    let apres = ent.paie_organismes_a(etab, gest, SEC).await.unwrap();
    assert!(!apres
        .a_payer
        .iter()
        .any(|x| x.calcul_id == calcul && x.famille == "retraite"));
}
