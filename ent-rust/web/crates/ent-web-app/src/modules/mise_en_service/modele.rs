//! Libellés et calculs de la mise en service, sans vue : testés à part.

use ent_types::mise_en_service::*;
use ent_web_ui::TonEtat;

pub fn etat_prerequis(etat: &str) -> (&'static str, TonEtat) {
    match etat {
        "verifie" => ("Fait", TonEtat::Ok),
        "atteste" => ("Attesté", TonEtat::Ok),
        "deroge" => ("Passé outre", TonEtat::Avertissement),
        _ => ("À faire", TonEtat::Neutre),
    }
}

/// « 5 prêts sur 8 ».
pub fn avancement(p: &[PrerequisVue]) -> String {
    let n = p.iter().filter(|x| x.etat != "manquant").count();
    let s = if n > 1 { "s" } else { "" };
    format!("{n} prêt{s} sur {}", p.len())
}

/// Ce que la personne peut faire d'un point : l'attester, passer outre, retirer sa déclaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Gestes {
    pub attester: bool,
    pub deroger: bool,
    pub retirer: bool,
}

pub fn gestes(p: &PrerequisVue, peut_gerer: bool, peut_ouvrir: bool) -> Gestes {
    let manque = p.etat == "manquant";
    let declare = p.etat == "atteste" || p.etat == "deroge";
    Gestes {
        attester: manque
            && peut_gerer
            && matches!(p.mode.as_str(), "atteste" | "verifie_ou_atteste"),
        deroger: manque && peut_ouvrir && !p.legal && p.mode != "operateur",
        retirer: declare && peut_gerer && p.mode != "operateur",
    }
}

pub fn part(actives: i64, comptes: i64) -> i64 {
    if comptes <= 0 {
        0
    } else {
        actives * 100 / comptes
    }
}

pub fn etat_contrat(code: &str) -> &'static str {
    ETATS_CONTRAT
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Inconnu", |(_, l)| l)
}

pub fn periode_libelle(code: Option<&str>) -> &'static str {
    match code {
        Some("mensuelle") => "par mois",
        Some("trimestrielle") => "par trimestre",
        Some("annuelle") => "par an",
        _ => "",
    }
}

pub fn sous_traitance_libelle(code: &str) -> &'static str {
    match code {
        "signe" => "Signé",
        "en_cours" => "En cours de signature",
        _ => "Pas encore signé",
    }
}

/// Phrase à rappeler en tête d'un écran, la plus importante d'abord.
pub fn bandeau(etat: &EtatModules, chemin: &str) -> Option<String> {
    if etat.lecture_seule {
        return Some("Lecture seule : le contrat de l'établissement est suspendu. Vos données restent consultables.".into());
    }
    let m = module_d_ecran(chemin)?;
    if etat.fermes.iter().any(|f| f == m.code) {
        return Some(format!(
            "Le module « {} » est fermé : lecture seule.",
            m.titre
        ));
    }
    let r = etat.regimes.iter().find(|r| r.code == m.code)?;
    bandeau_regime(&r.regime).map(Into::into)
}

/// Tracé d'un code à photographier : un carré de 1 × 1 par point noir, avec la marge blanche de quatre points exigée.
pub fn trace_code(lignes: &[String]) -> (usize, String) {
    let mut d = String::new();
    for (y, l) in lignes.iter().enumerate() {
        for (x, c) in l.chars().enumerate() {
            if c == '1' {
                d.push_str(&format!("M{} {}h1v1h-1z", x + 4, y + 4));
            }
        }
    }
    (lignes.len() + 8, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(etat: &str, mode: &str, legal: bool) -> PrerequisVue {
        PrerequisVue {
            code: "x".into(),
            libelle: String::new(),
            aide: String::new(),
            etat: etat.into(),
            mode: mode.into(),
            legal,
            lien: None,
            detail: None,
            par: None,
            le: None,
        }
    }

    #[test]
    fn une_obligation_legale_ne_se_contourne_jamais() {
        let g = gestes(&p("manquant", "atteste", true), true, true);
        assert!(g.attester && !g.deroger);
        assert_eq!(
            gestes(&p("manquant", "operateur", true), true, true),
            Gestes::default()
        );
        assert!(gestes(&p("manquant", "verifie", false), true, true).deroger);
        assert!(!gestes(&p("manquant", "verifie", false), true, false).deroger);
        assert_eq!(
            gestes(&p("verifie", "verifie", false), true, true),
            Gestes::default()
        );
        assert!(gestes(&p("deroge", "verifie", false), true, true).retirer);
    }

    #[test]
    fn avancement_et_part() {
        let l = [
            p("verifie", "verifie", false),
            p("manquant", "verifie", false),
        ];
        assert_eq!(avancement(&l), "1 prêt sur 2");
        assert_eq!((part(3, 4), part(0, 0)), (75, 0));
    }

    #[test]
    fn bandeau_selon_l_ecran() {
        let mut e = EtatModules {
            fermes: vec!["cdi".into()],
            regimes: vec![RegimeModule {
                code: "evaluations".into(),
                regime: "doublon".into(),
            }],
            lecture_seule: false,
        };
        assert!(bandeau(&e, "/web/cdi").is_some_and(|b| b.contains("CDI")));
        assert!(bandeau(&e, "/web/evaluations/x").is_some_and(|b| b.starts_with("Doublon")));
        assert!(bandeau(&e, "/web").is_none());
        e.lecture_seule = true;
        assert!(bandeau(&e, "/web").is_some());
    }

    #[test]
    fn code_trace_avec_sa_marge() {
        let (n, d) = trace_code(&["10".into(), "01".into()]);
        assert_eq!((n, d.as_str()), (10, "M4 4h1v1h-1zM5 5h1v1h-1z"));
    }

    #[test]
    fn chaque_etat_de_contrat_a_son_libelle() {
        for (c, _) in ETATS_CONTRAT {
            assert_ne!(etat_contrat(c), "Inconnu");
        }
    }
}
