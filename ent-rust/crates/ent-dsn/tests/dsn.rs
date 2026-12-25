use ent_dsn::date::{est_ouvre, jours_feries, paques};
use ent_dsn::*;

/// Complète un préfixe par la clé de Luhn qui rend le nombre valide.
fn avec_luhn(prefixe: &str) -> String {
    for c in 0..10 {
        let t = format!("{prefixe}{c}");
        if ent_dsn::controle::luhn_valide(&t) {
            return t;
        }
    }
    unreachable!()
}

fn nir(corps13: &str) -> String {
    let n: u64 = corps13
        .replace("2A", "19")
        .replace("2B", "18")
        .parse()
        .unwrap();
    format!("{corps13}{:02}", 97 - n % 97)
}

fn d(a: i32, m: u8, j: u8) -> Date {
    Date::new(a, m, j).unwrap()
}

fn adresse() -> Adresse {
    Adresse {
        voie: "12 RUE DES ECOLES".into(),
        code_postal: "76000".into(),
        localite: "ROUEN".into(),
    }
}

fn contrat(num: &str) -> Contrat {
    Contrat {
        numero: num.into(),
        debut: d(2025, 9, 1),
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
    }
}

fn individu(corps: &str, nom: &str, num: &str) -> Individu {
    Individu {
        nir: nir(corps),
        nom: nom.into(),
        prenoms: "ANNE MARIE".into(),
        sexe: Sexe::Femme,
        naissance: d(1990, 4, 12),
        lieu_naissance: "ROUEN".into(),
        adresse: Some(adresse()),
        contrats: vec![contrat(num)],
        bases: vec![Base {
            code: "03".into(),
            debut: d(2026, 11, 1),
            fin: d(2026, 11, 30),
            montant_centimes: 200_000,
            contrat: num.into(),
        }],
        cotisations: vec![CotisationIndividuelle {
            code: "100".into(),
            organisme: "URSSAF".into(),
            assiette_centimes: 200_000,
            montant_centimes: 14_000,
            taux_centiemes: Some(700),
            contrat: num.into(),
        }],
        versements: vec![Versement {
            date: d(2026, 11, 30),
            net_fiscal_centimes: 160_000,
            net_verse_centimes: 155_000,
            pas: None,
            remunerations: vec![Remuneration {
                debut: d(2026, 11, 1),
                fin: d(2026, 11, 30),
                contrat: num.into(),
                type_code: "001".into(),
                montant_centimes: 200_000,
            }],
        }],
    }
}

fn declaration() -> Declaration {
    let siren = avec_luhn("55210055");
    let nic = {
        // NIC tel que SIREN+NIC soit valide
        let mut r = String::new();
        for k in 0..100000u32 {
            let t = format!("{k:05}");
            if ent_dsn::controle::luhn_valide(&format!("{siren}{t}")) {
                r = t;
                break;
            }
        }
        r
    };
    Declaration {
        logiciel: Logiciel {
            nom: "SCOLIA".into(),
            editeur: "SCOLIA".into(),
            version: "1.0".into(),
        },
        norme: Norme::P26V01,
        envoi: Envoi::Test,
        emetteur: Emetteur {
            siren: siren.clone(),
            nic: nic.clone(),
            raison_sociale: "OGEC ECOLE D'EXEMPLE".into(),
            adresse: adresse(),
            contact_civilite: "01".into(),
            contact_nom: "GESTIONNAIRE DE PAIE".into(),
            contact_courriel: "paie@exemple.invalid".into(),
        },
        type_declaration: TypeDeclaration::Normale,
        ordre: 0,
        annee: 2026,
        mois: 11,
        date_constitution: d(2026, 12, 3),
        champ_declaration: "01".into(),
        etablissement: Etablissement {
            siren,
            nic_siege: nic.clone(),
            nic,
            code_activite: "8520Z".into(),
            adresse: adresse(),
        },
        organismes: vec![Organisme {
            identifiant: "URSSAF".into(),
            entite_affectation: None,
            bic: None,
            iban: None,
            versement_centimes: 28_000,
            bordereaux: vec![Bordereau {
                debut: d(2026, 11, 1),
                fin: d(2026, 11, 30),
                montant_centimes: 28_000,
                cotisations: vec![CotisationAgregee {
                    code: "100".into(),
                    qualifiant_assiette: "920".into(),
                    assiette_centimes: 400_000,
                    montant_centimes: 28_000,
                    taux_centiemes: Some(700),
                }],
            }],
        }],
        individus: vec![
            individu("2900476001001", "DUPONT", "C1"),
            individu("2850276001002", "MARTIN", "C2"),
        ],
    }
}

