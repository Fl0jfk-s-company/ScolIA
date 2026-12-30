//! Le calcul : une **fonction pure** (variables arrêtées, contrat, référentiel à date, cumuls) → bulletin (§34.3, R-RH51).
//! Mêmes entrées, même bulletin, au centime, aujourd'hui comme dans dix ans : aucun flottant, aucune horloge, aucun aléa.
//!
//! Ordre : brut (base, absences, maintien, ancienneté, primes, heures majorées, avantages) → assiettes (plafonnée, tranche 2,
//! chômage, CSG) → cotisations → réductions (heures supplémentaires, réduction générale) → CSG et CRDS → net social → net
//! imposable → prélèvement à la source → retenues → net à payer → coût employeur.
//!
//! Règles de lecture ([NV] = à faire valider par l'expert paie et le juriste, K-RH10, avant la bascule) :
//! * arrondi au centime « demi vers l'extérieur », ligne par ligne ;
//! * maladie et allocations familiales employeur : **taux unique** depuis le 01/01/2026 (LFSS 2025, art. 18 : taux réduits supprimés,
//!   fondus dans la réduction générale) ; avant 2026, seuils des taux réduits appréciés sur le mois ;
//! * **régularisation progressive** (plafond : CSS, art. R242-2) : assiettes plafonnées, tranche 2, chômage, APEC, CET et
//!   abattement CSG calculés sur le cumul de l'année (rémunérations et plafonds) moins ce qui l'a déjà été ; les cumuls
//!   `reg_*` portent ce suivi (une reprise en cours d'année les fournit, sinon la régularisation repart du premier mois calculé) ;
//! * réduction générale (RGDU) : **régularisation progressive** sur les cumuls de l'année ; SMIC propre à la réduction
//!   (`rgdu_smic_horaire` : celui du 1er janvier, toute l'année 2026), augmenté des heures supplémentaires et complémentaires ;
//!   rémunération = **tout** le brut soumis, majorations comprises ; part retraite complémentaire limitée à
//!   `rgdu_retraite_compl_max` et ventilée sur sa propre rubrique (montant × 6,01 % / coefficient maximal) ;
//! * réduction plafonnée aux cotisations patronales qu'elle couvre (maladie, vieillesse, allocations, FNAL, CSA, chômage, retraite
//!   complémentaire et CEG, AT/MP dans la limite de `rgdu_at_mp_max` de la rémunération) [NV] ; prévoyance sur la tranche 1 [NV] ;
//! * heures d'absence au-delà de l'horaire du contrat (mois de 23 jours ouvrés) : la retenue s'arrête au salaire de base ;
//! * heures supplémentaires exonérées d'impôt : montant **net**, brut des heures moins la quote-part (brut des heures / brut
//!   total) des cotisations et CSG déductibles, appliquée au mois [NV] ;
//! * apprenti : cotisations salariales et CSG sur la part du brut au-delà du seuil (en part du SMIC) ; contrat antérieur au
//!   1er mars 2025 : seuil `apprenti_seuil_smic_anterieur` et aucune CSG ni CRDS ; stagiaire : cotisations (hors chômage,
//!   retraite complémentaire, prévoyance) et CSG sur la part au-delà de la franchise [NV] ;
//! * net imposable : la part patronale de la complémentaire santé est réintégrée, **pas** celle de la prévoyance (CGI, art. 83,
//!   1° quater ; son dépassement du plafond de déduction n'est pas calculé) ; apprentis et stagiaires : exonérés jusqu'à
//!   `exoneration_ir_apprenti_plafond` par an (CGI, art. 81 bis) ;
//! * net social = brut moins toutes les retenues salariales (CSG et CRDS, prévoyance et complémentaire santé comprises) [NV].

use crate::catalogue as rub;
use crate::empreinte::sha256_hex;
use crate::montant::{pm_de, rapport, UN};
use crate::referentiel::{Lecteur, ReferenceUtilisee, Referentiel};
use crate::types::*;

const MAX_MONTANT: i64 = 10_000_000_000;

fn invalide(m: &str) -> ErreurCalcul {
    ErreurCalcul::EntreeInvalide(m.to_string())
}

fn code_ok(c: &str) -> bool {
    (3..=40).contains(&c.len())
        && c.chars()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}

