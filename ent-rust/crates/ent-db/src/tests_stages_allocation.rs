//! Allocation de PFMP (socle 39, lot ST6) : les cas de calcul (purs), puis le parcours complet en base, de
//! l'attestation signée au versement, avec les refus de droit.

use super::*;
use crate::documents::*;
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::documents_signature::HorodatageAucun;
use crate::documents_signature_signer::ContexteSignature;
use crate::ref_commun::Acteur;
use crate::tests_stages_st1b::*;
use base64::Engine;
use domain_eleve::stage_allocation::*;
use ent_types::stages_allocation::*;
use ent_types::stages_attestation::*;
use uuid::Uuid;

// ───────────────────────── Calcul pur ─────────────────────────

fn calcul(
    jours: u32,
    sans_droit: u32,
    forfait: u32,
    plafond: Option<u32>,
    deja: u32,
) -> (u32, u32, bool) {
    let r = calculer_allocation(EntreeAllocation {
        jours_attestes: jours,
        jours_non_ouvrant: sans_droit,
        forfait_centimes: forfait,
        plafond_centimes: plafond,
        deja_retenu_centimes: deja,
    });
    (r.jours_payes, r.montant_centimes, r.ecrete)
}

fn ligne(niveau: &str, annee: i32, version: u32, forfait: u32, plafond: u32) -> LigneBareme {
    LigneBareme {
        niveau: niveau.into(),
        annee_entree: annee,
        version,
        forfait_centimes: forfait,
        plafond_centimes: Some(plafond),
        source: "essai".into(),
    }
}

fn terminale() -> Vec<LigneBareme> {
    vec![
        ligne("bac_tle", 2024, 0, 2000, 120_000),
        ligne("bac_tle", 2025, 0, 2000, 100_000),
        ligne("bac_tle", 2026, 0, 2000, 80_000),
    ]
}

