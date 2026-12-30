//! Contrôles avant validation (RHP-286), erreurs d'entrée, paramètres absents, cumuls, ligne à ligne d'un cas vérifié à la main.

use ent_paie::*;

include!("reference/cas_generes.rs");

fn p() -> Periode {
    Periode {
        annee: 2026,
        mois: 3,
    }
}

fn calc(e: &Entrees) -> Bulletin {
    calculer(e, &referentiel(30), &Cumuls::vides(2026)).unwrap()
}

#[test]
fn cas_a_la_main_au_smic() {
    // 151,67 h × 12,02 € = 1 823,04 € : le salaire d'un temps plein au SMIC.
    let b = calc(&Entrees::simple("s", p(), Population::NonCadre, 182_304));
    let ligne = |c: &str| b.lignes.iter().find(|l| l.rubrique == c).unwrap();
    assert_eq!(b.brut_centimes, 182_304);
    // 1 823,04 × 6,90 % = 125,79 (125,7898) ; × 8,55 % = 155,87 (155,8699)
    assert_eq!(ligne("vieillesse_plafonnee").montant_sal_centimes, 12_579);
    assert_eq!(ligne("vieillesse_plafonnee").montant_pat_centimes, 15_587);
    // CSG : assiette 98,25 % du brut = 1 791,14 € (1 791,1368) ; déductible 6,8 % = 121,80 ; non déductible 2,4 % ; CRDS 0,5 %
    assert_eq!(ligne("csg_deductible").base_centimes, 179_114);
    assert_eq!(ligne("csg_deductible").montant_sal_centimes, 12_180);
    assert_eq!(ligne("csg_non_deductible").montant_sal_centimes, 4_299);
    assert_eq!(ligne("crds").montant_sal_centimes, 896);
    // Au SMIC le coefficient de la réduction générale est à son maximum : 0,02 + 0,3781 = 0,3981.
    assert_eq!(ligne("reduction_generale").taux_pat_pm, Some(398_100));
    // Sous 1 620 € de base imposable : taux neutre nul.
    assert_eq!(b.pas_centimes, 0);
    assert_eq!(b.net_a_payer_centimes, b.net_social_centimes);
}

#[test]
fn entrees_invalides_refusees() {
    let base = || Entrees::simple("s", p(), Population::NonCadre, 200_000);
    let mut e = base();
    e.salarie = String::new();
    assert!(matches!(valider(&e), Err(ErreurCalcul::EntreeInvalide(_))));
    let mut e = base();
    e.periode.mois = 13;
    assert!(valider(&e).is_err());
    let mut e = base();
    e.contrat_heures_centiemes = 0;
    assert!(valider(&e).is_err());
    let mut e = base();
    e.salaire_base_centimes = -1;
    assert!(valider(&e).is_err());
    let mut e = base();
    e.prorata_presence_pm = 0;
    assert!(valider(&e).is_err());
    let mut e = base();
    e.absences.push(Absence {
        nature: NatureAbsence::Arret,
        heures_centiemes: 20_000,
    });
    assert!(
        valider(&e).is_ok(),
        "un mois entier de plus de 151,67 h reste valide"
    );
    let mut e = base();
    e.primes.push(Prime {
        code: "PRIME".to_string(),
        montant_centimes: 1,
        soumise: true,
    });
    assert!(valider(&e).is_err(), "code de prime invalide");
    let mut e = base();
    for _ in 0..2 {
        e.primes.push(Prime {
            code: "prime_a".to_string(),
            montant_centimes: 1,
            soumise: true,
        });
    }
    assert!(valider(&e).is_err(), "prime en double");
    let mut e = base();
    e.taux_pas_pm = Some(600_000);
    assert!(valider(&e).is_err());
    assert!(valider(&base()).is_ok());
}