fn codes(f: &Fichier) -> Vec<&'static str> {
    f.anomalies.iter().map(|a| a.code).collect()
}

#[test]
fn declaration_saine_sans_anomalie() {
    let f = generer(&declaration());
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.deposable(&[]));
    assert!(f.texte.starts_with("S10.G00.00.001,'SCOLIA'\n"));
    assert!(f.texte.contains("S10.G00.00.006,'P26V01'\n"));
    assert!(f.texte.contains("S20.G00.05.005,'01112026'\n"));
    assert!(f.texte.contains("S20.G00.05.008,'01'\n"));
    assert_eq!(f.texte.lines().count(), f.nombre_rubriques);
    assert_eq!(f.empreinte.len(), 64);
}

#[test]
fn generation_deterministe() {
    assert_eq!(generer(&declaration()), generer(&declaration()));
}

#[test]
fn apostrophe_doublee_et_relue() {
    let f = generer(&declaration());
    assert!(f.texte.contains("S10.G00.01.003,'OGEC ECOLE D''EXEMPLE'"));
    assert!(f.anomalies.is_empty());
}

#[test]
fn caracteres_de_controle_neutralises() {
    let mut x = declaration();
    x.individus[0].nom = "DU\nPONT\t".into();
    let f = generer(&x);
    assert!(f.texte.contains("S21.G00.30.002,'DU PONT'"));
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
}

#[test]
fn montants_negatifs_et_decimaux() {
    assert_eq!(decimal(-1234), "-12.34");
    assert_eq!(decimal(5), "0.05");
    assert_eq!(decimal(0), "0.00");
    assert!(decimal(i64::MIN).starts_with("-92233720368547758.08"));
}

#[test]
fn siret_invalide_bloque() {
    let mut x = declaration();
    x.etablissement.nic = "00000".into();
    let f = generer(&x);
    assert!(codes(&f).contains(&"SIRET_ETABLISSEMENT_INVALIDE"));
    assert!(!f.deposable(&[]));
    assert!(f.bloquantes() >= 1);
}

#[test]
fn nir_a_cle_fausse_est_non_bloquant_mais_motive() {
    let mut x = declaration();
    x.individus[0].nir = "290047600100199".into();
    let f = generer(&x);
    // 15 chiffres au bon format mais clé fausse : format valide aussi, donc seule l'alerte de cle
    let bloquantes: Vec<_> = f
        .anomalies
        .iter()
        .filter(|a| a.gravite == Gravite::Bloquante)
        .collect();
    assert!(bloquantes.iter().all(|a| a.code != "NIR_CLE_INVALIDE"));
    assert!(f.anomalies.iter().any(|a| a.code == "NIR_CLE_INVALIDE"));
}

#[test]
fn nir_corse() {
    assert!(nir_valide(&nir("1850720001001")));
    assert!(nir_valide(&nir("185072A001001")));
    assert!(nir_valide(&nir("185072B001001")));
    assert!(!nir_valide("12345"));
    assert!(!nir_valide("18507200010019X"));
}

#[test]
fn les_anomalies_ne_portent_pas_la_valeur() {
    let mut x = declaration();
    x.individus[0].nir = "290047600100199".into();
    x.individus[0].nom = String::new();
    let f = generer(&x);
    for a in &f.anomalies {
        assert!(!a.message.contains("2900476001001"));
    }
    assert!(codes(&f).contains(&"FORMAT_INVALIDE"));
}

#[test]
fn agrege_different_de_la_somme_des_individuelles_bloque() {
    let mut x = declaration();
    x.individus[1].cotisations[0].montant_centimes += 1;
    let f = generer(&x);
    assert!(codes(&f).contains(&"AGREGE_INDIVIDUEL_ECART"));
    assert!(!f.deposable(&["AGREGE_INDIVIDUEL_ECART"]));
}

#[test]
fn bordereau_et_versement_coherents() {
    let mut x = declaration();
    x.organismes[0].versement_centimes += 1;
    assert!(codes(&generer(&x)).contains(&"VERSEMENT_ORGANISME_INCOHERENT"));
    let mut y = declaration();
    y.organismes[0].bordereaux[0].montant_centimes += 1;
    y.organismes[0].versement_centimes += 1;
    assert!(codes(&generer(&y)).contains(&"BORDEREAU_INCOHERENT"));
}