pub fn valider(e: &Entrees) -> Result<(), ErreurCalcul> {
    if e.salarie.is_empty() || e.salarie.len() > 64 || e.salarie.chars().any(char::is_control) {
        return Err(invalide("identifiant du salarié : 1 à 64 caractères"));
    }
    if !(1..=12).contains(&e.periode.mois) || !(2000..=2200).contains(&e.periode.annee) {
        return Err(invalide("période hors bornes"));
    }
    if !(1..=30_000).contains(&e.contrat_heures_centiemes) {
        return Err(invalide("heures du contrat : 0,01 à 300 h par mois"));
    }
    for (nom, v) in [
        ("salaire de base", e.salaire_base_centimes),
        ("maintien", e.maintien_centimes),
        ("avantages en nature", e.avantages_nature_centimes),
        (
            "indemnités non soumises",
            e.indemnites_non_soumises_centimes,
        ),
        ("acomptes", e.acomptes_centimes),
        ("saisies", e.saisies_centimes),
    ] {
        if !(0..=MAX_MONTANT).contains(&v) {
            return Err(invalide(&format!("{nom} hors bornes")));
        }
    }
    for p in [e.prorata_presence_pm, e.prorata_plafond_pm] {
        if !(1..=UN).contains(&p) {
            return Err(invalide("proratisation : ]0 ; 1]"));
        }
    }
    if e.absences.len() > 50
        || e.heures_supplementaires.len() > 20
        || e.heures_complementaires.len() > 20
        || e.primes.len() > 50
    {
        return Err(invalide("trop de lignes de variables"));
    }
    for a in &e.absences {
        if !(0..=30_000).contains(&a.heures_centiemes) {
            return Err(invalide("heures d'absence hors bornes"));
        }
    }
    for h in e
        .heures_supplementaires
        .iter()
        .chain(&e.heures_complementaires)
    {
        if !(0..=30_000).contains(&h.heures_centiemes) || !(0..=UN).contains(&h.majoration_pm) {
            return Err(invalide("heures majorées hors bornes"));
        }
    }
    let mut vus = std::collections::BTreeSet::new();
    for p in &e.primes {
        if !code_ok(&p.code) || !(0..=MAX_MONTANT).contains(&p.montant_centimes) {
            return Err(invalide("prime : code ou montant invalide"));
        }
        if !vus.insert(p.code.clone()) {
            return Err(invalide("prime en double"));
        }
    }
    if e.taux_pas_pm.is_some_and(|t| !(0..=500_000).contains(&t)) {
        return Err(invalide("taux de prélèvement à la source : 0 à 50 %"));
    }
    if e.anciennete_annees > 80 {
        return Err(invalide("ancienneté hors bornes"));
    }
    Ok(())
}

/// Proratisation du plafond d'un mois (CSS, art. R242-2), en millionièmes : jours calendaires employés moins les jours
/// d'absence non rémunérée, sur les jours du mois. Jamais nul (le moteur exige ]0 ; 1]) : un mois entier non payé rend 1.
pub fn prorata_plafond(
    jours_mois: u32,
    jours_employes: u32,
    jours_absence_non_remuneree: u32,
) -> i64 {
    let j = i64::from(jours_mois.max(1));
    let e = i64::from(jours_employes).min(j);
    let reste = (e - i64::from(jours_absence_non_remuneree)).max(0);
    crate::montant::rapport(reste, UN, j).clamp(1, UN)
}

/// Assiettes d'une rémunération `x` (plafonnée, tranche 2, totale).
struct Assiettes {
    total: i64,
    t1: i64,
    t2: i64,
}

fn assiettes(x: i64, plafond: i64, t2_max: i64) -> Assiettes {
    let total = x.max(0);
    Assiettes {
        total,
        t1: total.min(plafond),
        t2: (total - plafond).clamp(0, t2_max),
    }
}

struct Sortie {
    lignes: Vec<Ligne>,
}

impl Sortie {
    fn gain(&mut self, rubrique: &str, ordre_sup: u32, base: i64, taux: Option<i64>, montant: i64) {
        self.lignes.push(Ligne {
            ordre: rub::ordre(rubrique).unwrap_or(999) * 100 + ordre_sup,
            rubrique: rubrique.to_string(),
            nature: Nature::Gain,
            base_centimes: base,
            taux_sal_pm: taux,
            taux_pat_pm: None,
            montant_sal_centimes: montant,
            montant_pat_centimes: 0,
        });
    }

