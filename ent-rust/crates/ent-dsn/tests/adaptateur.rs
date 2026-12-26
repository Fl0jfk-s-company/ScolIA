use ent_dsn::adaptateur::*;
use ent_dsn::date::Date;
use ent_dsn::*;
use ent_paie::types::{Bulletin, Cumuls, Ligne, Nature, Periode, Population};
use std::collections::BTreeMap;

fn ligne(ordre: u32, rubrique: &str, nature: Nature, base: i64, sal: i64, pat: i64) -> Ligne {
    Ligne {
        ordre,
        rubrique: rubrique.into(),
        nature,
        base_centimes: base,
        taux_sal_pm: if sal != 0 { Some(73_000) } else { None },
        taux_pat_pm: if pat != 0 { Some(130_000) } else { None },
        montant_sal_centimes: sal,
        montant_pat_centimes: pat,
    }
}

fn bulletin() -> Bulletin {
    Bulletin {
        salarie: "s1".into(),
        periode: Periode {
            annee: 2026,
            mois: 11,
        },
        population: Population::NonCadre,
        lignes: vec![
            ligne(1, "salaire_base", Nature::Gain, 200_000, 200_000, 0),
            ligne(2, "maladie", Nature::Cotisation, 200_000, 0, 26_000),
            ligne(
                3,
                "vieillesse_plafonnee",
                Nature::Cotisation,
                200_000,
                13_800,
                17_000,
            ),
            ligne(
                4,
                "reduction_generale",
                Nature::Reduction,
                200_000,
                0,
                -9_000,
            ),
        ],
        brut_centimes: 200_000,
        non_soumis_centimes: 0,
        assiette_plafonnee_centimes: 200_000,
        total_cotisations_sal_centimes: 13_800,
        total_cotisations_pat_centimes: 34_000,
        csg_crds_assiette_centimes: 196_000,
        net_social_centimes: 170_000,
        net_imposable_centimes: 172_000,
        pas_base_centimes: 172_000,
        pas_taux_pm: 0,
        pas_centimes: 0,
        net_avant_pas_centimes: 165_000,
        net_a_payer_centimes: 165_000,
        cout_employeur_centimes: 234_000,
        heures_remunerees_centiemes: 15_167,
        references: vec![],
        cumuls: Cumuls::vides(2026),
        empreinte: "0".repeat(64),
    }
}

fn corr(r: &str, p: Part, code: &str, o: &str) -> Correspondance {
    Correspondance {
        rubrique: r.into(),
        part: p,
        code_cotisation: code.into(),
        organisme: o.into(),
        qualifiant_assiette: "920".into(),
    }
}

fn para() -> Vec<Correspondance> {
    vec![
        corr("maladie", Part::Patronale, "100", "URSSAF"),
        corr("vieillesse_plafonnee", Part::Salariale, "075", "URSSAF"),
        corr("vieillesse_plafonnee", Part::Patronale, "076", "URSSAF"),
        corr("reduction_generale", Part::Patronale, "668", "URSSAF"),
    ]
}

fn paiement() -> Date {
    Date::new(2026, 11, 30).unwrap()
}

#[test]
fn adaptation_nominale() {
    let e = adapter_bulletin(
        &bulletin(),
        "C1",
        2026,
        11,
        paiement(),
        &para(),
        &CodesBases::default(),
        "01",
    )
    .unwrap();
    assert_eq!(e.bases.len(), 3);
    assert_eq!(e.bases[1].montant_centimes, 200_000);
    // maladie patronale, vieillesse sal et pat, réduction : 4 cotisations ; la part salariale nulle de la maladie n'a pas de correspondance
    assert_eq!(e.cotisations.len(), 4);
    let r = e.cotisations.iter().find(|c| c.code == "668").unwrap();
    assert_eq!(r.montant_centimes, -9_000);
    let v = e.cotisations.iter().find(|c| c.code == "075").unwrap();
    assert_eq!((v.montant_centimes, v.taux_centiemes), (13_800, Some(730)));
    assert_eq!(e.versement.net_verse_centimes, 165_000);
    assert_eq!(e.versement.net_fiscal_centimes, 172_000);
    assert_eq!(
        e.versement.pas,
        Some(Pas {
            taux_centiemes: 0,
            type_taux: "01".into(),
            montant_centimes: 0,
        })
    );
    assert_eq!(e.versement.remunerations.len(), 2);
    assert_eq!(e.versement.remunerations[1].montant_centimes, 15_167);
}