#[test]
fn parametres_absents_tous_recenses() {
    let e = Entrees::simple("s", p(), Population::Cadre, 500_000);
    let mut r = referentiel(30);
    // Un référentiel vide : le calcul échoue en listant TOUT ce qui manque, pas seulement la première valeur.
    let erreur = calculer(&e, &Referentiel::new(), &Cumuls::vides(2026)).unwrap_err();
    match &erreur {
        ErreurCalcul::ParametresAbsents(v) => {
            assert!(v.len() > 20, "{} paramètres recensés", v.len());
            assert!(v.contains(&("smic_horaire".to_string(), String::new())));
            assert!(v.windows(2).all(|w| w[0] < w[1]), "triés, sans doublon");
        }
        autre => panic!("{autre:?}"),
    }
    assert!(erreur.to_string().contains("smic_horaire"));
    // Une seule valeur retirée : seule celle-là est signalée.
    r.retirer("taux_apec_pat", "");
    assert_eq!(
        parametres_manquants(&e, &r),
        vec![("taux_apec_pat".to_string(), String::new())]
    );
    assert!(parametres_manquants(&e, &referentiel(30)).is_empty());
}

#[test]
fn cumuls_d_une_autre_annee_refuses_et_cumul_sur_deux_mois() {
    let e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    assert_eq!(
        calculer(&e, &referentiel(30), &Cumuls::vides(2025)).unwrap_err(),
        ErreurCalcul::CumulsAutreAnnee {
            attendu: 2026,
            recu: 2025
        }
    );
    let r = referentiel(30);
    let b1 = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
    let b2 = calculer(&e, &r, &b1.cumuls).unwrap();
    assert_eq!(b2.cumuls.get("brut"), 2 * b1.brut_centimes);
    assert_eq!(b2.cumuls.get("pas"), 2 * b1.pas_centimes);
    assert_eq!(
        b2.cumuls.get("base_plafonnee"),
        2 * b1.assiette_plafonnee_centimes
    );
    // Le calcul du mois ne dépend pas des cumuls (hors plafond d'exonération des heures supplémentaires).
    assert_eq!(b1.net_a_payer_centimes, b2.net_a_payer_centimes);
}

#[test]
fn determinisme_et_independance_de_l_ordre_des_variables() {
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    e.primes = vec![
        Prime {
            code: "prime_b".to_string(),
            montant_centimes: 5_000,
            soumise: true,
        },
        Prime {
            code: "prime_a".to_string(),
            montant_centimes: 7_000,
            soumise: true,
        },
    ];
    let mut f = e.clone();
    f.primes.reverse();
    let r = referentiel(30);
    let a = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
    let b = calculer(&f, &r, &Cumuls::vides(2026)).unwrap();
    assert_eq!(a.empreinte, b.empreinte);
    assert_eq!(a, calculer(&e, &r, &Cumuls::vides(2026)).unwrap());
    assert_eq!(a.empreinte.len(), 64);
}

fn ctx() -> ContexteControle {
    ContexteControle::default()
}

fn codes(a: &[Anomalie]) -> Vec<&'static str> {
    a.iter().map(|x| x.code).collect()
}

#[test]
fn controles_nominal_sans_anomalie() {
    let e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    let r = referentiel(30);
    let b = calc(&e);
    let a = controler(&e, &b, &r, &ctx());
    assert!(a.is_empty(), "{a:?}");
    assert!(!bloque(&a));
}