#[test]
fn rattachements_inconnus() {
    let mut x = declaration();
    x.individus[0].bases[0].contrat = "ZZ".into();
    x.individus[0].cotisations[0].organisme = "INCONNU".into();
    x.individus[0].versements[0].remunerations[0].contrat = "ZZ".into();
    let c = codes(&generer(&x));
    assert!(c.contains(&"BASE_SANS_CONTRAT"));
    assert!(c.contains(&"COTISATION_ORGANISME_INCONNU"));
    assert!(c.contains(&"REMUNERATION_SANS_CONTRAT"));
}

#[test]
fn doublons() {
    let mut x = declaration();
    let copie = x.individus[0].clone();
    x.individus.push(copie);
    assert!(codes(&generer(&x)).contains(&"INDIVIDU_EN_DOUBLE"));
}

#[test]
fn cdd_sans_fin_et_dates() {
    let mut x = declaration();
    x.individus[0].contrats[0].nature = "02".into();
    assert!(codes(&generer(&x)).contains(&"CDD_SANS_FIN"));
    let mut y = declaration();
    y.individus[0].contrats[0].fin_previsionnelle = Some(d(2025, 1, 1));
    assert!(codes(&generer(&y)).contains(&"CONTRAT_DATES"));
}

#[test]
fn base_hors_du_mois() {
    let mut x = declaration();
    x.individus[0].bases[0].debut = d(2026, 10, 1);
    assert!(codes(&generer(&x)).contains(&"BASE_PERIODE"));
}

#[test]
fn neant() {
    let mut x = declaration();
    x.type_declaration = TypeDeclaration::Neant;
    assert!(codes(&generer(&x)).contains(&"NEANT_AVEC_DONNEES"));
    x.individus.clear();
    x.organismes.clear();
    let f = generer(&x);
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains("S20.G00.05.002,'02'"));
    let mut y = declaration();
    y.individus.clear();
    assert!(codes(&generer(&y)).contains(&"DECLARATION_SANS_INDIVIDU"));
}

#[test]
fn annule_et_remplace() {
    let mut x = declaration();
    x.type_declaration = TypeDeclaration::AnnuleRemplace;
    assert!(codes(&generer(&x)).contains(&"ORDRE_ANNULE_REMPLACE"));
    x.ordre = 1;
    let f = generer(&x);
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains("S20.G00.05.002,'03'"));
    assert!(f.texte.contains("S20.G00.05.004,'1'"));
    let mut y = declaration();
    y.ordre = 2;
    assert!(codes(&generer(&y)).contains(&"ORDRE_NON_NUL"));
}

#[test]
fn texte_alteres() {
    let f = generer(&declaration());
    // total faux
    let t = f.texte.replace(
        &format!("S90.G00.90.001,'{}'", f.nombre_rubriques),
        "S90.G00.90.001,'3'",
    );
    assert!(controler_texte(&t, Norme::P26V01)
        .iter()
        .any(|a| a.code == "TOTAL_RUBRIQUES_FAUX"));
    // rubrique inconnue
    let t = format!("S21.G00.99.001,'X'\n{}", f.texte);
    assert!(controler_texte(&t, Norme::P26V01)
        .iter()
        .any(|a| a.code == "RUBRIQUE_INCONNUE"));
    // ligne illisible
    let t = format!("n'importe quoi\n{}", f.texte);
    assert!(controler_texte(&t, Norme::P26V01)
        .iter()
        .any(|a| a.code == "LIGNE_ILLISIBLE"));
    // apostrophe non doublée
    let t = f.texte.replace("D''EXEMPLE", "D'EXEMPLE");
    assert!(controler_texte(&t, Norme::P26V01)
        .iter()
        .any(|a| a.code == "LIGNE_ILLISIBLE"));
    // mauvaise norme
    assert!(controler_texte(&f.texte, Norme::P27V01)
        .iter()
        .any(|a| a.code == "NORME_INCOHERENTE"));
    // rubrique obligatoire retirée
    let t: String = f
        .texte
        .lines()
        .filter(|l| !l.starts_with("S21.G00.30.006"))
        .map(|l| format!("{l}\n"))
        .collect();
    let a = controler_texte(&t, Norme::P26V01);
    assert!(a
        .iter()
        .any(|a| a.code == "RUBRIQUE_OBLIGATOIRE_ABSENTE" && a.rubrique == "S21.G00.30.006"));
}