#[test]
fn le_prelevement_a_la_source_du_bulletin_est_declare() {
    let mut b = bulletin();
    b.pas_taux_pm = 75_000;
    b.pas_centimes = 12_900;
    b.net_a_payer_centimes = 152_100;
    let e = adapter_bulletin(
        &b,
        "C1",
        2026,
        11,
        paiement(),
        &para(),
        &CodesBases::default(),
        "01",
    )
    .unwrap();
    let pas = e.versement.pas.unwrap();
    assert_eq!((pas.taux_centiemes, pas.montant_centimes), (750, 12_900));
}

#[test]
fn rubrique_non_parametree_echoue_en_les_listant_toutes() {
    let mut p = para();
    p.retain(|c| c.rubrique != "maladie" && c.rubrique != "reduction_generale");
    let r = adapter_bulletin(
        &bulletin(),
        "C1",
        2026,
        11,
        paiement(),
        &p,
        &CodesBases::default(),
        "01",
    );
    assert_eq!(
        r,
        Err(ErreurAdaptation::RubriquesNonParametrees(vec![
            "maladie".into(),
            "reduction_generale".into()
        ]))
    );
}

#[test]
fn mois_incoherent() {
    let r = adapter_bulletin(
        &bulletin(),
        "C1",
        2026,
        10,
        paiement(),
        &para(),
        &CodesBases::default(),
        "01",
    );
    assert_eq!(r, Err(ErreurAdaptation::MoisIncoherent));
}

#[test]
fn bout_en_bout_du_bulletin_au_fichier_sans_anomalie() {
    let e = adapter_bulletin(
        &bulletin(),
        "C1",
        2026,
        11,
        paiement(),
        &para(),
        &CodesBases::default(),
        "01",
    )
    .unwrap();
    let nir = {
        let corps = "2900476001001";
        let n: u64 = corps.parse().unwrap();
        format!("{corps}{:02}", 97 - n % 97)
    };
    let siren = (0..10)
        .map(|c| format!("55210055{c}"))
        .find(|s| ent_dsn::controle::luhn_valide(s))
        .unwrap();
    let nic = (0..100000u32)
        .map(|k| format!("{k:05}"))
        .find(|n| ent_dsn::controle::luhn_valide(&format!("{siren}{n}")))
        .unwrap();
    let adresse = Adresse {
        voie: "1 RUE X".into(),
        code_postal: "76000".into(),
        localite: "ROUEN".into(),
    };
    let individu = Individu {
        nir,
        nom: "DUPONT".into(),
        prenoms: "ANNE".into(),
        sexe: Sexe::Femme,
        naissance: Date::new(1990, 4, 12).unwrap(),
        lieu_naissance: "ROUEN".into(),
        adresse: None,
        contrats: vec![Contrat {
            numero: "C1".into(),
            debut: Date::new(2025, 9, 1).unwrap(),
            fin_previsionnelle: None,
            nature: "01".into(),
            statut_conventionnel: "99".into(),
            statut_categoriel_retraite: "04".into(),
            pcs: "431a".into(),
            libelle_emploi: "SURVEILLANT".into(),
            unite_quotite: "10".into(),
            quotite_reference_centiemes: 3500,
            quotite_contrat_centiemes: 3500,
            modalite_temps: "10".into(),
            convention_collective: "3218".into(),
            regime_maladie: "200".into(),
            regime_vieillesse: "200".into(),
        }],
        bases: e.bases,
        cotisations: e.cotisations,
        versements: vec![e.versement],
    };
    let individus = vec![individu];
    let organismes = agreger_organismes(&individus, 2026, 11, &BTreeMap::new(), &para());
    assert_eq!(organismes.len(), 1);
    assert_eq!(
        organismes[0].versement_centimes,
        26_000 + 13_800 + 17_000 - 9_000
    );
    let d = Declaration {
        logiciel: Logiciel {
            nom: "SCOLIA".into(),
            editeur: "SCOLIA".into(),
            version: "1".into(),
        },
        norme: Norme::P26V01,
        envoi: Envoi::Test,
        emetteur: Emetteur {
            siren: siren.clone(),
            nic: nic.clone(),
            raison_sociale: "OGEC".into(),
            adresse: adresse.clone(),
            contact_civilite: "01".into(),
            contact_nom: "PAIE".into(),
            contact_courriel: "paie@exemple.invalid".into(),
        },
        type_declaration: TypeDeclaration::Normale,
        ordre: 0,
        annee: 2026,
        mois: 11,
        date_constitution: Date::new(2026, 12, 3).unwrap(),
        champ_declaration: "01".into(),
        etablissement: Etablissement {
            siren,
            nic_siege: nic.clone(),
            nic,
            code_activite: "8520Z".into(),
            adresse,
        },
        organismes,
        individus,
    };
    let f = generer(&d);
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
}