#[test]
fn controles_bloquants() {
    let r = referentiel(30);
    // Net négatif (saisies supérieures au net).
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 182_304);
    e.saisies_centimes = 300_000;
    let b = calc(&e);
    let a = controler(&e, &b, &r, &ctx());
    assert!(codes(&a).contains(&"net_negatif") && bloque(&a));
    // Sous le SMIC horaire.
    let e = Entrees::simple("s", p(), Population::NonCadre, 150_000);
    let a = controler(&e, &calc(&e), &r, &ctx());
    assert!(codes(&a).contains(&"sous_smic"));
    // Sous le minimum de la classification (le même salaire passe pour une classification plus basse).
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 190_000);
    e.classification = Some("b2".to_string());
    let a = controler(&e, &calc(&e), &r, &ctx());
    assert!(codes(&a).contains(&"sous_minimum_conventionnel"));
    e.classification = Some("a1".to_string());
    assert!(!codes(&controler(&e, &calc(&e), &r, &ctx())).contains(&"sous_minimum_conventionnel"));
    // Temps partiel : le minimum s'apprécie à temps plein équivalent.
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 105_000);
    e.contrat_heures_centiemes = 7_584;
    e.classification = Some("a1".to_string());
    assert!(!codes(&controler(&e, &calc(&e), &r, &ctx())).contains(&"sous_minimum_conventionnel"));
    // Classification inconnue : avertissement, pas blocage.
    e.classification = Some("zz".to_string());
    let a = controler(&e, &calc(&e), &r, &ctx());
    assert!(codes(&a).contains(&"minimum_conventionnel_absent") && !bloque(&a));
    // Couvert sans cotisation : l'absence de ligne bloque (ici, un salarié « couvert » dont la ligne a été retirée).
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    e.couvert_prevoyance = true;
    e.couvert_mutuelle = true;
    let mut b = calc(&e);
    assert!(controler(&e, &b, &r, &ctx()).is_empty());
    b.lignes
        .retain(|l| l.rubrique != "prevoyance" && l.rubrique != "mutuelle");
    let a = controler(&e, &b, &r, &ctx());
    assert!(codes(&a).contains(&"prevoyance_absente") && codes(&a).contains(&"mutuelle_absente"));
    // Contexte : sorti, double paie.
    let e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    let b = calc(&e);
    let a = controler(
        &e,
        &b,
        &r,
        &ContexteControle {
            sorti_avant_periode: true,
            deja_calcule: true,
            ..ctx()
        },
    );
    assert!(codes(&a).contains(&"salarie_sorti_paye") && codes(&a).contains(&"double_paie"));
    // Cumul incohérent.
    let mut b = calc(&e);
    b.cumuls.valeurs.insert("brut".to_string(), 1);
    assert!(codes(&controler(&e, &b, &r, &ctx())).contains(&"cumul_incoherent"));
}

#[test]
fn controles_avertissements() {
    let r = referentiel(30);
    let e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    let b = calc(&e);
    // Variation du net : au-delà du seuil sans explication.
    let c = ContexteControle {
        net_precedent_centimes: Some(b.net_a_payer_centimes / 2),
        seuil_variation_pm: 200_000,
        ..ctx()
    };
    let a = controler(&e, &b, &r, &c);
    assert_eq!(codes(&a), vec!["variation_du_net"]);
    assert!(!bloque(&a));
    let c = ContexteControle {
        variation_expliquee: true,
        ..c
    };
    assert!(controler(&e, &b, &r, &c).is_empty());
    // Taux de prélèvement à la source absent depuis plus de 2 mois.
    let c = ContexteControle {
        mois_sans_taux_pas: 3,
        ..ctx()
    };
    assert_eq!(codes(&controler(&e, &b, &r, &c)), vec!["taux_pas_absent"]);
    let mut avec = e.clone();
    avec.taux_pas_pm = Some(50_000);
    assert!(controler(&avec, &calc(&avec), &r, &c).is_empty());
    // Contingent d'heures supplémentaires dépassé (cumul).
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    e.heures_supplementaires.push(HeuresMajorees {
        heures_centiemes: 1_000,
        majoration_pm: 250_000,
    });
    let mut cum = Cumuls::vides(2026);
    cum.valeurs.insert("heures_sup".to_string(), 22_000);
    let b = calculer(&e, &r, &cum).unwrap();
    assert!(codes(&controler(&e, &b, &r, &ctx())).contains(&"contingent_heures_sup"));
}

#[test]
fn grille_neutre_et_anciennete_par_paliers() {
    let r = referentiel(30);
    // Paliers de la grille : la base décide du taux (base imposable en euros ≥ borne basse).
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 182_304);
    let b = calc(&e);
    assert_eq!(b.pas_taux_pm, 0, "base de 1 495 € : sous le premier palier");
    e.salaire_base_centimes = 218_765;
    assert_eq!(
        calc(&e).pas_taux_pm,
        21_000,
        "base de 1 794 € → palier 1 791 €"
    );
    e.salaire_base_centimes = 900_000;
    assert_eq!(calc(&e).pas_taux_pm, 150_000, "base ≥ 4 500 €");
    // Taux reçu : il l'emporte sur la grille.
    e.taux_pas_pm = Some(0);
    assert_eq!(calc(&e).pas_centimes, 0);
    // Ancienneté : paliers 3, 6, 9 ans.
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    for (annees, taux) in [
        (2u32, None),
        (3, Some(10_000i64)),
        (5, Some(10_000)),
        (6, Some(20_000)),
        (40, Some(30_000)),
    ] {
        e.anciennete_annees = annees;
        let b = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
        let l = b.lignes.iter().find(|l| l.rubrique == "prime_anciennete");
        assert_eq!(l.map(|l| l.taux_sal_pm.unwrap()), taux, "{annees} ans");
    }
}