/// Les cas de calcul exigés : forfaits, plafonds, absences, rattrapage, barème.
#[test]
fn allocation_vingt_cas_de_calcul() {
    // 1 à 4 : forfait par jour et par niveau.
    assert_eq!(
        calcul(15, 0, 1000, Some(35_000), 0),
        (15, 15_000, false),
        "CAP 1re année"
    );
    assert_eq!(
        calcul(20, 0, 1500, Some(52_500), 0),
        (20, 30_000, false),
        "CAP 2e année"
    );
    assert_eq!(
        calcul(10, 0, 1000, Some(30_000), 0),
        (10, 10_000, false),
        "seconde"
    );
    assert_eq!(
        calcul(30, 0, 2000, Some(80_000), 0),
        (30, 60_000, false),
        "terminale"
    );
    // 5 : plafond atteint exactement, sans écrêtement.
    assert_eq!(calcul(35, 0, 1000, Some(35_000), 0), (35, 35_000, false));
    // 6 : un jour de plus que le plafond.
    assert_eq!(calcul(36, 0, 1000, Some(35_000), 0), (36, 35_000, true));
    // 7 : deuxième période de l'année, plafond en partie consommé.
    assert_eq!(
        calcul(25, 0, 1500, Some(60_000), 30_000),
        (25, 30_000, true)
    );
    // 8 : plafond déjà épuisé.
    assert_eq!(calcul(5, 0, 2000, Some(80_000), 80_000), (5, 0, true));
    // 9 : déjà retenu au-delà du plafond (barème abaissé) : jamais négatif.
    assert_eq!(calcul(5, 0, 2000, Some(80_000), 90_000), (5, 0, true));
    // 10 : plafond non renseigné : aucun écrêtement.
    assert_eq!(calcul(80, 0, 1500, None, 500_000), (80, 120_000, false));
    // 11 : aucun jour attesté.
    assert_eq!(calcul(0, 0, 2000, Some(80_000), 0), (0, 0, false));
    // 12 : semaine « poursuite d'études » non payée.
    assert_eq!(calcul(25, 5, 2000, Some(80_000), 0), (20, 40_000, false));
    // 13 : tous les jours sans droit.
    assert_eq!(calcul(5, 5, 2000, Some(80_000), 0), (0, 0, false));

    // 14 : une absence n'est jamais payée.
    let prevus: Vec<_> = (8..=12).map(|j| d(2026, 6, j)).collect();
    assert_eq!(jours_attestes(&prevus, &[d(2026, 6, 9)]), 4);
    // 15 : une absence un jour non prévu ne retire rien, un jour répété ne compte qu'une fois.
    let mut doubles = prevus.clone();
    doubles.push(d(2026, 6, 8));
    assert_eq!(jours_attestes(&doubles, &[d(2026, 6, 14)]), 5);
    // 16 : absent toute la période : rien.
    assert_eq!(jours_attestes(&prevus, &prevus), 0);
    let j = jours_attestes(&prevus, &[d(2026, 6, 9), d(2026, 6, 10)]);
    assert_eq!(calcul(j, 0, 2000, Some(80_000), 0), (3, 6_000, false));

    // 17 : rattrapage : la décision de l'année d'origine garde son tarif et son plafond.
    let t = terminale();
    let origine = choisir_bareme(&t, "bac_tle", 2024).expect("2024");
    assert_eq!(origine.plafond_centimes, Some(120_000));
    assert_eq!(
        calcul(
            10,
            0,
            origine.forfait_centimes,
            origine.plafond_centimes,
            110_000
        ),
        (10, 10_000, true)
    );
    assert_eq!(annee_scolaire_de(d(2025, 10, 3)), 2025);
    assert_eq!(annee_scolaire_de(d(2025, 8, 31)), 2024);
    // 18 : le plafond suit l'année d'entrée en terminale.
    assert_eq!(
        choisir_bareme(&t, "bac_tle", 2025)
            .unwrap()
            .plafond_centimes,
        Some(100_000)
    );
    assert_eq!(
        choisir_bareme(&t, "bac_tle", 2026)
            .unwrap()
            .plafond_centimes,
        Some(80_000)
    );
    // 19 : une année postérieure reprend la dernière ligne, une année antérieure n'en a aucune.
    assert_eq!(
        choisir_bareme(&t, "bac_tle", 2030)
            .unwrap()
            .plafond_centimes,
        Some(80_000)
    );
    assert!(choisir_bareme(&t, "bac_tle", 2023).is_none());
    assert!(choisir_bareme(&t, "bac_2de", 2026).is_none());
    // 20 : la version de l'établissement prime sur la référence, la plus récente d'abord.
    let mut v = terminale();
    v.push(ligne("bac_tle", 2026, 1, 2100, 85_000));
    v.push(ligne("bac_tle", 2026, 2, 2200, 90_000));
    let b = choisir_bareme(&v, "bac_tle", 2026).unwrap();
    assert_eq!((b.version, b.forfait_centimes), (2, 2200));
    // 21 : échéance de deux mois, fin de mois comprise.
    assert_eq!(echeance_allocation(d(2026, 6, 26)), d(2026, 8, 26));
    assert_eq!(echeance_allocation(d(2026, 12, 31)), d(2027, 2, 28));
    // 22 : prescription quadriennale.
    assert!(!prescrite(d(2026, 6, 26), d(2030, 12, 31)));
    assert!(prescrite(d(2026, 6, 26), d(2031, 1, 1)));
}

