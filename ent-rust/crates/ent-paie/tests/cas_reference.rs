//! Jeu de référence du lot RH12 : plus de 60 cas types recalculés par une **seconde implémentation indépendante**
//! (`tests/reference/generer.py`, fractions exactes) et comparés **au centime** au moteur.
//!
//! Limite assumée : ce jeu détecte les erreurs de programmation, pas les erreurs de droit. Les valeurs sont des valeurs d'essai et les
//! règles [NV] de `calcul` attendent la validation de l'expert paie (critère de fin de RH12, K-RH10).

use ent_paie::*;

include!("reference/cas_generes.rs");

const NOMS: [&str; 9] = [
    "brut",
    "total_sal",
    "total_pat",
    "net_social",
    "net_imposable",
    "pas",
    "net_a_payer",
    "cout",
    "rgdu",
];

fn mesure(b: &Bulletin) -> [i64; 9] {
    let rgdu = b
        .lignes
        .iter()
        .filter(|l| l.rubrique == catalogue::RGDU || l.rubrique == catalogue::RGDU_RETRAITE)
        .map(|l| -l.montant_pat_centimes)
        .sum();
    [
        b.brut_centimes,
        b.total_cotisations_sal_centimes,
        b.total_cotisations_pat_centimes,
        b.net_social_centimes,
        b.net_imposable_centimes,
        b.pas_centimes,
        b.net_a_payer_centimes,
        b.cout_employeur_centimes,
        rgdu,
    ]
}

#[test]
fn au_moins_60_cas_au_centime() {
    let tous = cas();
    assert!(tous.len() >= 60, "{} cas", tous.len());
    let mut ecarts = Vec::new();
    for c in &tous {
        let r = referentiel(c.effectif);
        let mut cumuls = Cumuls::vides(2026);
        cumuls
            .valeurs
            .insert("exoneration_ir_hs".to_string(), c.cumul_exo_hs);
        let b = calculer(&c.entrees, &r, &cumuls).unwrap_or_else(|e| panic!("{} : {e}", c.nom));
        let m = mesure(&b);
        for i in 0..9 {
            if m[i] != c.attendu[i] {
                ecarts.push(format!(
                    "{} / {} : moteur {} ≠ référence {}",
                    c.nom, NOMS[i], m[i], c.attendu[i]
                ));
            }
        }
    }
    assert!(ecarts.is_empty(), "{}", ecarts.join("\n"));
}

#[test]
fn toutes_les_rubriques_emises_sont_au_catalogue() {
    for c in cas() {
        let b = calculer(&c.entrees, &referentiel(c.effectif), &Cumuls::vides(2026)).unwrap();
        for l in &b.lignes {
            assert!(
                catalogue::ordre(&l.rubrique).is_some(),
                "{} : rubrique {} hors catalogue",
                c.nom,
                l.rubrique
            );
        }
    }
}

#[test]
fn identites_du_bulletin() {
    for c in cas() {
        let b = calculer(&c.entrees, &referentiel(c.effectif), &Cumuls::vides(2026)).unwrap();
        let sal: i64 = b
            .lignes
            .iter()
            .filter(|l| matches!(l.nature, Nature::Cotisation | Nature::Reduction))
            .map(|l| l.montant_sal_centimes)
            .sum();
        let pat: i64 = b
            .lignes
            .iter()
            .filter(|l| matches!(l.nature, Nature::Cotisation | Nature::Reduction))
            .map(|l| l.montant_pat_centimes)
            .sum();
        let gains: i64 = b
            .lignes
            .iter()
            .filter(|l| l.nature == Nature::Gain)
            .map(|l| l.montant_sal_centimes)
            .sum();
        assert_eq!(gains, b.brut_centimes, "{}", c.nom);
        assert_eq!(sal, b.total_cotisations_sal_centimes, "{}", c.nom);
        assert_eq!(pat, b.total_cotisations_pat_centimes, "{}", c.nom);
        assert_eq!(b.net_social_centimes, b.brut_centimes - sal, "{}", c.nom);
        // Les cumuls d'un premier mois sont le mois.
        assert_eq!(b.cumuls.get("brut"), b.brut_centimes, "{}", c.nom);
        assert_eq!(b.cumuls.get("pas"), b.pas_centimes, "{}", c.nom);
        // Lignes triées par ordre, empreinte cohérente.
        assert!(b.lignes.windows(2).all(|w| w[0].ordre <= w[1].ordre));
        assert_eq!(b.empreinte, empreinte_de(&b));
        // Le net à payer se reconstitue ligne à ligne : gains − retenues + non soumis.
        let retenues: i64 = b
            .lignes
            .iter()
            .filter(|l| l.nature == Nature::Retenue)
            .map(|l| l.montant_sal_centimes)
            .sum();
        let non_soumis: i64 = b
            .lignes
            .iter()
            .filter(|l| l.nature == Nature::NonSoumis)
            .map(|l| l.montant_sal_centimes)
            .sum();
        assert_eq!(
            b.net_a_payer_centimes,
            gains - sal + non_soumis - retenues,
            "{}",
            c.nom
        );
    }
}

#[test]
fn rejeu_a_l_identique_et_detection_d_ecart() {
    let tous = cas();
    let c = &tous[20];
    let r = referentiel(c.effectif);
    let cumuls = Cumuls::vides(2026);
    let b = calculer(&c.entrees, &r, &cumuls).unwrap();
    assert_eq!(rejouer(&c.entrees, &r, &cumuls, &b), Ok(()));
    // Une valeur de référentiel qui change (autre version) : le rejeu avec l'ancien instantané reste identique, avec le nouveau il diffère.
    let mut r2 = r.clone();
    r2.inserer("taux_csg_deductible", "", 70_000, "v-nouvelle");
    assert!(rejouer(&c.entrees, &r2, &cumuls, &b).is_err());
    // Un bulletin altéré après coup est détecté.
    let mut falsifie = b.clone();
    falsifie.net_a_payer_centimes += 1;
    assert!(rejouer(&c.entrees, &r, &cumuls, &falsifie).is_err());
}

#[test]
fn chaque_bulletin_garde_la_version_de_chaque_valeur_lue() {
    let tous = cas();
    let c = &tous[0];
    let b = calculer(&c.entrees, &referentiel(c.effectif), &Cumuls::vides(2026)).unwrap();
    assert!(b
        .references
        .iter()
        .any(|x| x.code == "smic_horaire" && x.version.starts_with("v-")));
    assert!(
        b.references.windows(2).all(|w| w[0] < w[1]),
        "références triées, sans doublon"
    );
}