#[test]
fn stagiaire_apprenti_cdd_exceptions() {
    // Stagiaire sous la franchise : aucune cotisation, aucun prélèvement, brut = net.
    let e = Entrees::simple("s", p(), Population::StagiaireGratifie, 55_000);
    let b = calc(&e);
    assert_eq!(b.total_cotisations_sal_centimes, 0);
    assert_eq!(b.total_cotisations_pat_centimes, 0);
    assert_eq!(b.net_a_payer_centimes, 55_000);
    // Apprenti sous 79 % du SMIC : aucune cotisation salariale.
    let e = Entrees::simple("s", p(), Population::Apprenti, 110_000);
    let b = calc(&e);
    assert_eq!(b.total_cotisations_sal_centimes, 0);
    assert_eq!(b.net_a_payer_centimes, 110_000);
    // CDD : la contribution CPF-CDD apparaît ; elle n'apparaît pas en CDI.
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    assert!(!calc(&e).lignes.iter().any(|l| l.rubrique == "cpf_cdd"));
    e.cdd = true;
    assert!(calc(&e).lignes.iter().any(|l| l.rubrique == "cpf_cdd"));
    // Effectif : versement mobilité seulement à 11 salariés et plus, FNAL déplafonné à 50 et plus.
    let e = Entrees::simple("s", p(), Population::NonCadre, 400_000);
    let petit = calculer(&e, &referentiel(10), &Cumuls::vides(2026)).unwrap();
    assert!(!petit
        .lignes
        .iter()
        .any(|l| l.rubrique == "versement_mobilite"));
    let grand = calculer(&e, &referentiel(50), &Cumuls::vides(2026)).unwrap();
    assert!(grand
        .lignes
        .iter()
        .any(|l| l.rubrique == "versement_mobilite"));
    let fnal = |b: &Bulletin| {
        b.lignes
            .iter()
            .find(|l| l.rubrique == "fnal")
            .unwrap()
            .base_centimes
    };
    assert_eq!(fnal(&petit), 400_000);
    assert_eq!(fnal(&grand), 400_000);
    let e = Entrees::simple("s", p(), Population::Cadre, 800_000);
    let petit = calculer(&e, &referentiel(10), &Cumuls::vides(2026)).unwrap();
    let grand = calculer(&e, &referentiel(50), &Cumuls::vides(2026)).unwrap();
    assert_eq!(fnal(&petit), 400_500, "< 50 : plafonné");
    assert_eq!(fnal(&grand), 800_000, "≥ 50 : déplafonné");
}

#[test]
fn taux_uniques_maladie_et_allocations_depuis_2026() {
    let ligne = |b: &Bulletin, c: &str| {
        b.lignes
            .iter()
            .find(|l| l.rubrique == c)
            .unwrap()
            .taux_pat_pm
    };
    let b = calc(&Entrees::simple("s", p(), Population::NonCadre, 182_304));
    assert_eq!(
        ligne(&b, "maladie_maternite_invalidite_deces"),
        Some(130_000)
    );
    assert_eq!(ligne(&b, "allocations_familiales"), Some(52_500));
    // Une paie de 2025 rejouée garde les taux réduits.
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 182_304);
    e.periode.annee = 2025;
    let b = calculer(&e, &referentiel(30), &Cumuls::vides(2025)).unwrap();
    assert_eq!(
        ligne(&b, "maladie_maternite_invalidite_deces"),
        Some(70_000)
    );
    assert_eq!(ligne(&b, "allocations_familiales"), Some(34_500));
}

