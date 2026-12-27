//! Assemblage à partir de dossiers fictifs : liste des manques, puis fichier complet.
use ent_dsn::assemblage::*;
use ent_dsn::*;
use ent_paie::types::{Bulletin, Cumuls, Ligne, Nature, Periode, Population};

fn d(a: i32, m: u8, j: u8) -> Date {
    Date::new(a, m, j).unwrap()
}

fn siret_fictif() -> String {
    for k in 0..1_000_000u32 {
        let t = format!("00000000{k:06}");
        if siret_valide(&t[..9], &t[9..]) && ent_dsn::controle::luhn_valide(&t[..9]) {
            return t;
        }
    }
    unreachable!()
}

fn nir_fictif() -> String {
    let n: u64 = 2_900_199_999_999;
    format!("{n}{:02}", 97 - n % 97)
}

fn ligne(ordre: u32, rubrique: &str, nature: Nature, sal: i64, pat: i64) -> Ligne {
    Ligne {
        ordre,
        rubrique: rubrique.into(),
        nature,
        base_centimes: 200_000,
        taux_sal_pm: (sal != 0).then_some(73_000),
        taux_pat_pm: (pat != 0).then_some(130_000),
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
            ligne(1, "salaire_base", Nature::Gain, 200_000, 0),
            ligne(
                2,
                "vieillesse_plafonnee",
                Nature::Cotisation,
                13_800,
                17_000,
            ),
            ligne(3, "assurance_chomage", Nature::Cotisation, 0, 8_000),
            ligne(
                4,
                "retraite_complementaire_t1",
                Nature::Cotisation,
                6_000,
                9_000,
            ),
            ligne(5, "reduction_generale", Nature::Reduction, 0, -5_000),
            ligne(
                6,
                "reduction_generale_retraite",
                Nature::Reduction,
                0,
                -1_000,
            ),
            ligne(7, "csg_deductible", Nature::Cotisation, 13_000, 0),
        ],
        brut_centimes: 200_000,
        non_soumis_centimes: 0,
        assiette_plafonnee_centimes: 200_000,
        total_cotisations_sal_centimes: 32_800,
        total_cotisations_pat_centimes: 28_000,
        csg_crds_assiette_centimes: 196_500,
        net_social_centimes: 167_200,
        net_imposable_centimes: 172_000,
        pas_base_centimes: 172_000,
        pas_taux_pm: 0,
        pas_centimes: 0,
        net_avant_pas_centimes: 167_200,
        net_a_payer_centimes: 167_200,
        cout_employeur_centimes: 228_000,
        heures_remunerees_centiemes: 15_167,
        references: vec![],
        cumuls: Cumuls::vides(2026),
        empreinte: "0".repeat(64),
    }
}

fn employeur() -> Employeur {
    Employeur {
        raison_sociale: "OGEC EXEMPLE".into(),
        siret: siret_fictif(),
        idcc: "3218".into(),
        voie: "1 RUE FICTIVE".into(),
        code_postal: "00000".into(),
        localite: "EXEMPLEVILLE".into(),
        contact_civilite: "01".into(),
        contact_nom: "GESTIONNAIRE".into(),
        contact_courriel: "paie@exemple.invalid".into(),
        code_apen: "8531Z".into(),
        organismes: [("urssaf", "URSSAF-FICTIF"), ("retraite", "RETR-FICTIF")]
            .into_iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        ..Default::default()
    }
}

fn salarie() -> Salarie {
    Salarie {
        qui: "Camille Exemple".into(),
        nom: "EXEMPLE".into(),
        prenoms: "CAMILLE".into(),
        nir: nir_fictif(),
        naissance: Some(d(1990, 1, 15)),
        lieu_naissance: "EXEMPLEVILLE".into(),
        voie: "2 RUE FICTIVE".into(),
        code_postal: "00000".into(),
        localite: "EXEMPLEVILLE".into(),
        contrat_numero: "C1".into(),
        contrat_type: "cdi".into(),
        contrat_debut: Some(d(2025, 9, 1)),
        heures_centiemes: 15_167,
        statut_conventionnel: "99".into(),
        statut_retraite: "04".into(),
        pcs: "431a".into(),
        libelle_emploi: "SURVEILLANT".into(),
        ..Default::default()
    }
}

fn cadrage() -> Cadrage {
    Cadrage {
        norme: Norme::P26V01,
        envoi: Envoi::Test,
        annee: 2026,
        mois: 11,
        ordre: 0,
        date_constitution: d(2026, 12, 3),
        version_logiciel: "1.0".into(),
    }
}

#[test]
fn les_manques_sont_tous_listes_avec_leur_ecran() {
    let mut s = salarie();
    s.naissance = None;
    s.pcs = String::new();
    let mut e = employeur();
    e.voie = String::new();
    e.organismes.remove("retraite");
    let m = assembler_mensuelle(&e, &cadrage(), &[(s, bulletin())]).unwrap_err();
    for attendu in [
        "date de naissance",
        "PCS",
        "numéro et voie",
        "retraite complémentaire",
    ] {
        assert!(
            m.iter().any(|x| x.quoi.contains(attendu)),
            "{attendu} : {m:?}"
        );
    }
    assert!(m.iter().all(|x| !x.ou.is_empty()));
}

#[test]
fn une_cotisation_sans_code_est_nommee() {
    let mut b = bulletin();
    b.lignes
        .push(ligne(8, "versement_mobilite", Nature::Cotisation, 0, 100));
    let m = assembler_mensuelle(&employeur(), &cadrage(), &[(salarie(), b)]).unwrap_err();
    assert_eq!(m.len(), 1);
    assert!(m[0].quoi.contains("versement_mobilite"));
}

#[test]
fn mois_complet_sans_anomalie_bloquante() {
    let decl = assembler_mensuelle(&employeur(), &cadrage(), &[(salarie(), bulletin())]).unwrap();
    let f = generer(&decl);
    assert_eq!(f.bloquantes(), 0, "{:?}", f.anomalies);
    assert!(f
        .anomalies
        .iter()
        .any(|a| a.code == "BORDEREAU_SANS_DETAIL"));
    assert!(
        f.texte.contains("S21.G00.81.001,'106'\n"),
        "réduction générale retraite"
    );
    // la cotisation chômage suit sa base 07
    let base = f.texte.find("S21.G00.78.001,'07'").unwrap();
    let cot = f.texte.find("S21.G00.81.001,'040'").unwrap();
    assert!(cot > base);
}

#[test]
fn signalement_d_arret() {
    let ev = Evenement::Arret {
        motif: "01".into(),
        dernier_jour_travaille: d(2026, 11, 9),
        fin_previsionnelle: Some(d(2026, 11, 20)),
        subrogation: false,
    };
    let s =
        assembler_signalement(&employeur(), &cadrage(), &salarie(), ev, d(2026, 11, 10)).unwrap();
    let f = generer_signalement(&s, d(2026, 11, 12));
    assert_eq!(f.bloquantes(), 0, "{:?}", f.anomalies);
}