#[test]
fn bloc_sans_parent_et_bloc_absent() {
    let f = generer(&declaration());
    // on retire tout l'établissement : les enfants n'ont plus de parent
    let t: String = f
        .texte
        .lines()
        .filter(|l| !l.starts_with("S21.G00.11"))
        .map(|l| format!("{l}\n"))
        .collect();
    let a = controler_texte(&t, Norme::P26V01);
    assert!(a.iter().any(|a| a.code == "BLOC_SANS_PARENT"));
    assert!(a.iter().any(|a| a.code == "BLOC_ABSENT"));
    // bloc répété à tort
    let t = format!(
        "{}{}",
        f.texte
            .lines()
            .take(8)
            .map(|l| format!("{l}\n"))
            .collect::<String>(),
        f.texte
    );
    assert!(controler_texte(&t, Norme::P26V01)
        .iter()
        .any(|a| a.code == "BLOC_EN_TROP"));
}

#[test]
fn echeances() {
    assert_eq!(jour_echeance(true, false), JourEcheance::Cinq);
    assert_eq!(jour_echeance(true, true), JourEcheance::Quinze);
    assert_eq!(jour_echeance(false, false), JourEcheance::Quinze);
    // novembre 2026 : le 15 décembre 2026 est un mardi
    assert_eq!(
        echeance_depot(2026, 11, JourEcheance::Quinze),
        Some(d(2026, 12, 15))
    );
    // le 5 décembre 2026 est un samedi : report au lundi 7
    assert_eq!(
        echeance_depot(2026, 11, JourEcheance::Cinq),
        Some(d(2026, 12, 7))
    );
    // décembre : janvier de l'année suivante
    assert_eq!(
        echeance_depot(2026, 12, JourEcheance::Quinze).map(|x| x.annee),
        Some(2027)
    );
    // le 15 août 2026 est un samedi ; le 15 juillet 2026 mercredi
    assert_eq!(
        echeance_depot(2026, 6, JourEcheance::Quinze),
        Some(d(2026, 7, 15))
    );
    assert_eq!(echeance_depot(2026, 13, JourEcheance::Cinq), None);
}

#[test]
fn calendrier() {
    assert_eq!(paques(2026), d(2026, 4, 5));
    assert_eq!(paques(2027), d(2027, 3, 28));
    assert_eq!(d(2026, 12, 5).jour_semaine(), 5);
    assert_eq!(d(1970, 1, 1).jour_semaine(), 3);
    assert!(!est_ouvre(&d(2026, 5, 1)));
    assert!(!est_ouvre(&d(2026, 4, 6)));
    assert!(est_ouvre(&d(2026, 12, 15)));
    assert_eq!(jours_feries(2026).len(), 11);
    assert_eq!(d(2028, 2, 28).ajouter_jours(2), d(2028, 3, 1));
    assert_eq!(d(2026, 12, 31).ajouter_jours(1), d(2027, 1, 1));
    assert_eq!(d(2026, 1, 1).ajouter_jours(-1), d(2025, 12, 31));
    assert_eq!(Date::new(2026, 2, 29), None);
    assert_eq!(Date::lire("29022028"), Some(d(2028, 2, 29)));
    assert_eq!(Date::lire("31042026"), None);
    assert_eq!(Date::lire("1112026"), None);
}

#[test]
fn mois_invalide() {
    let mut x = declaration();
    x.mois = 13;
    assert!(codes(&generer(&x)).contains(&"MOIS_INVALIDE"));
}

fn signalement(e: Evenement) -> Signalement {
    let mut cadre = declaration();
    cadre.individus.clear();
    Signalement {
        cadre,
        individu: individu("2900476001001", "DUPONT", "C1"),
        contrat: "C1".into(),
        evenement: e,
        connaissance: d(2026, 11, 10),
    }
}

fn arret() -> Evenement {
    Evenement::Arret {
        motif: "01".into(),
        dernier_jour_travaille: d(2026, 11, 9),
        fin_previsionnelle: Some(d(2026, 11, 20)),
        subrogation: false,
    }
}