#[test]
fn allocation_beneficiaire() {
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let base = SituationBeneficiaire {
        majeur: Some(false),
        autorisation: false,
        titulaires: vec![a],
        titulaire_choisi: None,
        cas_particulier: false,
    };
    assert_eq!(beneficiaire(&base), Beneficiaire::Titulaire(a));
    let majeur = SituationBeneficiaire {
        majeur: Some(true),
        ..base.clone()
    };
    assert_eq!(beneficiaire(&majeur), Beneficiaire::Eleve);
    let autorise = SituationBeneficiaire {
        autorisation: true,
        ..base.clone()
    };
    assert_eq!(beneficiaire(&autorise), Beneficiaire::Eleve);
    let inconnu = SituationBeneficiaire {
        majeur: None,
        ..base.clone()
    };
    assert_eq!(beneficiaire(&inconnu), Beneficiaire::ATraiter);
    let cas = SituationBeneficiaire {
        cas_particulier: true,
        majeur: Some(true),
        ..base.clone()
    };
    assert_eq!(beneficiaire(&cas), Beneficiaire::ATraiter);
    let seul = SituationBeneficiaire {
        titulaires: vec![],
        ..base.clone()
    };
    assert_eq!(beneficiaire(&seul), Beneficiaire::ATraiter);
    let deux = SituationBeneficiaire {
        titulaires: vec![a, b],
        ..base.clone()
    };
    assert_eq!(beneficiaire(&deux), Beneficiaire::TitulaireAChoisir);
    let choisi = SituationBeneficiaire {
        titulaire_choisi: Some(b),
        ..deux
    };
    assert_eq!(beneficiaire(&choisi), Beneficiaire::Titulaire(b));
}

// ───────────────────────── En base ─────────────────────────

struct Cachet;

impl CachetEtablissement for Cachet {
    fn sceller(&self, _: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test".into(),
        })
    }
}

fn moteur() -> Moteur<'static> {
    Moteur {
        rendu: &RenduPdfDocuments,
        cachet: &Cachet,
        url_verification: "http://labo.test/verifier",
    }
}

