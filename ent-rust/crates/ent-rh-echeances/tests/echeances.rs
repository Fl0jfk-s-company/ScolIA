use ent_dsn::date::Date;
use ent_rh_echeances::*;

fn d(a: i32, m: u8, j: u8) -> Date {
    Date::new(a, m, j).unwrap()
}

#[test]
fn mois_en_fin_de_mois() {
    assert_eq!(d(2026, 1, 31).ajouter_mois(1), d(2026, 2, 28));
    assert_eq!(d(2028, 1, 31).ajouter_mois(1), d(2028, 2, 29));
    assert_eq!(d(2026, 11, 15).ajouter_mois(3), d(2027, 2, 15));
    assert_eq!(d(2026, 3, 31).ajouter_mois(-1), d(2026, 2, 28));
    assert_eq!(d(2026, 12, 1).ajouter_mois(12), d(2027, 12, 1));
}

#[test]
fn calculs() {
    assert_eq!(dpae(d(2026, 9, 1)), d(2026, 8, 31));
    assert_eq!(fin_essai(d(2026, 9, 1), 2, 0), d(2026, 10, 31));
    assert_eq!(fin_essai(d(2026, 9, 1), 2, 2), d(2026, 12, 31));
    assert_eq!(fin_essai(d(2026, 12, 15), 2, 0), d(2027, 2, 14));
    assert_eq!(visite_information(d(2026, 9, 1), false), d(2026, 12, 1));
    assert_eq!(visite_information(d(2026, 9, 1), true), d(2026, 11, 1));
    assert_eq!(entretien_parcours(d(2026, 9, 1), None), d(2027, 9, 1));
    assert_eq!(
        entretien_parcours(d(2026, 9, 1), Some(d(2027, 10, 5))),
        d(2031, 10, 5)
    );
    assert_eq!(bilan_huit_ans(d(2026, 9, 1)), d(2034, 9, 1));
    assert_eq!(signalement_dsn(d(2026, 11, 10)), d(2026, 11, 15));
    assert_eq!(dsn_mensuelle(2026, 11, true, false), Some(d(2026, 12, 7)));
    assert_eq!(dsn_mensuelle(2026, 11, false, false), Some(d(2026, 12, 15)));
    assert_eq!(fin_cdd(d(2027, 6, 30)), d(2027, 6, 30));
    assert_eq!(titre_sejour(d(2027, 1, 1)), d(2027, 1, 1));
}

#[test]
fn niveaux() {
    let auj = d(2026, 12, 10);
    assert_eq!(
        niveau(Nature::FinCdd, d(2026, 12, 9), auj),
        Niveau::Depassee
    );
    assert_eq!(niveau(Nature::FinCdd, auj, auj), Niveau::Aujourdhui);
    assert_eq!(niveau(Nature::FinCdd, d(2027, 1, 9), auj), Niveau::Proche);
    assert_eq!(
        niveau(Nature::FinCdd, d(2027, 1, 10), auj),
        Niveau::Lointaine
    );
    assert_eq!(
        niveau(Nature::TitreSejour, d(2027, 3, 10), auj),
        Niveau::Proche
    );
    assert_eq!(
        niveau(Nature::SignalementDsn, d(2026, 12, 12), auj),
        Niveau::Proche
    );
    assert!(Niveau::Depassee < Niveau::Proche);
}

#[test]
fn tableau_trie_et_filtre() {
    let auj = d(2026, 12, 10);
    let e = |n, date, s: &str| Echeance {
        nature: n,
        date,
        salarie: Some(s.into()),
    };
    let proche_hors_horizon = tableau(vec![e(Nature::TitreSejour, d(2027, 2, 20), "z")], auj, 30);
    assert!(proche_hors_horizon.is_empty());
    let t = tableau(
        vec![
            e(Nature::FinEssai, d(2026, 12, 20), "b"),
            e(Nature::TitreSejour, d(2028, 1, 1), "c"),
            e(Nature::FinCdd, d(2026, 12, 1), "a"),
            e(Nature::EntretienParcours, d(2027, 1, 20), "d"),
        ],
        auj,
        90,
    );
    let noms: Vec<_> = t.iter().map(|(e, _)| e.salarie.clone().unwrap()).collect();
    assert_eq!(noms, ["a", "b", "d"]);
    assert_eq!(t[0].1, Niveau::Depassee);
    assert_eq!(Nature::FinEssai.code(), "fin_essai");
}