#[test]
fn signalement_arret_sain() {
    let f = generer_signalement(&signalement(arret()), d(2026, 11, 14));
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains("S20.G00.05.001,'04'"));
    assert!(f.texte.contains("S21.G00.60.001,'01'"));
    assert!(f.texte.contains("S21.G00.60.004,'02'"));
    assert!(!f.texte.contains("S21.G00.50"));
    assert!(f.deposable(&[]));
}

#[test]
fn signalement_en_retard_non_bloquant() {
    let s = signalement(arret());
    assert_eq!(delai_signalement(s.connaissance), d(2026, 11, 18));
    let f = generer_signalement(&s, d(2026, 11, 19));
    assert_eq!(f.bloquantes(), 0);
    assert!(f
        .anomalies
        .iter()
        .any(|a| a.code == "SIGNALEMENT_EN_RETARD"));
    assert!(!f.deposable(&[]));
    assert!(f.deposable(&["SIGNALEMENT_EN_RETARD"]));
    let g = generer_signalement(&s, d(2026, 11, 9));
    assert!(g
        .anomalies
        .iter()
        .any(|a| a.code == "DEPOT_AVANT_CONNAISSANCE"));
}

#[test]
fn signalement_reprise_et_fin() {
    let r = Evenement::Reprise {
        motif: "01".into(),
        motif_reprise: "01".into(),
        dernier_jour_travaille: d(2026, 11, 9),
        date_reprise: d(2026, 11, 17),
        subrogation: true,
    };
    let f = generer_signalement(&signalement(r), d(2026, 11, 12));
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains("S20.G00.05.001,'05'"));
    assert!(f
        .texte
        .contains("S21.G00.60.004,'01'\nS21.G00.60.010,'17112026'\nS21.G00.60.011,'01'\n"));
    let fin = Evenement::FinContrat {
        date_fin: d(2026, 11, 30),
        motif_rupture: "059".into(),
        dernier_jour_paye: Some(d(2026, 11, 30)),
    };
    let f = generer_signalement(&signalement(fin), d(2026, 11, 12));
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains("S20.G00.05.001,'07'") && f.texte.contains("S21.G00.62.002,'059'"));
    assert!(f.texte.contains("S21.G00.62.006,'30112026'"));
}

#[test]
fn signalement_dates_incoherentes() {
    let a = Evenement::Arret {
        motif: "01".into(),
        dernier_jour_travaille: d(2026, 11, 9),
        fin_previsionnelle: Some(d(2026, 11, 9)),
        subrogation: false,
    };
    assert!(generer_signalement(&signalement(a), d(2026, 11, 12))
        .anomalies
        .iter()
        .any(|a| a.code == "ARRET_DATES"));
    let r = Evenement::Reprise {
        motif: "01".into(),
        motif_reprise: "01".into(),
        dernier_jour_travaille: d(2026, 11, 9),
        date_reprise: d(2026, 11, 8),
        subrogation: false,
    };
    assert!(generer_signalement(&signalement(r), d(2026, 11, 12))
        .anomalies
        .iter()
        .any(|a| a.code == "REPRISE_DATES"));
    let f = Evenement::FinContrat {
        date_fin: d(2026, 11, 30),
        motif_rupture: "59".into(),
        dernier_jour_paye: Some(d(2026, 12, 2)),
    };
    let c = generer_signalement(&signalement(f), d(2026, 11, 12));
    assert!(c.anomalies.iter().any(|a| a.code == "DERNIER_JOUR_PAYE"));
    assert!(c.anomalies.iter().any(|a| a.code == "FORMAT_INVALIDE"));
}

mod retours {
    use super::d;
    use ent_dsn::retour::*;

    fn r(c: ContenuRetour) -> Retour {
        Retour {
            empreinte_declaration: "E1".into(),
            recu_le: d(2026, 12, 5),
            contenu: c,
        }
    }
    fn an(g: GraviteRetour) -> AnomalieRetour {
        AnomalieRetour {
            code: "CTL_01".into(),
            gravite: g,
            rubrique: "S21.G00.30.001".into(),
            salarie: Some("s1".into()),
        }
    }

    #[test]
    fn depot_et_cycle() {
        assert_eq!(deposer(EtatDsn::Controlee), Ok(EtatDsn::Deposee));
        assert!(deposer(EtatDsn::Generee).is_err());
        assert!(deposer(EtatDsn::Acceptee).is_err());
    }

