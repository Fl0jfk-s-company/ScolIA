//! Libellés et calculs de la mise en service, sans vue : testés à part.

use ent_types::activation_lettre::*;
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

/// Écran de notes d'un module en doublon ou en suivi.
pub fn notes_a_comparer(etat: &EtatModules, chemin: &str) -> bool {
    !etat.lecture_seule
        && module_d_ecran(chemin).is_some_and(|m| {
            m.code == "evaluations" && etat.regimes.iter().any(|r| r.code == m.code)
        })
}

/// Choix d'impression : `public|classe`, avec le nombre de lettres. Rien à imprimer, rien à choisir.
pub fn choix_lettres(v: &LettresVue) -> Vec<(String, String)> {
    let mut l = Vec::new();
    let pages = |n: i64| {
        if n == 1 {
            "1 lettre".to_string()
        } else {
            format!("{n} lettres")
        }
    };
    for c in &v.classes {
        for (code, titre, n) in [
            ("familles", "familles", c.familles),
            ("eleves", "élèves", c.eleves),
        ] {
            if n > 0 {
                l.push((
                    format!("{code}|{}", c.classe_id),
                    format!("{}, {titre} : {}", c.libelle, pages(n)),
                ));
            }
        }
    }
    if let Some(n) = v.personnels.filter(|n| *n > 0) {
        l.push((
            "personnels|".into(),
            format!("Personnels : {}", pages(n.min(LETTRES_MAX))),
        ));
    }
    l
}

pub fn lettres_choisies(choix: &str) -> Option<ImprimerLettres> {
    let (public, classe) = choix.split_once('|')?;
    let classe_id = classe.parse().ok();
    (public == "personnels" || classe_id.is_some()).then(|| ImprimerLettres {
        public: public.into(),
        classe_id,
        compte_id: None,
    })
}

pub fn phrase_seance(c: &ClasseSeance) -> String {
    let reste = match c.a_activer {
        0 => "tous les comptes sont activés".to_string(),
        1 => "un compte à activer".to_string(),
        n => format!("{n} comptes à activer"),
    };
    match &c.seance {
        Some(s) => format!("Séance en cours : {} activé(s), {reste}.", s.actives),
        None => format!("{}{}.", reste[..1].to_uppercase(), &reste[1..]),
    }
}

/// « 123 456 » : lisible du fond de la classe.
pub fn code_au_tableau(code: &str) -> String {
    match (code.get(..3), code.get(3..)) {
        (Some(a), Some(b)) => format!("{a} {b}"),
        _ => code.to_string(),
    }
}

/// Choix de fermeture des invitations, avec la durée déjà réglée même si elle n'est pas dans la liste.
pub fn choix_fermeture(actuel: i16) -> Vec<(String, String)> {
    let mut l: Vec<(String, String)> = INVITATIONS_JOURS
        .iter()
        .map(|(j, t)| (j.to_string(), (*t).to_string()))
        .collect();
    if !INVITATIONS_JOURS.iter().any(|(j, _)| *j == actuel) {
        l.push((actuel.to_string(), format!("Après {actuel} jours")));
    }
    l
}

pub fn phrase_fermees(fermes: i64, jours: i16) -> String {
    let regle = match jours {
        0 => "Les invitations sans réponse ne se ferment pas.".to_string(),
        j => format!(
            "Une invitation sans réponse se ferme après {j} jours ; en renvoyer une la rouvre."
        ),
    };
    match fermes {
        0 => regle,
        1 => format!("{regle} Une est fermée."),
        n => format!("{regle} {n} sont fermées."),
    }
}

pub fn phrase_a_preparer(l: &[String]) -> Option<String> {
    (!l.is_empty()).then(|| format!("À préparer d'abord : {}.", l.join(", ").to_lowercase()))
}

/// Le message tel qu'il part, ligne par ligne, avec la place du lien.
pub fn message_en_clair(intro: &str) -> Vec<String> {
    let mut l = vec!["Bonjour,".to_string()];
    l.extend(format!("{intro} :").lines().map(Into::into));
    l.push("[lien personnel]".into());
    l.push("Si vous n'êtes pas concerné(e), ignorez ce message.".into());
    l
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
    fn choix_des_lettres_sans_ligne_vide() {
        let id = uuid::Uuid::from_u128(7);
        let v = LettresVue {
            classes: vec![ClasseLettres {
                classe_id: id,
                libelle: "6e B".into(),
                eleves: 0,
                familles: 1,
            }],
            personnels: Some(500),
        };
        let l = choix_lettres(&v);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].1, "6e B, familles : 1 lettre");
        assert!(l[1].1.contains("400"));
        let b = lettres_choisies(&l[0].0).unwrap();
        assert!(b.public == "familles" && b.classe_id == Some(id));
        assert!(lettres_choisies(&l[1].0).is_some_and(|b| b.public == "personnels"));
        assert!(lettres_choisies("eleves|").is_none() && lettres_choisies("").is_none());
        assert!(choix_lettres(&LettresVue::default()).is_empty());
    }

    #[test]
    fn phrases_de_l_activation() {
        let mut c = ClasseSeance {
            classe_id: uuid::Uuid::nil(),
            libelle: "6e B".into(),
            a_activer: 3,
            seance: None,
        };
        assert_eq!(phrase_seance(&c), "3 comptes à activer.");
        c.a_activer = 0;
        assert_eq!(phrase_seance(&c), "Tous les comptes sont activés.");
        assert_eq!(code_au_tableau("123456"), "123 456");
        assert_eq!(choix_fermeture(60).len(), 4);
        assert_eq!(choix_fermeture(45).last().unwrap().1, "Après 45 jours");
        assert!(phrase_fermees(2, 60).ends_with("2 sont fermées."));
        assert!(phrase_a_preparer(&[]).is_none());
        assert_eq!(
            phrase_a_preparer(&["Classes".into(), "Emploi du temps".into()]).unwrap(),
            "À préparer d'abord : classes, emploi du temps."
        );
        assert!(message_en_clair(MESSAGE_FAMILLES)
            .iter()
            .any(|l| l.contains("jamais votre mot de passe")));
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
        assert!(notes_a_comparer(&e, "/web/evaluations") && !notes_a_comparer(&e, "/web/cdi"));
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