    fn ligne(
        &mut self,
        rubrique: &str,
        nature: Nature,
        base_sal: i64,
        base_pat: i64,
        taux_sal: Option<i64>,
        taux_pat: Option<i64>,
    ) {
        let ms = taux_sal.map_or(0, |t| pm_de(base_sal, t));
        let mp = taux_pat.map_or(0, |t| pm_de(base_pat, t));
        self.push(
            rubrique,
            nature,
            if base_pat.abs() > base_sal.abs() {
                base_pat
            } else {
                base_sal
            },
            taux_sal,
            taux_pat,
            ms,
            mp,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        rubrique: &str,
        nature: Nature,
        base: i64,
        taux_sal: Option<i64>,
        taux_pat: Option<i64>,
        ms: i64,
        mp: i64,
    ) {
        if ms == 0 && mp == 0 {
            return;
        }
        self.lignes.push(Ligne {
            ordre: rub::ordre(rubrique).unwrap_or(999) * 100,
            rubrique: rubrique.to_string(),
            nature,
            base_centimes: base,
            taux_sal_pm: taux_sal,
            taux_pat_pm: taux_pat,
            montant_sal_centimes: ms,
            montant_pat_centimes: mp,
        });
    }

    fn sal(&self, rubriques: &[&str]) -> i64 {
        self.lignes
            .iter()
            .filter(|l| rubriques.contains(&l.rubrique.as_str()))
            .map(|l| l.montant_sal_centimes)
            .sum()
    }

    fn pat(&self, rubriques: &[&str]) -> i64 {
        self.lignes
            .iter()
            .filter(|l| rubriques.contains(&l.rubrique.as_str()))
            .map(|l| l.montant_pat_centimes)
            .sum()
    }
}

/// Palier de la grille de taux neutre : le taux du plus haut seuil (en euros) inférieur ou égal à la base.
fn taux_grille_neutre(l: &Lecteur<'_>, base_centimes: i64) -> i64 {
    let mut seuils: Vec<i64> = l
        .cles("grille_neutre_pas")
        .iter()
        .filter_map(|c| c.parse::<i64>().ok())
        .collect();
    seuils.sort_unstable();
    let euros = base_centimes.max(0) / 100;
    let choisi = seuils
        .iter()
        .rev()
        .find(|s| **s <= euros)
        .copied()
        .unwrap_or(0);
    l.val("grille_neutre_pas", &choisi.to_string())
}

/// Taux de la prime d'ancienneté : celui du plus haut palier (en années) atteint ; 0 sans palier atteint.
fn taux_anciennete(l: &Lecteur<'_>, annees: u32) -> i64 {
    let mut paliers: Vec<u32> = l
        .cles("ccn_prime_anciennete")
        .iter()
        .filter_map(|c| c.parse::<u32>().ok())
        .collect();
    paliers.sort_unstable();
    match paliers.iter().rev().find(|p| **p <= annees) {
        Some(p) => l.val("ccn_prime_anciennete", &p.to_string()),
        None => 0,
    }
}

/// Taux employeur « à seuil » (maladie, allocations familiales) : unique depuis 2026 (LFSS 2025, art. 18).
fn taux_selon_seuil(
    l: &Lecteur<'_>,
    annee: i32,
    remuneration: i64,
    smic_mensuel: i64,
    seuil: &str,
    taux_reduit: &str,
    taux_plein: &str,
) -> i64 {
    if annee < 2026 && remuneration <= pm_de(smic_mensuel, l.val(seuil, "")) {
        l.val(taux_reduit, "")
    } else {
        l.val(taux_plein, "")
    }
}

pub fn calculer(
    e: &Entrees,
    referentiel: &Referentiel,
    cumuls: &Cumuls,
) -> Result<Bulletin, ErreurCalcul> {
    valider(e)?;
    if cumuls.annee != e.periode.annee {
        return Err(ErreurCalcul::CumulsAutreAnnee {
            attendu: e.periode.annee,
            recu: cumuls.annee,
        });
    }
    let l = Lecteur::new(referentiel);
    let mut s = Sortie { lignes: Vec::new() };
    let stagiaire = e.population == Population::StagiaireGratifie;
    let apprenti = e.population == Population::Apprenti;
    let cadre = e.population == Population::Cadre;
    let base = e.salaire_base_centimes;
    let ch = e.contrat_heures_centiemes;

    // ---- 1. Brut ------------------------------------------------------------------------------------------------------
    let base_prorata = pm_de(base, e.prorata_presence_pm);
    s.gain(rub::SALAIRE_BASE, 0, base_prorata, None, base_prorata);
    let mut h_abs = 0i64;
    // La retenue cumulée ne dépasse jamais le salaire de base du mois.
    let mut reste_retenue = base_prorata.max(0);
    for nature in [
        NatureAbsence::NonRemuneree,
        NatureAbsence::Arret,
        NatureAbsence::Conge,
    ] {
        let h: i64 = e
            .absences
            .iter()
            .filter(|a| a.nature == nature)
            .map(|a| a.heures_centiemes)
            .sum();
        if h > 0 {
            h_abs += h;
            let retenue = rapport(base, h, ch).min(reste_retenue);
            reste_retenue -= retenue;
            s.gain(nature.code(), 0, h, None, -retenue);
        }
    }
    if e.maintien_centimes > 0 {
        s.gain(rub::MAINTIEN, 0, 0, None, e.maintien_centimes);
    }
    if !stagiaire {
        let t = taux_anciennete(&l, e.anciennete_annees);
        if t > 0 {
            s.gain(
                rub::PRIME_ANCIENNETE,
                0,
                base_prorata,
                Some(t),
                pm_de(base_prorata, t),
            );
        }
    }
    let mut primes_non_soumises = 0i64;
    // Indemnité de rupture supra-légale exonérée de cotisations mais pas de CSG, et assiette de la contribution patronale.
    let mut csg_seule = 0i64;
    let mut assiette_contribution = 0i64;
    let mut primes: Vec<&Prime> = e.primes.iter().collect();
    primes.sort_by(|a, b| a.code.cmp(&b.code));
    for (i, p) in primes.iter().enumerate() {
        if p.montant_centimes == 0 {
            continue;
        }
        if p.code == rub::PRIME_ASSIETTE_CONTRIBUTION_RUPTURE {
            // Ce n'est pas une somme versée : seulement la base de la contribution.
            assiette_contribution = p.montant_centimes;
        } else if p.soumise {
            s.gain(
                &format!("{}{}", rub::PRIME_PREFIXE, p.code),
                i as u32,
                0,
                None,
                p.montant_centimes,
            );
        } else {
            primes_non_soumises += p.montant_centimes;
            if p.code == rub::PRIME_RUPTURE_CSG_SEULE {
                csg_seule = p.montant_centimes;
            }
        }
    }
    let mut hs_total = 0i64; // montant des heures supplémentaires et complémentaires
    let mut h_majorees = 0i64;
    let mut h_sup = 0i64;
    for (rubrique, liste, sup) in [
        (rub::HEURES_SUP, &e.heures_supplementaires, true),
        (rub::HEURES_COMPL, &e.heures_complementaires, false),
    ] {
        for (i, h) in liste.iter().enumerate() {
            if h.heures_centiemes == 0 {
                continue;
            }
            let montant = rapport(base, h.heures_centiemes * (UN + h.majoration_pm), ch * UN);
            s.gain(
                rubrique,
                i as u32,
                h.heures_centiemes,
                Some(h.majoration_pm),
                montant,
            );
            hs_total += montant;
            h_majorees += h.heures_centiemes;
            if sup {
                h_sup += h.heures_centiemes;
            }
        }
    }
    if e.avantages_nature_centimes > 0 {
        s.gain(
            rub::AVANTAGES_NATURE,
            0,
            0,
            None,
            e.avantages_nature_centimes,
        );
    }
    let brut: i64 = s.lignes.iter().map(|x| x.montant_sal_centimes).sum();

    // ---- 2. Heures rémunérées, SMIC du mois, plafond ----------------------------------------------------------------------
    let h_presence = rapport(ch, e.prorata_presence_pm, UN);
    let heures_remunerees = (h_presence - h_abs).max(0) + h_majorees;
    let smic_horaire = l.val("smic_horaire", "");
    let smic_mensuel = rapport(smic_horaire, heures_remunerees, 100);
    let pss = l.val("plafond_ss_mensuel", "");
    let plafond = pm_de(pss, e.prorata_plafond_pm);

    // Rémunérations soumises : salariale et patronale (apprenti, stagiaire).
    let ancien_apprenti = apprenti && e.apprentissage_avant_mars_2025;
    let (brut_sal, brut_pat) = if stagiaire {
        let franchise = pm_de(
            rapport(l.val("plafond_ss_horaire", ""), heures_remunerees, 100),
            l.val("stagiaire_taux_franchise", ""),
        );
        let exces = (brut - franchise).max(0);
        (exces, exces)
    } else if apprenti {
        let code = if ancien_apprenti {
            "apprenti_seuil_smic_anterieur"
        } else {
            "apprenti_seuil_smic"
        };
        let seuil = pm_de(smic_mensuel, l.val(code, ""));
        ((brut - seuil).max(0), brut.max(0))
    } else {
        (brut.max(0), brut.max(0))
    };
    // Régularisation progressive : cumul de l'année moins ce qui a déjà été soumis (t1, chômage : jamais négatifs ; t2 et CET
    // peuvent l'être, c'est la régularisation).
    let multiple_t2 = l.val("pss_multiple_t2", "") - UN;
    let prec_plafond = cumuls.get("reg_plafond");
    let prec_sal = cumuls.get("reg_rem_sal");
    let prec_pat = cumuls.get("reg_rem_pat");
    let cum_plafond = prec_plafond + plafond;
    let cum_sal = prec_sal + brut_sal;
    let cum_pat = prec_pat + brut_pat;
    let du_mois = |prec: i64, cum: i64, total: i64| {
        let p = assiettes(prec, prec_plafond, pm_de(prec_plafond, multiple_t2));
        let c = assiettes(cum, cum_plafond, pm_de(cum_plafond, multiple_t2));
        Assiettes {
            total,
            t1: c.t1 - p.t1,
            t2: c.t2 - p.t2,
        }
    };
    let a_sal = du_mois(prec_sal, cum_sal, brut_sal);
    let a_pat = du_mois(prec_pat, cum_pat, brut_pat);
    let hors_stagiaire = !stagiaire;
    let multiple_chomage = l.val("pss_multiple_chomage", "");
    let borne = |prec: i64, cum: i64, multiple: i64| {
        cum.min(pm_de(cum_plafond, multiple)) - prec.min(pm_de(prec_plafond, multiple))
    };
    let chomage_sal_base = borne(prec_sal, cum_sal, multiple_chomage);
    let chomage_pat_base = borne(prec_pat, cum_pat, multiple_chomage);
    let cet_base = |prec: i64, cum: i64| {
        let due = |x: i64, p: i64| {
            if x > p {
                x.min(p + pm_de(p, multiple_t2))
            } else {
                0
            }
        };
        due(cum, cum_plafond) - due(prec, prec_plafond)
    };
    let effectif = l.val("effectif_moyen", "");

    // ---- 3. Cotisations ---------------------------------------------------------------------------------------------------
    let a_regulariser = prec_sal > prec_plafond || prec_pat > prec_plafond;
    if brut_pat > 0 || brut_sal > 0 || a_regulariser {
        // Maladie : taux unique depuis 2026 ; avant, taux réduit jusqu'au seuil (en part du SMIC).
        let t = taux_selon_seuil(
            &l,
            e.periode.annee,
            a_pat.total,
            smic_mensuel,
            "seuil_maladie_pat_smic",
            "taux_maladie_pat",
            "taux_maladie_pat_haut",
        );
        s.ligne(
            rub::MALADIE,
            Nature::Cotisation,
            0,
            a_pat.total,
            None,
            Some(t),
        );
        s.ligne(
            rub::VIEILLESSE_PLAFONNEE,
            Nature::Cotisation,
            a_sal.t1,
            a_pat.t1,
            Some(l.val("taux_vieillesse_plafonnee_sal", "")),
            Some(l.val("taux_vieillesse_plafonnee_pat", "")),
        );
        s.ligne(
            rub::VIEILLESSE_DEPLAFONNEE,
            Nature::Cotisation,
            a_sal.total,
            a_pat.total,
            Some(l.val("taux_vieillesse_deplafonnee_sal", "")),
            Some(l.val("taux_vieillesse_deplafonnee_pat", "")),
        );
        let t = taux_selon_seuil(
            &l,
            e.periode.annee,
            a_pat.total,
            smic_mensuel,
            "seuil_allocations_familiales_smic",
            "taux_allocations_familiales_pat",
            "taux_allocations_familiales_pat_haut",
        );
        s.ligne(
            rub::ALLOCATIONS_FAMILIALES,
            Nature::Cotisation,
            0,
            a_pat.total,
            None,
            Some(t),
        );
        s.ligne(
            rub::AT_MP,
            Nature::Cotisation,
            0,
            a_pat.total,
            None,
            Some(l.val("taux_at_mp", "")),
        );
        if effectif < l.val("seuil_effectif_50", "") {
            s.ligne(
                rub::FNAL,
                Nature::Cotisation,
                0,
                a_pat.t1,
                None,
                Some(l.val("taux_fnal_moins_50", "")),
            );
        } else {
            s.ligne(
                rub::FNAL,
                Nature::Cotisation,
                0,
                a_pat.total,
                None,
                Some(l.val("taux_fnal_50_et_plus", "")),
            );
        }
        s.ligne(
            rub::CSA,
            Nature::Cotisation,
            0,
            a_pat.total,
            None,
            Some(l.val("taux_csa", "")),
        );
        if effectif >= l.val("seuil_effectif_11", "") {
            s.ligne(
                rub::VERSEMENT_MOBILITE,
                Nature::Cotisation,
                0,
                a_pat.total,
                None,
                Some(l.val("versement_mobilite_taux", "")),
            );
        }
        if hors_stagiaire {
            let chomage_pat = chomage_pat_base;
            s.ligne(
                rub::CHOMAGE,
                Nature::Cotisation,
                0,
                chomage_pat,
                None,
                Some(l.val("taux_chomage_pat", "")),
            );
            s.ligne(
                rub::AGS,
                Nature::Cotisation,
                0,
                chomage_pat,
                None,
                Some(l.val("taux_ags_pat", "")),
            );
            for (code, cle, bs, bp) in [
                (rub::RETRAITE_T1, "t1", a_sal.t1, a_pat.t1),
                (rub::RETRAITE_T2, "t2", a_sal.t2, a_pat.t2),
                (rub::CEG_T1, "ceg_t1", a_sal.t1, a_pat.t1),
                (rub::CEG_T2, "ceg_t2", a_sal.t2, a_pat.t2),
            ] {
                s.ligne(
                    code,
                    Nature::Cotisation,
                    bs,
                    bp,
                    Some(l.val("taux_retraite_compl_sal", cle)),
                    Some(l.val("taux_retraite_compl_pat", cle)),
                );
            }
            // CET : due sur la rémunération qui dépasse le plafond (cumul de l'année), assiette tranches 1 et 2.
            let cet_s = cet_base(prec_sal, cum_sal);
            let cet_p = cet_base(prec_pat, cum_pat);
            s.ligne(
                rub::CET,
                Nature::Cotisation,
                cet_s,
                cet_p,
                Some(l.val("taux_retraite_compl_sal", "cet")),
                Some(l.val("taux_retraite_compl_pat", "cet")),
            );
            if cadre {
                s.ligne(
                    rub::APEC,
                    Nature::Cotisation,
                    chomage_sal_base,
                    chomage_pat_base,
                    Some(l.val("taux_apec_sal", "")),
                    Some(l.val("taux_apec_pat", "")),
                );
            }
            if e.couvert_prevoyance {
                let cle = if cadre { "cadre" } else { "non_cadre" };
                s.ligne(
                    rub::PREVOYANCE,
                    Nature::Cotisation,
                    a_sal.t1,
                    a_pat.t1,
                    Some(l.val("prevoyance_taux_sal", cle)),
                    Some(l.val("prevoyance_taux_pat", cle)),
                );
            }
        }
        if e.couvert_mutuelle && hors_stagiaire {
            let ms = l.val("mutuelle_montant_sal", "");
            let mp = l.val("mutuelle_part_pat", "");
            s.push(rub::MUTUELLE, Nature::Cotisation, 0, None, None, ms, mp);
        }
        s.ligne(
            rub::FORMATION,
            Nature::Cotisation,
            0,
            a_pat.total,
            None,
            Some(if effectif < l.val("seuil_effectif_11", "") {
                l.val("taux_formation_moins_11", "")
            } else {
                l.val("taux_formation_11_et_plus", "")
            }),
        );
        s.ligne(
            rub::DIALOGUE_SOCIAL,
            Nature::Cotisation,
            0,
            a_pat.total,
            None,
            Some(l.val("taux_dialogue_social", "")),
        );
        if e.cdd {
            s.ligne(
                rub::CPF_CDD,
                Nature::Cotisation,
                0,
                a_pat.total,
                None,
                Some(l.val("taux_cpf_cdd", "")),
            );
        }
    }

    // ---- 4. Réductions ------------------------------------------------------------------------------------------------------
    if hs_total > 0 && hors_stagiaire {
        let plafond_red = s.sal(&[
            rub::VIEILLESSE_PLAFONNEE,
            rub::VIEILLESSE_DEPLAFONNEE,
            rub::RETRAITE_T1,
            rub::RETRAITE_T2,
            rub::CEG_T1,
            rub::CEG_T2,
            rub::CET,
        ]);
        let red = pm_de(hs_total, l.val("hs_reduction_sal_taux", "")).min(plafond_red);
        s.push(
            rub::REDUCTION_HS_SAL,
            Nature::Reduction,
            hs_total,
            None,
            None,
            -red,
            0,
        );
    }
    let seuil_rgdu = l.val("rgdu_seuil_smic", "");
    // SMIC de la réduction générale : paramètre distinct du SMIC en vigueur (gelé au 1er janvier).
    let smic_rgdu = rapport(l.val("rgdu_smic_horaire", ""), heures_remunerees, 100);
    let rem_rgdu = brut_pat.max(0);
    // Régularisation progressive : coefficient sur les cumuls de l'année, moins les réductions déjà accordées.
    let (mut rgdu_smic, mut rgdu_rem, mut rgdu_cap, mut rgdu_mois, mut rgdu_aa_mois) =
        (0, 0, 0, 0, 0);
    if hors_stagiaire {
        rgdu_smic = smic_rgdu;
        rgdu_rem = rem_rgdu;
        let retraite = s.pat(&[rub::RETRAITE_T1, rub::RETRAITE_T2, rub::CEG_T1, rub::CEG_T2]);
        rgdu_cap = s.pat(&[
            rub::MALADIE,
            rub::VIEILLESSE_PLAFONNEE,
            rub::VIEILLESSE_DEPLAFONNEE,
            rub::ALLOCATIONS_FAMILIALES,
            rub::FNAL,
            rub::CSA,
            rub::CHOMAGE,
        ]) + s
            .pat(&[rub::AT_MP])
            .min(pm_de(rem_rgdu, l.val("rgdu_at_mp_max", "")));
        if retraite != 0 {
            rgdu_cap += retraite.min(pm_de(rem_rgdu, l.val("rgdu_retraite_compl_max", "")));
        }
        let cum_smic = cumuls.get("reg_smic_rgdu") + rgdu_smic;
        let cum_rem = cumuls.get("reg_rem_rgdu") + rgdu_rem;
        let cum_cap = cumuls.get("reg_rgdu_cap") + rgdu_cap;
        let prec = cumuls.get("reg_rgdu");
        let prec_aa = cumuls.get("reg_rgdu_aa");
        let mut cible = 0;
        let mut cible_aa = 0;
        let mut coef_rgdu = 0;
        if cum_smic > 0 && cum_rem > 0 && cum_rem < pm_de(cum_smic, seuil_rgdu) {
            let tmin = l.val("rgdu_tmin", "");
            let tdelta = if effectif < l.val("seuil_effectif_50", "") {
                l.val("rgdu_tdelta_moins_50", "")
            } else {
                l.val("rgdu_tdelta_50_et_plus", "")
            };
            let puissance = l.val("rgdu_puissance", "");
            // Coefficient exact en virgule fixe (10^18), puis arrondi au dix-millième : aucun arrondi intermédiaire.
            let fixe = crate::montant::ECHELLE_FIXE;
            let ratio_fp =
                seuil_rgdu as i128 * cum_smic as i128 * (fixe / UN as i128) / cum_rem as i128;
            let x_fp = ((ratio_fp - fixe) / 2).clamp(0, fixe);
            let pw_fp = crate::montant::puissance_fixe(x_fp, puissance);
            let exact_fp = tmin as i128 * fixe + tdelta as i128 * pw_fp; // en millionièmes × 10^18
            coef_rgdu = crate::montant::arrondi_div(exact_fp, fixe * 100) as i64 * 100;
            cible = pm_de(cum_rem, coef_rgdu).min(cum_cap).max(0);
            if cible > 0 {
                cible_aa =
                    rapport(cible, l.val("rgdu_retraite_compl_max", ""), tmin + tdelta).min(cible);
            }
        }
        rgdu_mois = cible - prec;
        rgdu_aa_mois = cible_aa - prec_aa;
        let taux = (coef_rgdu > 0).then_some(coef_rgdu);
        s.push(
            rub::RGDU,
            Nature::Reduction,
            rem_rgdu,
            None,
            taux,
            0,
            -(rgdu_mois - rgdu_aa_mois),
        );
        s.push(
            rub::RGDU_RETRAITE,
            Nature::Reduction,
            rem_rgdu,
            None,
            taux,
            0,
            -rgdu_aa_mois,
        );
    }

    if assiette_contribution > 0 {
        s.ligne(
            rub::CONTRIBUTION_RUPTURE,
            Nature::Cotisation,
            0,
            assiette_contribution,
            None,
            Some(l.val("contribution_rupture_taux", "")),
        );
    }

    // ---- 5. CSG et CRDS -----------------------------------------------------------------------------------------------------
    let reintegre_csg = s.pat(&[rub::PREVOYANCE, rub::MUTUELLE]);
    // Impôt : la santé est un complément de rémunération imposable, la prévoyance non.
    let reintegre_ir = s.pat(&[rub::MUTUELLE]);
    let multiple_csg = l.val("pss_multiple_csg", "");
    let abattue = borne(prec_sal, cum_sal, multiple_csg);
    // Apprenti sous contrat antérieur au 1er mars 2025 : exonéré de CSG et de CRDS.
    let assiette_csg = if ancien_apprenti {
        0
    } else {
        pm_de(abattue, UN - l.val("abattement_csg_crds", ""))
            + (brut_sal - abattue)
            + reintegre_csg
            + csg_seule
    };
    s.ligne(
        rub::CSG_DEDUCTIBLE,
        Nature::Cotisation,
        assiette_csg,
        0,
        Some(l.val("taux_csg_deductible", "")),
        None,
    );
    s.ligne(
        rub::CSG_NON_DEDUCTIBLE,
        Nature::Cotisation,
        assiette_csg,
        0,
        Some(l.val("taux_csg_non_deductible", "")),
        None,
    );
    s.ligne(
        rub::CRDS,
        Nature::Cotisation,
        assiette_csg,
        0,
        Some(l.val("taux_crds", "")),
        None,
    );

    // ---- 6. Nets --------------------------------------------------------------------------------------------------------------
    let total_sal: i64 = s
        .lignes
        .iter()
        .filter(|x| matches!(x.nature, Nature::Cotisation | Nature::Reduction))
        .map(|x| x.montant_sal_centimes)
        .sum();
    let total_pat: i64 = s
        .lignes
        .iter()
        .filter(|x| matches!(x.nature, Nature::Cotisation | Nature::Reduction))
        .map(|x| x.montant_pat_centimes)
        .sum();
    let net_social = brut - total_sal;
    let csg_nd_crds = s.sal(&[rub::CSG_NON_DEDUCTIBLE, rub::CRDS]);
    let exo_ir = if hs_total > 0 && hors_stagiaire && brut > 0 {
        let reste =
            (l.val("hs_exoneration_ir_plafond", "") - cumuls.get("exoneration_ir_hs")).max(0);
        // Montant net, « méthode réelle » (notice 2041-AE) : brut des heures moins la quote-part des charges déductibles
        // (cotisations et CSG déductible, nettes des réductions) au prorata du brut.
        let deductibles = total_sal - csg_nd_crds;
        (hs_total - rapport(deductibles, hs_total, brut))
            .max(0)
            .min(reste)
    } else {
        0
    };
    // La CSG déductible payée sur une somme exonérée d'impôt ne vient pas en déduction [NV].
    let csg_ded_exonere = if csg_seule > 0 && !ancien_apprenti {
        pm_de(csg_seule, l.val("taux_csg_deductible", ""))
    } else {
        0
    };
    let imposable = net_social + csg_nd_crds + reintegre_ir - exo_ir + csg_ded_exonere;
    let exo_apprenti = if (apprenti || stagiaire) && imposable > 0 {
        let reste =
            l.val("exoneration_ir_apprenti_plafond", "") - cumuls.get("exoneration_ir_apprenti");
        imposable.min(reste.max(0))
    } else {
        0
    };
    let net_imposable = imposable - exo_apprenti;

    let non_soumis = primes_non_soumises + e.indemnites_non_soumises_centimes;
    if primes_non_soumises > 0 {
        s.lignes.push(Ligne {
            ordre: rub::ordre(rub::NON_SOUMIS_PRIMES).unwrap_or(999) * 100,
            rubrique: rub::NON_SOUMIS_PRIMES.to_string(),
            nature: Nature::NonSoumis,
            base_centimes: 0,
            taux_sal_pm: None,
            taux_pat_pm: None,
            montant_sal_centimes: primes_non_soumises,
            montant_pat_centimes: 0,
        });
    }
    if e.indemnites_non_soumises_centimes > 0 {
        s.lignes.push(Ligne {
            ordre: rub::ordre(rub::NON_SOUMIS_FRAIS).unwrap_or(999) * 100,
            rubrique: rub::NON_SOUMIS_FRAIS.to_string(),
            nature: Nature::NonSoumis,
            base_centimes: 0,
            taux_sal_pm: None,
            taux_pat_pm: None,
            montant_sal_centimes: e.indemnites_non_soumises_centimes,
            montant_pat_centimes: 0,
        });
    }
    if e.avantages_nature_centimes > 0 {
        s.push(
            rub::REPRISE_AVANTAGES,
            Nature::Retenue,
            0,
            None,
            None,
            e.avantages_nature_centimes,
            0,
        );
    }
    let net_avant_pas = net_social - e.avantages_nature_centimes + non_soumis;

    let pas_base = net_imposable.max(0);
    let pas_taux = match e.taux_pas_pm {
        Some(t) => t,
        None => taux_grille_neutre(&l, pas_base),
    };
    let pas = pm_de(pas_base, pas_taux);
    s.push(
        rub::PAS,
        Nature::Retenue,
        pas_base,
        Some(pas_taux),
        None,
        pas,
        0,
    );
    s.push(
        rub::ACOMPTE,
        Nature::Retenue,
        0,
        None,
        None,
        e.acomptes_centimes,
        0,
    );
    s.push(
        rub::SAISIE,
        Nature::Retenue,
        0,
        None,
        None,
        e.saisies_centimes,
        0,
    );
    let net_a_payer = net_avant_pas - pas - e.acomptes_centimes - e.saisies_centimes;
    let cout = brut + non_soumis + total_pat;

    // ---- 7. Cumuls --------------------------------------------------------------------------------------------------------------
    let mut c = cumuls.clone();
    for (k, v) in [
        ("brut", brut),
        ("net_social", net_social),
        ("net_imposable", net_imposable),
        ("pas", pas),
        ("base_plafonnee", a_sal.t1),
        ("heures", heures_remunerees),
        ("heures_sup", h_sup),
        ("exoneration_ir_hs", exo_ir),
        ("exoneration_ir_apprenti", exo_apprenti),
        ("reg_plafond", plafond),
        ("reg_rem_sal", brut_sal),
        ("reg_rem_pat", brut_pat),
        ("reg_smic_rgdu", rgdu_smic),
        ("reg_rem_rgdu", rgdu_rem),
        ("reg_rgdu_cap", rgdu_cap),
        ("reg_rgdu", rgdu_mois),
        ("reg_rgdu_aa", rgdu_aa_mois),
        ("cout_employeur", cout),
    ] {
        *c.valeurs.entry(k.to_string()).or_insert(0) += v;
    }

    let references: Vec<ReferenceUtilisee> = match l.termine() {
        Ok(r) => r,
        Err(m) => return Err(ErreurCalcul::ParametresAbsents(m)),
    };
    s.lignes.sort();
    let mut b = Bulletin {
        salarie: e.salarie.clone(),
        periode: e.periode,
        population: e.population,
        lignes: s.lignes,
        brut_centimes: brut,
        non_soumis_centimes: non_soumis,
        assiette_plafonnee_centimes: a_sal.t1,
        total_cotisations_sal_centimes: total_sal,
        total_cotisations_pat_centimes: total_pat,
        csg_crds_assiette_centimes: assiette_csg,
        net_social_centimes: net_social,
        net_imposable_centimes: net_imposable,
        pas_base_centimes: pas_base,
        pas_taux_pm: pas_taux,
        pas_centimes: pas,
        net_avant_pas_centimes: net_avant_pas,
        net_a_payer_centimes: net_a_payer,
        cout_employeur_centimes: cout,
        heures_remunerees_centiemes: heures_remunerees,
        references,
        cumuls: c,
        empreinte: String::new(),
    };
    b.empreinte = empreinte_de(&b);
    Ok(b)
}

/// Texte canonique du contenu d'un bulletin (hors empreinte) : ordre fixe, entiers en décimal.
fn canonique(b: &Bulletin) -> String {
    let mut t = String::new();
    t.push_str(&format!(
        "{}|{}-{:02}|{}\n",
        b.salarie,
        b.periode.annee,
        b.periode.mois,
        b.population.code()
    ));
    for x in &b.lignes {
        t.push_str(&format!(
            "L|{}|{}|{:?}|{}|{:?}|{:?}|{}|{}\n",
            x.ordre,
            x.rubrique,
            x.nature,
            x.base_centimes,
            x.taux_sal_pm,
            x.taux_pat_pm,
            x.montant_sal_centimes,
            x.montant_pat_centimes
        ));
    }
    t.push_str(&format!(
        "T|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}\n",
        b.brut_centimes,
        b.non_soumis_centimes,
        b.assiette_plafonnee_centimes,
        b.total_cotisations_sal_centimes,
        b.total_cotisations_pat_centimes,
        b.csg_crds_assiette_centimes,
        b.net_social_centimes,
        b.net_imposable_centimes,
        b.pas_base_centimes,
        b.pas_taux_pm,
        b.pas_centimes,
        b.net_avant_pas_centimes,
        b.net_a_payer_centimes,
        b.cout_employeur_centimes,
        b.heures_remunerees_centiemes
    ));
    for r in &b.references {
        t.push_str(&format!(
            "R|{}|{}|{}|{}\n",
            r.code, r.cle, r.valeur, r.version
        ));
    }
    t.push_str(&format!("C|{}", b.cumuls.annee));
    for (k, v) in &b.cumuls.valeurs {
        t.push_str(&format!("|{k}={v}"));
    }
    t
}

pub fn empreinte_de(b: &Bulletin) -> String {
    sha256_hex(canonique(b).as_bytes())
}

/// Relecture d'un bulletin **enregistré** (lignes, totaux, références et cumuls conservés) : aucun recalcul, donc une évolution
/// du moteur ne le rend pas illisible. L'ordre canonique est rétabli et l'empreinte vérifiée (intégrité).
pub fn reconstituer(mut b: Bulletin) -> Result<Bulletin, String> {
    b.lignes.sort();
    b.references.sort();
    if empreinte_de(&b) != b.empreinte {
        return Err("le bulletin conservé ne correspond plus à son empreinte".to_string());
    }
    Ok(b)
}

/// Rejeu (R-RH51) : recalcule avec les mêmes entrées, le même instantané du référentiel et les mêmes cumuls d'entrée, et compare
/// l'empreinte. `Err` : la première différence observable.
pub fn rejouer(
    e: &Entrees,
    referentiel: &Referentiel,
    cumuls_avant: &Cumuls,
    attendu: &Bulletin,
) -> Result<(), String> {
    let b = calculer(e, referentiel, cumuls_avant).map_err(|x| x.to_string())?;
    if empreinte_de(attendu) != attendu.empreinte {
        return Err("le bulletin conservé ne correspond plus à son empreinte".to_string());
    }
    if b.empreinte == attendu.empreinte {
        return Ok(());
    }
    if b.net_a_payer_centimes != attendu.net_a_payer_centimes {
        return Err(format!(
            "net à payer différent : {} au rejeu, {} conservé",
            b.net_a_payer_centimes, attendu.net_a_payer_centimes
        ));
    }
    Err("contenu différent (lignes, références ou cumuls)".to_string())
}