#[test]
fn reduction_generale_smic_gele_majorations_et_at_mp() {
    let mut r = referentiel(30);
    // Le SMIC en vigueur monte en cours d'année : la réduction générale garde celui du 1er janvier.
    let e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    let coef = |r: &Referentiel, e: &Entrees| {
        calculer(e, r, &Cumuls::vides(2026))
            .unwrap()
            .lignes
            .into_iter()
            .find(|l| l.rubrique == "reduction_generale")
            .unwrap()
    };
    let avant = coef(&r, &e);
    r.inserer("smic_horaire", "", 1_251, "v-dec");
    assert_eq!(coef(&r, &e), avant);
    // La rémunération comprend toute la majoration des heures supplémentaires.
    let mut hs = e.clone();
    hs.heures_supplementaires.push(HeuresMajorees {
        heures_centiemes: 1_000,
        majoration_pm: 250_000,
    });
    let brut = calculer(&hs, &r, &Cumuls::vides(2026))
        .unwrap()
        .brut_centimes;
    assert_eq!(coef(&r, &hs).base_centimes, brut);
    // AT/MP : au SMIC la réduction (39,81 %) dépasse les cotisations couvertes, le plafond inclut 0,49 % d'AT/MP.
    let e = Entrees::simple("s", p(), Population::NonCadre, 182_304);
    let mut sans = referentiel(30);
    sans.inserer("rgdu_at_mp_max", "", 0, "v-0");
    let mut tres_haut = referentiel(30);
    for rr in [&mut sans, &mut tres_haut] {
        rr.inserer("rgdu_tdelta_moins_50", "", 500_000, "v-t");
    }
    let total = |r: &Referentiel| -> i64 {
        calculer(&e, r, &Cumuls::vides(2026))
            .unwrap()
            .lignes
            .iter()
            .filter(|l| l.rubrique.starts_with("reduction_generale"))
            .map(|l| l.montant_pat_centimes)
            .sum()
    };
    let ecart = total(&sans) - total(&tres_haut);
    assert_eq!(
        ecart, 893,
        "0,49 % de 1 823,04 euros, et non le taux AT/MP de 1,10 %"
    );
}

#[test]
fn absence_d_un_mois_entier_au_dela_de_151_67_heures() {
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    for nature in [NatureAbsence::Arret, NatureAbsence::Conge] {
        e.absences.push(Absence {
            nature,
            heures_centiemes: 9_000,
        });
    }
    let b = calc(&e);
    assert_eq!(b.brut_centimes, 0, "la retenue s'arrête au salaire");
    assert_eq!(b.heures_remunerees_centiemes, 0);
    assert_eq!(b.net_a_payer_centimes, 0);
}

#[test]
fn net_imposable_heures_sup_exonerees_pour_leur_montant_net() {
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 250_000);
    e.heures_supplementaires.push(HeuresMajorees {
        heures_centiemes: 1_000,
        majoration_pm: 250_000,
    });
    let b = calc(&e);
    let hs = b
        .lignes
        .iter()
        .find(|l| l.rubrique == "heures_supplementaires")
        .unwrap()
        .montant_sal_centimes;
    let exo = b.cumuls.get("exoneration_ir_hs");
    assert!(exo < hs, "{exo} < {hs}");
    // Au moins la CSG déductible (6,8 % de 98,25 %) est retirée du brut des heures.
    assert!(
        exo <= hs - (hs * 668 / 10_000) && exo > hs * 80 / 100,
        "{exo} pour {hs}"
    );
}

#[test]
fn rupture_supra_legale_csg_seule_et_contribution_patronale() {
    let mut r = referentiel(30);
    r.inserer("contribution_rupture_taux", "", 400_000, "v-rupt");
    let sans = calculer(
        &Entrees::simple("s", p(), Population::NonCadre, 200_000),
        &r,
        &Cumuls::vides(2026),
    )
    .unwrap();
    let mut e = Entrees::simple("s", p(), Population::NonCadre, 200_000);
    for (code, montant) in [
        ("indemnite_rupture_csg", 1_000_000),
        ("assiette_contribution_rupture", 3_000_000),
    ] {
        e.primes.push(Prime {
            code: code.to_string(),
            montant_centimes: montant,
            soumise: false,
        });
    }
    let avec = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
    // La part supra-légale s'ajoute à l'assiette de la CSG, sans abattement, et se verse sans cotisations.
    assert_eq!(
        avec.csg_crds_assiette_centimes,
        sans.csg_crds_assiette_centimes + 1_000_000
    );
    assert_eq!(avec.brut_centimes, sans.brut_centimes);
    assert_eq!(avec.non_soumis_centimes, 1_000_000);
    let c = avec
        .lignes
        .iter()
        .find(|l| l.rubrique == "contribution_rupture")
        .unwrap();
    assert_eq!((c.montant_sal_centimes, c.montant_pat_centimes), (0, 1_200_000));
}
