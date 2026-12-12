use ent_paie_maintien::*;

/// Valeurs d'essai du test, **sans valeur juridique** : franchise 7, deux paliers.
fn regle() -> Regle {
    Regle {
        franchise_jours: 7,
        taux_plein_bp: 10_000,
        taux_reduit_bp: 6_667,
        paliers: vec![
            Palier {
                anciennete_mini_mois: 12,
                jours_plein: 30,
                jours_reduit: 30,
            },
            Palier {
                anciennete_mini_mois: 60,
                jours_plein: 40,
                jours_reduit: 40,
            },
        ],
    }
}

fn arret(jours: u32, avant: u32, indemnises: u32, anciennete: u32) -> Arret {
    Arret {
        jours_dans_le_mois: jours,
        jours_ecoules_avant: avant,
        jours_indemnises_avant: indemnises,
        anciennete_mois: anciennete,
        salaire_jour_centimes: 10_000,
        ijss_jour_centimes: 0,
    }
}

#[test]
fn franchise_puis_plein() {
    let m = calculer(&regle(), &arret(20, 0, 0, 24)).unwrap();
    assert_eq!(
        (
            m.jours_franchise,
            m.jours_plein,
            m.jours_reduit,
            m.jours_non_maintenus
        ),
        (7, 13, 0, 0)
    );
    assert_eq!(m.retenue_centimes, 200_000);
    assert_eq!(m.maintien_centimes, 130_000);
    assert_eq!(m.complement_centimes, 130_000);
}

#[test]
fn passage_du_plein_au_reduit_puis_fin() {
    // 25 jours déjà indemnisés : 5 pleins, 30 réduits, le reste non maintenu (ancienneté 24 mois : palier 30 + 30)
    let m = calculer(&regle(), &arret(40, 7, 25, 24)).unwrap();
    assert_eq!(
        (
            m.jours_franchise,
            m.jours_plein,
            m.jours_reduit,
            m.jours_non_maintenus
        ),
        (0, 5, 30, 5)
    );
    assert_eq!(m.maintien_centimes, 5 * 10_000 + 30 * 6_667);
}

#[test]
fn anciennete_insuffisante_aucun_maintien() {
    let m = calculer(&regle(), &arret(20, 0, 0, 6)).unwrap();
    assert_eq!(
        (
            m.jours_plein,
            m.jours_reduit,
            m.jours_non_maintenus,
            m.maintien_centimes
        ),
        (0, 0, 13, 0)
    );
    assert_eq!(m.retenue_centimes, 200_000);
}

#[test]
fn palier_superieur() {
    let m = calculer(&regle(), &arret(70, 7, 0, 60)).unwrap();
    assert_eq!(
        (m.jours_plein, m.jours_reduit, m.jours_non_maintenus),
        (40, 30, 0)
    );
    let m = calculer(&regle(), &arret(100, 7, 0, 60)).unwrap();
    assert_eq!(
        (m.jours_plein, m.jours_reduit, m.jours_non_maintenus),
        (40, 40, 20)
    );
}

#[test]
fn ijss_deduites_et_complement_jamais_negatif() {
    let mut a = arret(20, 0, 0, 24);
    a.ijss_jour_centimes = 4_000;
    let m = calculer(&regle(), &a).unwrap();
    assert_eq!(m.ijss_deduites_centimes, 13 * 4_000);
    assert_eq!(m.complement_centimes, 130_000 - 52_000);
    a.ijss_jour_centimes = 20_000;
    assert_eq!(calculer(&regle(), &a).unwrap().complement_centimes, 0);
}

#[test]
fn franchise_a_cheval_sur_deux_mois() {
    // 5 jours déjà écoulés : 2 jours de franchise restants ce mois-ci
    let m = calculer(&regle(), &arret(10, 5, 0, 24)).unwrap();
    assert_eq!((m.jours_franchise, m.jours_plein), (2, 8));
}

#[test]
fn arrondi_demi_vers_l_exterieur_et_bornes() {
    let mut a = arret(8, 0, 0, 24);
    a.salaire_jour_centimes = 3;
    let r = Regle {
        franchise_jours: 0,
        taux_plein_bp: 5_000,
        taux_reduit_bp: 0,
        paliers: regle().paliers,
    };
    // 3 × 50 % = 1,5 centime par jour : arrondi à 2
    assert_eq!(calculer(&r, &a).unwrap().maintien_centimes, 16);
    let mauvais = Regle {
        taux_plein_bp: 10_001,
        ..regle()
    };
    assert_eq!(calculer(&mauvais, &a), Err(Erreur::TauxHorsBornes));
    a.salaire_jour_centimes = -1;
    assert_eq!(calculer(&regle(), &a), Err(Erreur::MontantNegatif));
    let mal = Regle {
        paliers: vec![regle().paliers[1], regle().paliers[0]],
        ..regle()
    };
    assert_eq!(
        calculer(&mal, &arret(1, 0, 0, 24)),
        Err(Erreur::PaliersNonTries)
    );
    assert_eq!(
        calculer(&regle(), &arret(400, 0, 0, 24)),
        Err(Erreur::JoursImpossibles)
    );
}