    #[test]
    fn bilan_accepte_ou_rejete() {
        let dep = d(2026, 12, 4);
        let ok = appliquer(
            EtatDsn::Deposee,
            "E1",
            dep,
            &r(ContenuRetour::Bilan {
                anomalies: vec![
                    an(GraviteRetour::NonBloquante),
                    an(GraviteRetour::Information),
                ],
            }),
        )
        .unwrap();
        assert_eq!(ok.etat, EtatDsn::Acceptee);
        assert_eq!(ok.taches.len(), 1);
        assert_eq!(ok.taches[0].echeance, d(2026, 12, 15));
        let ko = appliquer(
            EtatDsn::Deposee,
            "E1",
            dep,
            &r(ContenuRetour::Bilan {
                anomalies: vec![an(GraviteRetour::Bloquante)],
            }),
        )
        .unwrap();
        assert_eq!(ko.etat, EtatDsn::Rejetee);
        assert_eq!(ko.taches[0].echeance, d(2026, 12, 7));
        assert!(!ko.taches[0].libelle.contains("s1"));
    }

    #[test]
    fn rattachement_et_etats() {
        let dep = d(2026, 12, 4);
        let acc = ContenuRetour::Accuse {
            recu_le: d(2026, 12, 5),
            identifiant_depot: "X".into(),
        };
        let mut autre = r(acc.clone());
        autre.empreinte_declaration = "E2".into();
        assert_eq!(
            appliquer(EtatDsn::Deposee, "E1", dep, &autre),
            Err(ErreurRetour::AutreDeclaration)
        );
        assert!(appliquer(EtatDsn::Controlee, "E1", dep, &r(acc.clone())).is_err());
        assert_eq!(
            appliquer(EtatDsn::Deposee, "E1", d(2026, 12, 6), &r(acc)),
            Err(ErreurRetour::DateAvantDepot)
        );
        assert!(appliquer(
            EtatDsn::Rejetee,
            "E1",
            dep,
            &r(ContenuRetour::Bilan { anomalies: vec![] })
        )
        .is_err());
    }

    #[test]
    fn crm_nominatif_et_taux() {
        let dep = d(2026, 12, 4);
        let t = |taux, j| TauxPas {
            salarie: "s1".into(),
            taux_centiemes: taux,
            date_effet: d(2026, 9, j),
        };
        let ok = appliquer(
            EtatDsn::Acceptee,
            "E1",
            dep,
            &r(ContenuRetour::CrmNominatif {
                taux: vec![t(1050, 1), t(1200, 10)],
            }),
        )
        .unwrap();
        assert_eq!(ok.taux_a_enregistrer.len(), 2);
        assert_eq!(
            appliquer(
                EtatDsn::Acceptee,
                "E1",
                dep,
                &r(ContenuRetour::CrmNominatif {
                    taux: vec![t(10_001, 1)]
                })
            ),
            Err(ErreurRetour::TauxHorsBornes)
        );
        assert_eq!(
            appliquer(
                EtatDsn::Acceptee,
                "E1",
                dep,
                &r(ContenuRetour::CrmNominatif {
                    taux: vec![t(-1, 1)]
                })
            ),
            Err(ErreurRetour::TauxHorsBornes)
        );
        assert!(appliquer(
            EtatDsn::Generee,
            "E1",
            dep,
            &r(ContenuRetour::CrmNominatif { taux: vec![] })
        )
        .is_err());
        let recus = ok.taux_a_enregistrer;
        assert_eq!(
            taux_applicable("s1", d(2026, 9, 5), &recus),
            (Some(1050), SourceTaux::Crm)
        );
        assert_eq!(
            taux_applicable("s1", d(2026, 12, 1), &recus),
            (Some(1200), SourceTaux::Crm)
        );
        assert_eq!(
            taux_applicable("s1", d(2026, 8, 1), &recus),
            (None, SourceTaux::Neutre)
        );
        assert_eq!(
            taux_applicable("s2", d(2026, 12, 1), &recus),
            (None, SourceTaux::Neutre)
        );
    }

    #[test]
    fn ecarts() {
        let c = |o: &str, k: &str, m| CotisationRetour {
            organisme: o.into(),
            code: k.into(),
            montant_centimes: m,
        };
        let dec = vec![c("U", "100", 500), c("U", "200", 300), c("R", "300", 10)];
        let ret = vec![c("U", "100", 500), c("U", "200", 310), c("P", "400", 7)];
        let e = ecarts_cotisations(&dec, &ret);
        assert_eq!(e.len(), 3);
        assert_eq!(
            (
                e[0].organisme.as_str(),
                e[0].declare_centimes,
                e[0].retenu_centimes
            ),
            ("P", 0, 7)
        );
        assert_eq!(e[2].code, "200");
        assert!(ecarts_cotisations(&dec, &dec).is_empty());
    }
}

