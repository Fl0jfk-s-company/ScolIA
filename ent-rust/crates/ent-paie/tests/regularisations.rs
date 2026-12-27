//! Une preuve par correction du calcul (contrôle de la paie du 24/12/2026). Valeurs d'ESSAI du référentiel.

use ent_paie::*;

include!("reference/cas_generes.rs");

fn mois(m: u32) -> Periode {
    Periode {
        annee: 2026,
        mois: m,
    }
}

fn simple(pop: Population, base: i64, m: u32) -> Entrees {
    Entrees::simple("s", mois(m), pop, base)
}

fn calc(e: &Entrees, c: &Cumuls) -> Bulletin {
    calculer(e, &referentiel(30), c).unwrap()
}

fn somme(b: &Bulletin, prefixe: &str) -> (i64, i64) {
    b.lignes
        .iter()
        .filter(|l| l.rubrique.starts_with(prefixe))
        .fold((0, 0), |a, l| {
            (a.0 + l.montant_sal_centimes, a.1 + l.montant_pat_centimes)
        })
}

#[test]
fn plafond_regularise_progressivement() {
    // 3 000 euros en janvier (sous le plafond de 4 005), 6 000 en février : l'assiette plafonnée de février rattrape le reliquat.
    let b1 = calc(
        &simple(Population::NonCadre, 300_000, 1),
        &Cumuls::vides(2026),
    );
    let b2 = calc(&simple(Population::NonCadre, 600_000, 2), &b1.cumuls);
    assert_eq!(b1.assiette_plafonnee_centimes, 300_000);
    assert_eq!(b2.assiette_plafonnee_centimes, 801_000 - 300_000);
    // L'inverse : un mois au-dessus du plafond puis un mois bas, la tranche 2 déjà cotisée est reprise.
    let h1 = calc(
        &simple(Population::NonCadre, 600_000, 1),
        &Cumuls::vides(2026),
    );
    let h2 = calc(&simple(Population::NonCadre, 100_000, 2), &h1.cumuls);
    assert_eq!(h2.assiette_plafonnee_centimes, 700_000 - 400_500);
    assert!(somme(&h2, "retraite_complementaire_t2").0 < 0);
}

#[test]
fn plafond_prorata_des_absences_non_remunerees() {
    assert_eq!(prorata_plafond(30, 30, 0), 1_000_000);
    assert_eq!(prorata_plafond(30, 30, 15), 500_000);
    assert_eq!(prorata_plafond(31, 31, 31), 1);
    let mut e = simple(Population::NonCadre, 600_000, 4);
    e.prorata_plafond_pm = prorata_plafond(30, 30, 15);
    assert_eq!(
        calc(&e, &Cumuls::vides(2026)).assiette_plafonnee_centimes,
        200_250
    );
}

#[test]
fn reduction_generale_regularisee_et_part_retraite() {
    let b1 = calc(
        &simple(Population::NonCadre, 182_304, 1),
        &Cumuls::vides(2026),
    );
    let red1 = -somme(&b1, "reduction_generale").1;
    let aa = -somme(&b1, "reduction_generale_retraite").1;
    assert!(red1 > 0);
    assert_eq!(
        aa,
        montant::rapport(b1.cumuls.get("reg_rgdu"), 60_100, 398_100)
    );
    // Un mois très élevé ensuite : la rémunération cumulée dépasse 3 SMIC cumulés, la réduction de janvier est reprise.
    let b2 = calc(&simple(Population::NonCadre, 1_500_000, 2), &b1.cumuls);
    assert_eq!(-somme(&b2, "reduction_generale").1, -red1);
    assert_eq!(b2.cumuls.get("reg_rgdu"), 0);
}

#[test]
fn prevoyance_patronale_hors_net_imposable() {
    let mut e = simple(Population::NonCadre, 250_000, 3);
    e.couvert_prevoyance = true;
    e.couvert_mutuelle = true;
    let b = calc(&e, &Cumuls::vides(2026));
    let nd = somme(&b, "csg_non_deductible").0 + somme(&b, "crds").0;
    assert_eq!(
        b.net_imposable_centimes,
        b.net_social_centimes + nd + somme(&b, "mutuelle").1
    );
}

#[test]
fn apprentis_et_stagiaires_exoneres_d_impot_jusqu_au_plafond_annuel() {
    let b = calc(
        &simple(Population::Apprenti, 180_000, 3),
        &Cumuls::vides(2026),
    );
    assert_eq!(b.net_imposable_centimes, 0);
    assert_eq!(b.pas_centimes, 0);
    // Plafond presque consommé : seul l'excédent est imposable.
    let mut c = Cumuls::vides(2026);
    c.valeurs
        .insert("exoneration_ir_apprenti".into(), 2_187_600 - 100_000);
    let b2 = calc(&simple(Population::Apprenti, 180_000, 12), &c);
    assert_eq!(
        b2.net_imposable_centimes,
        b.cumuls.get("exoneration_ir_apprenti") - 100_000
    );
    let s = calc(
        &simple(Population::StagiaireGratifie, 120_000, 3),
        &Cumuls::vides(2026),
    );
    assert_eq!(s.net_imposable_centimes, 0);
}

#[test]
fn apprenti_sous_contrat_anterieur_a_mars_2025() {
    let mut r = referentiel(30);
    r.inserer("apprenti_seuil_smic", "", 500_000, "v-50");
    let mut e = simple(Population::Apprenti, 165_000, 3);
    let nouveau = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
    assert!(somme(&nouveau, "csg").0 > 0);
    e.apprentissage_avant_mars_2025 = true;
    let ancien = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
    assert_eq!(somme(&ancien, "csg").0 + somme(&ancien, "crds").0, 0);
    assert!(ancien.total_cotisations_sal_centimes < nouveau.total_cotisations_sal_centimes);
}

#[test]
fn bulletin_relu_sans_recalcul() {
    let e = simple(Population::Cadre, 500_000, 3);
    let r = referentiel(30);
    let b = calculer(&e, &r, &Cumuls::vides(2026)).unwrap();
    // Lignes rendues par la base dans un autre ordre : la relecture n'a besoin ni du moteur ni du référentiel.
    let mut conserve = b.clone();
    conserve.lignes.reverse();
    conserve.references.reverse();
    assert_eq!(reconstituer(conserve.clone()).unwrap(), b);
    conserve.lignes[0].montant_sal_centimes += 1;
    assert!(reconstituer(conserve).is_err());
}

#[test]
fn taxe_sur_les_salaires_assiette() {
    assert_eq!(
        taxes::assiette_bulletin(200_000, 3_000, 0, 17_500, false),
        203_000
    );
    assert_eq!(taxes::assiette_bulletin(100_000, 0, 0, 17_500, true), 0);
    assert_eq!(
        taxes::assiette_bulletin(150_000, 0, 39_300, 17_500, true),
        40_000
    );
}