#[tokio::test]
async fn allocation_de_l_attestation_au_versement() {
    let Some((mut ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    ent.install_mail_dry_run();
    let etab = cast.etablissement_id;
    let acteur = |user_id: Uuid, role: &'static str| Acteur {
        etablissement_id: etab,
        user_id,
        role,
    };
    let adm = acteur(cast.administratif.user_id, "administratif");
    let dir = acteur(cast.direction.user_id, "direction");
    let ges = acteur(cast.compta.user_id, "compta");
    let prof = acteur(cast.prof.user_id, "prof");
    let parent = acteur(cast.parent_lea.user_id, "parent");
    let dec = decor(&ent, &cast, &pool, true).await;
    let s = ent
        .creer_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            corps_creation(&cast, &dec),
        )
        .await
        .unwrap();
    let stage = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm.user_id,
            "administratif",
            s.id,
            corps_fiche(1, &dec),
        )
        .await
        .unwrap()
        .id;
    sqlx::query("UPDATE ent_stage SET etat = 'termine', dispositif_code = 'pfmp' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(stage)
        .execute(&pool)
        .await
        .unwrap();

    // Un rôle sans droit ne lit ni ne prépare : professeur et secrétariat.
    for refuse in [&prof, &adm] {
        assert!(matches!(
            ent.tableau_allocation_for_actor(refuse, Some(2098)).await,
            Err(EntDbError::Forbidden)
        ));
    }
    let attribution = AttributionBody {
        eleve_id: cast.eleve_lea_id,
        annee_debut: 2098,
        niveau: "bac_2de".into(),
        annee_entree: 2098,
        cas_particulier: None,
    };
    assert!(matches!(
        ent.preparer_attribution_allocation_for_actor(&prof, attribution.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let id = ent
        .preparer_attribution_allocation_for_actor(&ges, attribution)
        .await
        .unwrap();
    let calcul = CalculAllocationBody {
        attribution_id: id,
        jours_non_ouvrant: 0,
    };
    // Sans attestation signée, aucun calcul.
    assert!(ent
        .calculer_allocation_for_actor(&ges, stage, calcul.clone())
        .await
        .is_err());

    ent.preparer_attestation_stage_for_actor(
        &adm,
        stage,
        PreparerAttestationBody {
            jours_absents: Some(vec![d(2098, 12, 9)]),
            activites: None,
            motif_correction: None,
        },
        &moteur(),
        "http://labo.test",
    )
    .await
    .unwrap();
    let pdf = ent
        .pdf_attestation_stage_for_actor(&adm, stage)
        .await
        .unwrap();
    let ctx = ContexteSignature {
        moteur: moteur(),
        horodatage: &HorodatageAucun,
    };
    ent.papier_attestation_stage_for_actor(
        &dir,
        stage,
        PapierAttestationBody {
            fichier_base64: base64::engine::general_purpose::STANDARD.encode(pdf),
        },
        &ctx,
    )
    .await
    .unwrap();

    // CAP en trois ans : la 2e et la 3e année partagent un plafond de 525 €. Il reste 15 € sur les 60 € calculés.
    ent.activer_dispositif_stage_for_actor(
        etab,
        dir.user_id,
        "direction",
        "stage_individuel",
        true,
    )
    .await
    .unwrap();
    let mut avant = corps_creation(&cast, &dec);
    avant.periode_id = None;
    avant.dispositif_code = Some("stage_individuel".into());
    avant.du = Some(d(2098, 3, 2));
    avant.au = Some(d(2098, 3, 6));
    let avant = ent
        .creer_dossier_stage_for_actor(etab, adm.user_id, "administratif", avant)
        .await
        .unwrap()
        .id;
    let deuxieme = ent
        .preparer_attribution_allocation_for_actor(
            &ges,
            AttributionBody {
                eleve_id: cast.eleve_lea_id,
                annee_debut: 2097,
                niveau: "cap3_2".into(),
                annee_entree: 2097,
                cas_particulier: None,
            },
        )
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_stage_allocation (id, etablissement_id, stage_id, attribution_id, attestation_id, jours_attestes,
                jours_payes, forfait_centimes, montant_centimes, beneficiaire_type, etat, echeance, calcule_par)
         SELECT gen_random_uuid(), $1, $2, $3, a.id, 34, 34, 1500, 51000, 'titulaire', 'controlee', '2098-05-06', $4
           FROM ent_stage_attestation a WHERE a.etablissement_id = $1 AND a.stage_id = $5 AND a.etat = 'signee'",
    )
    .bind(etab)
    .bind(avant)
    .bind(deuxieme)
    .bind(ges.user_id)
    .bind(stage)
    .execute(&pool)
    .await
    .unwrap();
    let niveau = |code: &str| AttributionBody {
        eleve_id: cast.eleve_lea_id,
        annee_debut: 2098,
        niveau: code.into(),
        annee_entree: 2098,
        cas_particulier: None,
    };
    for (code, attendu) in [("cap3_3", 1_500), ("cap_2", 6_000), ("bac_2de", 4_000)] {
        ent.preparer_attribution_allocation_for_actor(&ges, niveau(code))
            .await
            .unwrap();
        ent.calculer_allocation_for_actor(&ges, stage, calcul.clone())
            .await
            .unwrap();
        let t = ent
            .tableau_allocation_for_actor(&ges, Some(2098))
            .await
            .unwrap();
        let l = t.lignes.iter().find(|x| x.stage_id == stage).unwrap();
        assert_eq!(l.montant_centimes, Some(attendu), "{code}");
    }
    // La référence couvre chaque niveau proposé à l'écran, et aucun plafond ne manque.
    let b = ent.baremes_allocation_for_actor(&ges).await.unwrap();
    assert!(
        b.iter()
            .all(|x| x.version > 0 || x.plafond_centimes.is_some()),
        "{b:?}"
    );
    for (code, _) in NIVEAUX_ALLOCATION {
        assert!(b.iter().any(|x| x.niveau == code), "{code}");
    }
    assert!(b.iter().all(|x| x.libelle != "Niveau inconnu"));

    // Quatre jours à 10 € : l'absence n'est pas payée.
    ent.calculer_allocation_for_actor(&ges, stage, calcul.clone())
        .await
        .unwrap();
    let t = ent
        .tableau_allocation_for_actor(&ges, Some(2098))
        .await
        .unwrap();
    let l = t.lignes.iter().find(|x| x.stage_id == stage).unwrap();
    assert_eq!(
        (
            l.etat.as_str(),
            l.jours_payes,
            l.montant_centimes,
            l.beneficiaire_type.as_deref()
        ),
        ("calculee", Some(4), Some(4_000), Some("titulaire"))
    );
    assert_eq!(l.echeance, Some(d(2099, 2, 12)));

    // La décision est au chef d'établissement seul, et le contrôle l'attend.
    assert!(ent
        .controler_allocation_for_actor(&ges, stage)
        .await
        .is_err());
    assert!(matches!(
        ent.valider_attribution_allocation_for_actor(&ges, id).await,
        Err(EntDbError::Forbidden)
    ));
    ent.valider_attribution_allocation_for_actor(&dir, id)
        .await
        .unwrap();

    // Le responsable autorise : l'élève mineur devient bénéficiaire.
    ent.autoriser_mon_allocation_for_actor(&parent, id)
        .await
        .unwrap();
    assert!(ent
        .autoriser_mon_allocation_for_actor(&parent, id)
        .await
        .is_err());
    // Pièces manquantes : pas de contrôle.
    assert!(ent
        .controler_allocation_for_actor(&ges, stage)
        .await
        .is_err());
    for type_piece in ["identite", "rib"] {
        ent.ajouter_piece_allocation_for_actor(
            &ges,
            id,
            PieceAllocationBody {
                type_piece: type_piece.into(),
                recue_le: chrono::NaiveDate::from_ymd_opt(2026, 1, 5).unwrap(),
                reference: None,
            },
        )
        .await
        .unwrap();
    }
    ent.controler_allocation_for_actor(&ges, stage)
        .await
        .unwrap();
    let csv = ent
        .exporter_allocation_for_actor(&ges, Some(2098))
        .await
        .unwrap();
    let csv = String::from_utf8(csv).unwrap();
    assert!(
        csv.contains("40,00") && !csv.to_lowercase().contains("iban"),
        "{csv}"
    );

    // Versement seulement après le report.
    let le = chrono::NaiveDate::from_ymd_opt(2026, 1, 6).unwrap();
    assert!(ent
        .constater_versement_allocation_for_actor(&ges, stage, le)
        .await
        .is_err());
    ent.reporter_allocation_for_actor(
        &ges,
        stage,
        ReportAllocationBody {
            montant_aplypro_centimes: Some(3_000),
        },
    )
    .await
    .unwrap();
    // Un état reporté ne se recalcule plus et la décision ne se retire plus.
    assert!(ent
        .calculer_allocation_for_actor(&ges, stage, calcul)
        .await
        .is_err());
    assert!(ent
        .retirer_attribution_allocation_for_actor(&dir, id, "erreur")
        .await
        .is_err());
    ent.constater_versement_allocation_for_actor(&ges, stage, le)
        .await
        .unwrap();
    let dossier = ent.dossier_allocation_for_actor(&ges, id).await.unwrap();
    assert!(dossier.periodes[0]
        .signaux
        .iter()
        .any(|x| x == "ecart_aplypro"));
    assert_eq!(dossier.periodes[0].etat, "versement_constate");

    // La famille voit l'état, sans droit sur le tableau.
    let vu = ent.mes_allocations_for_actor(&parent).await.unwrap();
    let p = vu.periodes.iter().find(|x| x.stage_id == stage).unwrap();
    assert_eq!(
        (p.etat.as_str(), p.montant_centimes),
        ("versement_constate", Some(4_000))
    );
    assert!(matches!(
        ent.tableau_allocation_for_actor(&parent, None).await,
        Err(EntDbError::Forbidden)
    ));
}