#[test]
fn signalement_contrat_inconnu_et_rubrique_obligatoire() {
    let mut s = signalement(arret());
    s.contrat = "ZZ".into();
    assert!(generer_signalement(&s, d(2026, 11, 12))
        .anomalies
        .iter()
        .any(|a| a.code == "INDIVIDU_SANS_CONTRAT"));
    let f = generer_signalement(&signalement(arret()), d(2026, 11, 12));
    let t: String = f
        .texte
        .lines()
        .filter(|l| !l.starts_with("S21.G00.60.004"))
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(controler_texte(&t, Norme::P26V01)
        .iter()
        .any(|a| a.code == "RUBRIQUE_OBLIGATOIRE_ABSENTE" && a.rubrique == "S21.G00.60.004"));
}

#[test]
fn motif_avec_saut_de_ligne_neutralise() {
    let a = Evenement::Arret {
        motif: "01\n".into(),
        dernier_jour_travaille: d(2026, 11, 9),
        fin_previsionnelle: None,
        subrogation: false,
    };
    let f = generer_signalement(&signalement(a), d(2026, 11, 12));
    assert!(f.texte.lines().count() == f.nombre_rubriques);
}

#[test]
fn nir_avec_signe_refuse() {
    assert!(!nir_valide("2900476001001+5"));
}

#[test]
fn nir_declare_sans_la_cle() {
    let f = generer(&declaration());
    assert!(f.texte.contains("S21.G00.30.001,'2900476001001'\n"));
    let mut x = declaration();
    x.individus[0].nir = nir("185072A001001");
    let f = generer(&x);
    assert!(f.texte.contains("S21.G00.30.001,'185072A001001'\n"));
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
}

#[test]
fn ordre_des_rubriques_organisme() {
    let mut x = declaration();
    x.organismes[0].bic = Some("BICFICTIF".into());
    x.organismes[0].iban = Some("IBANFICTIF".into());
    let f = generer(&x);
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains(
        "S21.G00.20.001,'URSSAF'\nS21.G00.20.003,'BICFICTIF'\nS21.G00.20.004,'IBANFICTIF'\n\
         S21.G00.20.005,'280.00'\nS21.G00.22.001,'URSSAF'\nS21.G00.22.003,'01112026'\n\
         S21.G00.22.004,'30112026'\nS21.G00.22.005,'280.00'\nS21.G00.23.001,'100'\n\
         S21.G00.23.002,'920'\nS21.G00.23.003,'7.00'\nS21.G00.23.004,'4000.00'\n\
         S21.G00.23.005,'280.00'\n"
    ));
}

#[test]
fn iso_8859_1() {
    let mut x = declaration();
    x.individus[0].nom = "LESŒUR D’ÉTÉ".into();
    let f = generer(&x);
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f.texte.contains("S21.G00.30.002,'LESOEUR D''ÉTÉ'"));
    assert_eq!(f.octets().len(), f.texte.chars().count());
    assert!(f.octets().contains(&0xC9));
    x.individus[0].nom = "NOWAK Ł".into();
    let f = generer(&x);
    assert!(codes(&f).contains(&"CARACTERE_NON_ISO_8859_1"));
    assert!(!f.deposable(&[]));
}

#[test]
fn prelevement_a_la_source() {
    let mut x = declaration();
    x.individus[0].versements[0].pas = Some(Pas {
        taux_centiemes: 500,
        type_taux: "01".into(),
        montant_centimes: 8_000,
    });
    let f = generer(&x);
    assert!(f.anomalies.is_empty(), "{:?}", f.anomalies);
    assert!(f
        .texte
        .contains("S21.G00.50.006,'5.00'\nS21.G00.50.007,'01'\nS21.G00.50.009,'80.00'\n"));
    let pas = x.individus[0].versements[0].pas.as_mut().unwrap();
    pas.montant_centimes = 8_101;
    assert!(codes(&generer(&x)).contains(&"PAS_MONTANT_INCOHERENT"));
    x.individus[0].versements[0].pas.as_mut().unwrap().type_taux = "99".into();
    assert!(codes(&generer(&x)).contains(&"PAS_INDU_NON_NUL"));
}
