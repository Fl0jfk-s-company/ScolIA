//! Manques des fiches 51 et 52 (lettre C) : taxe d'apprentissage (remerciement, rappel), réglages et fermeture du CFA,
//! faits graves créés depuis un incident. Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::cfa_employeur::ReglageEmployeur;
use crate::postbac_pba12::NouveauVersement;
use crate::tests_paie_rh1::donner;
use chrono::{Datelike, Duration, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

#[tokio::test]
async fn taxe_remerciement_apres_reception_publipostage_et_rappel() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites"]).await;
    let c = 2100 - (Uuid::new_v4().as_u128() % 9) as i16;
    let _ = ent
        .taxe_habilitation_ouvrir(etab, dir, "direction", c)
        .await;
    let v = ent
        .taxe_versement_annoncer(
            etab,
            dir,
            "direction",
            &NouveauVersement {
                campagne: c,
                verseur_libelle: "Atelier Martin".into(),
                verseur_siret: None,
                unite_id: None,
                montant_centimes: 12_345,
                annonce_le: aujourdhui(),
                reference: Some(Uuid::new_v4().simple().to_string()[..8].to_string()),
            },
        )
        .await
        .unwrap();
    assert!(
        ent.taxe_remerciement_pdf(etab, dir, "direction", v)
            .await
            .is_err(),
        "versement pas encore reçu"
    );
    ent.taxe_versement_recevoir(etab, dir, "direction", v, aujourdhui(), 12_345)
        .await
        .unwrap();
    assert!(ent
        .taxe_remerciement_pdf(etab, dir, "direction", v)
        .await
        .unwrap()
        .starts_with(b"%PDF"));
    assert!(matches!(
        ent.taxe_remerciement_pdf(etab, cast.parent_lea.user_id, "parent", v)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let csv = ent
        .taxe_campagne_entreprises_csv(etab, dir, "direction", c, None)
        .await
        .unwrap();
    assert!(String::from_utf8(csv)
        .unwrap()
        .starts_with("campagne;raison_sociale;siret;adresse;lettre"));

    let le = NaiveDate::from_ymd_opt(i32::from(c), 3, 15).unwrap();
    ent.taxe_rappel_regler(etab, dir, "direction", c, le)
        .await
        .unwrap();
    assert!(
        ent.taxe_rappel_regler(etab, dir, "direction", c, le + Duration::days(400))
            .await
            .is_err(),
        "autre année"
    );
    assert_eq!(
        ent.taxe_rappel_passage(etab, le - Duration::days(1))
            .await
            .unwrap(),
        0
    );
    assert_eq!(ent.taxe_rappel_passage(etab, le).await.unwrap(), 1);
    assert_eq!(le.year(), i32::from(c));
}

#[tokio::test]
async fn cfa_reglage_employeur_et_fermeture_sans_contrat() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["apprentissage.contrats"]).await;
    let r = ReglageEmployeur {
        informer_titulaires: false,
        motif_exclusion: true,
        heures_distance: true,
    };
    ent.cfa_reglage_employeur_ecrire(etab, dir, "direction", r)
        .await
        .unwrap();
    assert_eq!(
        ent.cfa_reglage_employeur(etab, dir, "direction")
            .await
            .unwrap(),
        r
    );
    let du = aujourdhui() + Duration::days(4000);
    assert_eq!(
        ent.cfa_fermeture_signaler(etab, dir, "direction", du, du)
            .await
            .unwrap(),
        0
    );
    assert!(ent
        .cfa_fermeture_signaler(etab, dir, "direction", du, du - Duration::days(1))
        .await
        .is_err());
    assert!(matches!(
        ent.cfa_reglage_employeur(etab, cast.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .apprentissage_a_signer(etab, cast.parent_lea.user_id)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn fait_grave_note_depuis_un_incident_une_seule_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["prevention.gerer"]).await;
    let (type_id, incident) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_dis_categorie_fait (id, etablissement_id, code_scolia, libelle)
         VALUES ($1,$2,'violence_physique_eleve',$3)",
    )
    .bind(type_id)
    .bind(etab)
    .bind(format!("Violence {}", &type_id.simple().to_string()[..8]))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_dis_incident (id, etablissement_id, numero, survenu_le, lieu_type, faits_internes, declare_par_user_id)
         VALUES ($1,$2,'INC-2026-900001',now(),'cour','Coups',$3)",
    )
    .bind(incident)
    .bind(etab)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_dis_incident_categorie (etablissement_id, incident_id, categorie_id) VALUES ($1,$2,$3)")
        .bind(etab)
        .bind(incident)
        .bind(type_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let sources = ent
        .prev_faits_sources(etab, dir, "direction")
        .await
        .unwrap();
    assert!(sources
        .iter()
        .any(|s| s.source_id == incident && s.source_type == "incident"));
    ent.prev_noter_fait_depuis_source(
        etab,
        dir,
        "direction",
        "incident",
        incident,
        "violence_physique",
        "Coups dans la cour",
    )
    .await
    .unwrap();
    assert!(ent
        .prev_noter_fait_depuis_source(
            etab,
            dir,
            "direction",
            "incident",
            incident,
            "violence_physique",
            "Bis"
        )
        .await
        .is_err());
    assert!(!ent
        .prev_faits_sources(etab, dir, "direction")
        .await
        .unwrap()
        .iter()
        .any(|s| s.source_id == incident));
    ent.prev_type_incident_regler(etab, dir, "direction", type_id, false)
        .await
        .unwrap();
}
