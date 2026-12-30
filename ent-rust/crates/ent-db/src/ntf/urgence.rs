//! Socle 8, lot N10 (urgence et crise) — règles **pures** : modèles validés à froid, texte rendu, phrase ajoutée, audience.
//! La partie base de données est dans `urgence_db.rs`. Conception : `08_NOTIFICATIONS.md` §14 (NTF-85, 87, 90, 139 à 144).
//!
//! Ce que ScolIA ne fait pas : remplacer les canaux d'alerte de l'État, décider du contenu d'une alerte réelle à la place
//! de la direction, diffuser des informations sur des victimes (le lint de la phrase ajoutée les refuse).

use super::destinataires::{exclusion, LigneLien, Resolu};
use std::collections::HashMap;
use uuid::Uuid;

/// Nature d'un message d'urgence : une alerte ou une information, ou une suite rattachée à une alerte en cours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Genre {
    /// Se déclenche seul (choisir le modèle, confirmer).
    Alerte,
    /// Se rattache à une alerte en cours, même audience : point de situation, fin d'alerte, correction.
    Suite,
}

/// Modèle livré, validé à froid (NTF-85) ; l'établissement peut en adapter le texte (`ent_ntf_urgence_modele`).
#[derive(Debug, Clone, Copy)]
pub struct ModeleUrgence {
    pub code: &'static str,
    pub titre: &'static str,
    pub texte: &'static str,
    pub genre: Genre,
    /// Les familles sont jointes par défaut (hors exercice).
    pub familles: bool,
}

#[cfg(test)]
const LIGNES_LIBRES: &str = "N'appelez pas l'établissement : les lignes doivent rester libres.";

pub const POINT_DE_SITUATION: &str = "point_de_situation";
pub const FIN_ALERTE: &str = "fin_alerte";
pub const ENVOYE_PAR_ERREUR: &str = "envoye_par_erreur";

pub const MODELES: &[ModeleUrgence] = &[
    ModeleUrgence {
        code: "confinement",
        titre: "Confinement",
        texte: "ALERTE — Confinement en cours à l'établissement. Les élèves sont en sécurité et pris en charge par les équipes. Ne venez pas chercher vos enfants et suivez les consignes des autorités. N'appelez pas l'établissement : les lignes doivent rester libres. Un point de situation suivra.",
        genre: Genre::Alerte,
        familles: true,
    },
    ModeleUrgence {
        code: "evacuation",
        titre: "Évacuation",
        texte: "ALERTE — Évacuation de l'établissement en cours. Les élèves sont pris en charge par les équipes. Ne venez pas chercher vos enfants avant d'y être invités et suivez les consignes des autorités. N'appelez pas l'établissement : les lignes doivent rester libres. Un point de situation suivra.",
        genre: Genre::Alerte,
        familles: true,
    },
    ModeleUrgence {
        code: "fermeture_exceptionnelle",
        titre: "Fermeture exceptionnelle",
        texte: "INFORMATION — L'établissement est exceptionnellement fermé. Les élèves ne doivent pas se présenter. Les modalités de reprise sont publiées dans l'ENT. N'appelez pas l'établissement : les lignes doivent rester libres.",
        genre: Genre::Alerte,
        familles: true,
    },
    ModeleUrgence {
        code: "sortie_retardee",
        titre: "Sortie retardée",
        texte: "INFORMATION — La sortie des élèves est retardée. Les élèves restent pris en charge par l'établissement jusqu'à la sortie. N'appelez pas l'établissement : les lignes doivent rester libres.",
        genre: Genre::Alerte,
        familles: true,
    },
    ModeleUrgence {
        code: "transport_annule",
        titre: "Transport annulé",
        texte: "INFORMATION — Le transport scolaire est annulé. Merci d'organiser le trajet des élèves concernés. N'appelez pas l'établissement : les lignes doivent rester libres.",
        genre: Genre::Alerte,
        familles: true,
    },
    ModeleUrgence {
        code: "intemperies",
        titre: "Intempéries",
        texte: "VIGILANCE — Intempéries : les consignes de sécurité sont en vigueur. Les élèves sont pris en charge par l'établissement. Suivez les consignes des autorités et ne prenez pas la route inutilement. N'appelez pas l'établissement : les lignes doivent rester libres.",
        genre: Genre::Alerte,
        familles: true,
    },
    ModeleUrgence {
        code: POINT_DE_SITUATION,
        titre: "Point de situation",
        texte: "POINT DE SITUATION — La situation évolue. Les élèves restent pris en charge par les équipes. Suivez les consignes des autorités. N'appelez pas l'établissement : les lignes doivent rester libres.",
        genre: Genre::Suite,
        familles: true,
    },
    ModeleUrgence {
        code: FIN_ALERTE,
        titre: "Fin d'alerte",
        texte: "FIN D'ALERTE — L'alerte est levée. Les élèves sont en sécurité. L'établissement reprend son fonctionnement selon les indications de la direction. Merci de votre compréhension.",
        genre: Genre::Suite,
        familles: true,
    },
    ModeleUrgence {
        code: ENVOYE_PAR_ERREUR,
        titre: "Message envoyé par erreur",
        texte: "CORRECTION — Le message d'alerte précédent a été envoyé par erreur. Aucune action n'est nécessaire. Veuillez nous excuser.",
        genre: Genre::Suite,
        familles: true,
    },
];

pub fn modele(code: &str) -> Option<&'static ModeleUrgence> {
    MODELES.iter().find(|m| m.code == code)
}

/// Les personnels d'abord, les familles ensuite (quelques secondes d'écart, Q-N18).
pub const ECART_FAMILLES_SECONDES: i64 = 5;
/// Un personnel sans accusé après ce délai figure sur le tableau de suivi.
pub const SANS_ACCUSE_APRES_SECONDES: i64 = 120;
/// Durée de validité d'un aperçu avant confirmation.
pub const VALIDITE_PREPARATION_SECONDES: i64 = 180;
pub const PHRASE_MAX: usize = 200;
pub const TEXTE_MAX: usize = 900;

/// Texte final envoyé : modèle, phrase facultative, et en exercice le préfixe « EXERCICE » et la mention explicite.
pub fn texte_final(texte_modele: &str, phrase: Option<&str>, exercice: bool) -> String {
    let mut t = String::new();
    if exercice {
        t.push_str("EXERCICE — ");
    }
    t.push_str(texte_modele.trim());
    if let Some(p) = phrase.map(str::trim).filter(|p| !p.is_empty()) {
        t.push(' ');
        t.push_str(p);
    }
    if exercice {
        t.push_str(" Ceci est un exercice : aucune action n'est demandée.");
    }
    t
}

/// Mots qui annonceraient une information sur des victimes : jamais diffusée par ScolIA.
const MOTS_VICTIMES: &[&str] = &[
    "blesse",
    "blessee",
    "blesses",
    "blessees",
    "mort",
    "morte",
    "morts",
    "mortes",
    "decede",
    "decedee",
    "deces",
    "victime",
    "victimes",
    "tue",
    "tuee",
    "tues",
    "tuees",
    "agresseur",
    "otage",
    "otages",
];

fn sans_accents(c: char) -> char {
    match c {
        'à' | 'â' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' => 'i',
        'ô' | 'ö' => 'o',
        'ù' | 'û' | 'ü' => 'u',
        'ç' => 'c',
        autre => autre,
    }
}

/// La mention d'exercice est posée par ScolIA seule : écrite à la main, elle ferait prendre une vraie alerte pour un
/// exercice, ou l'inverse.
pub const MENTION_EXERCICE_RESERVEE: &str =
    "n'écrivez pas « exercice » : ScolIA l'ajoute d'office à un exercice, et jamais à une vraie alerte";

pub fn parle_d_exercice(texte: &str) -> bool {
    let t: String = texte.to_lowercase().chars().map(sans_accents).collect();
    t.split(|c: char| !c.is_alphabetic())
        .any(|mot| matches!(mot, "exercice" | "exercices"))
}

/// Phrase ajoutée par la direction : courte, sans coordonnée, sans nom ni information sur des victimes.
pub fn phrase_valide(phrase: &str) -> Result<String, &'static str> {
    let p = phrase.trim();
    if p.chars().count() > PHRASE_MAX {
        return Err("la phrase ajoutée est trop longue (200 caractères au plus)");
    }
    if p.chars().any(|c| c.is_control()) {
        return Err("la phrase ajoutée contient un caractère interdit");
    }
    if p.contains('@') || p.to_lowercase().contains("http") {
        return Err("la phrase ajoutée ne doit contenir ni adresse e-mail ni lien");
    }
    let chiffres: String = p
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '.' && *c != '-')
        .collect();
    let mut suite = 0usize;
    for c in chiffres.chars() {
        suite = if c.is_ascii_digit() { suite + 1 } else { 0 };
        if suite >= 8 {
            return Err("la phrase ajoutée ne doit contenir aucun numéro de téléphone");
        }
    }
    let minuscule: String = p.to_lowercase().chars().map(sans_accents).collect();
    if minuscule
        .split(|c: char| !c.is_alphabetic())
        .any(|mot| MOTS_VICTIMES.contains(&mot))
    {
        return Err("aucune information sur des victimes n'est diffusée par ScolIA");
    }
    if parle_d_exercice(p) {
        return Err(MENTION_EXERCICE_RESERVEE);
    }
    Ok(p.to_string())
}

/// Périmètre d'une alerte : l'établissement entier ; le site, le bâtiment et la ligne de transport (NTF-140) attendent
/// que l'emploi du temps des sites et le socle 43 soient reliés : refusés tant que l'audience ne peut pas être calculée.
pub fn perimetre_valide(type_: &str, reference: Option<&str>) -> Result<(), &'static str> {
    match type_ {
        "etablissement" => {
            if reference.is_some_and(|r| !r.trim().is_empty()) {
                return Err("une alerte de l'établissement entier n'a pas de référence de périmètre");
            }
            Ok(())
        }
        "site" | "batiment" | "ligne" => {
            Err("alerte par site, bâtiment ou ligne : disponible quand l'emploi du temps des sites sera relié")
        }
        _ => Err("périmètre inconnu"),
    }
}

/// Canaux joignables d'une personne, dans l'ordre d'intérêt pour une alerte.
pub fn canaux_de(l: &LigneLien) -> Vec<&'static str> {
    let mut c = Vec::new();
    if l.compte_id.is_some() {
        c.push("inapp");
    }
    if l.push {
        c.push("push");
    }
    if l.telephone_utile().is_some() {
        c.push("sms");
    }
    if l.email_utile().is_some() {
        c.push("email");
    }
    c
}

/// Une famille à joindre (ou exclue avec sa raison), une seule fois quel que soit le nombre d'enfants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CibleFamille {
    pub personne_id: Uuid,
    pub compte_id: Option<Uuid>,
    pub eleve_id: Uuid,
    /// `None` = retenue.
    pub exclusion: Option<String>,
    pub canaux: Vec<&'static str>,
}

/// Fusionne les lignes de lien de tous les élèves : une personne n'est jointe qu'une fois. Une mesure de protection
/// (interdiction, « ne pas solliciter ») l'emporte, le gel d'un dossier non (un frère ou une sœur est peut-être présent) : si **un** de ses liens est concerné, la personne est exclue et
/// comptée (la direction décide d'un contact individuel). Sinon elle est retenue dès qu'un lien l'est.
pub fn fusionner_familles(entrees: Vec<(Uuid, Resolu)>) -> Vec<CibleFamille> {
    let mut ordre: Vec<Uuid> = Vec::new();
    let mut groupes: HashMap<Uuid, Vec<(Uuid, Resolu)>> = HashMap::new();
    for (eleve, r) in entrees {
        let p = r.ligne.personne_id;
        if !groupes.contains_key(&p) {
            ordre.push(p);
        }
        groupes.entry(p).or_default().push((eleve, r));
    }
    ordre
        .into_iter()
        .filter_map(|p| {
            let g = groupes.remove(&p)?;
            let sensible = g.iter().find_map(|(_, r)| {
                r.exclusion
                    .filter(|e| *e != exclusion::GEL && exclusion::SENSIBLES.contains(e))
            });
            let retenu = g.iter().find(|(_, r)| r.exclusion.is_none());
            let (eleve, resolu) = match (sensible, retenu) {
                (None, Some((e, r))) => (*e, r),
                _ => {
                    let (e, r) = g.first()?;
                    (*e, r)
                }
            };
            let exclusion = match (sensible, retenu) {
                (Some(code), _) => Some(code.to_string()),
                (None, Some(_)) => None,
                (None, None) => resolu.exclusion.map(str::to_string),
            };
            Some(CibleFamille {
                personne_id: p,
                compte_id: resolu.ligne.compte_id,
                eleve_id: eleve,
                canaux: if exclusion.is_some() {
                    Vec::new()
                } else {
                    canaux_de(&resolu.ligne)
                },
                exclusion,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ligne(personne: Uuid, compte: Option<Uuid>) -> LigneLien {
        LigneLien {
            personne_id: personne,
            compte_id: compte,
            foyer_id: None,
            fusionnee: false,
            suspendu: false,
            hors_dates: false,
            interdit: false,
            rubrique_ouverte: true,
            sante_ok: true,
            ne_pas_solliciter: false,
            membre_parent: compte.is_some(),
            email: Some("parent@example.org".into()),
            telephone: Some("0612345678".into()),
            push: compte.is_some(),
        }
    }

    fn resolu(l: LigneLien, exclusion: Option<&'static str>) -> Resolu {
        Resolu {
            ligne: l,
            exclusion,
        }
    }

    #[test]
    fn les_modeles_livres_tiennent_dans_les_limites_et_portent_les_consignes() {
        assert_eq!(
            MODELES.iter().filter(|m| m.genre == Genre::Alerte).count(),
            6
        );
        for m in MODELES {
            assert!((10..=600).contains(&m.texte.chars().count()), "{}", m.code);
            if m.genre == Genre::Alerte || m.code == POINT_DE_SITUATION {
                assert!(
                    m.texte.contains(LIGNES_LIBRES),
                    "{} : lignes libres",
                    m.code
                );
            }
        }
        for code in ["confinement", "evacuation"] {
            let t = modele(code).unwrap().texte;
            assert!(t.contains("Ne venez pas chercher vos enfants"));
            assert!(t.contains("suivez les consignes des autorités"));
        }
        let mut codes: Vec<_> = MODELES.iter().map(|m| m.code).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), MODELES.len());
        // Plus long cas : texte le plus long + phrase maximale + exercice ≤ limite de la base.
        let max = MODELES
            .iter()
            .map(|m| m.texte.chars().count())
            .max()
            .unwrap();
        assert!(max + PHRASE_MAX + 80 <= TEXTE_MAX);
    }

    #[test]
    fn l_exercice_est_prefixe_et_annonce() {
        let t = texte_final("ALERTE — Test.", Some("Salle B."), true);
        assert!(t.starts_with("EXERCICE — ALERTE"));
        assert!(t.contains("Salle B."));
        assert!(t.ends_with("aucune action n'est demandée."));
        let r = texte_final("ALERTE — Test.", None, false);
        assert_eq!(r, "ALERTE — Test.");
        assert!(!r.contains("EXERCICE"));
    }

    #[test]
    fn la_phrase_ajoutee_refuse_coordonnees_victimes_et_exces() {
        assert!(phrase_valide("Rendez-vous au gymnase ce matin.").is_ok());
        assert_eq!(
            phrase_valide("  Retour à 16 h.  ").unwrap(),
            "Retour à 16 h."
        );
        assert!(phrase_valide(&"a".repeat(201)).is_err());
        assert!(phrase_valide("Écrivez à direction@example.org").is_err());
        assert!(phrase_valide("voir https://example.org").is_err());
        assert!(phrase_valide("Appelez le 06 12 34 56 78").is_err());
        assert!(phrase_valide("Un élève est blessé").is_err());
        assert!(phrase_valide("Il y a des victimes").is_err());
        assert!(phrase_valide("Décès confirmé").is_err());
        assert!(phrase_valide("ligne\u{0007}").is_err());
        assert!(phrase_valide("Ceci n'est pas un EXERCICE").is_err());
        assert!(MODELES.iter().all(|m| !parle_d_exercice(m.texte)));
        // Un mot qui contient seulement « mort » n'est pas refusé.
        assert!(phrase_valide("Rendez-vous au Mortier.").is_ok());
    }

    #[test]
    fn seul_l_etablissement_entier_est_un_perimetre_disponible() {
        assert!(perimetre_valide("etablissement", None).is_ok());
        assert!(perimetre_valide("etablissement", Some("B")).is_err());
        assert!(perimetre_valide("site", Some("B")).is_err());
        assert!(perimetre_valide("autre", None).is_err());
    }

    #[test]
    fn une_famille_n_est_jointe_qu_une_fois_et_la_protection_l_emporte() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let (e1, e2) = (Uuid::new_v4(), Uuid::new_v4());
        let (compte_a, compte_b) = (Uuid::new_v4(), Uuid::new_v4());
        // A : parent de deux enfants, retenu pour les deux → une cible.
        // B : retenu pour e1, interdit pour e2 → exclu et compté.
        let entrees = vec![
            (e1, resolu(ligne(a, Some(compte_a)), None)),
            (e2, resolu(ligne(a, Some(compte_a)), None)),
            (e1, resolu(ligne(b, Some(compte_b)), None)),
            (
                e2,
                resolu(ligne(b, Some(compte_b)), Some(exclusion::INTERDICTION)),
            ),
        ];
        let cibles = fusionner_familles(entrees);
        assert_eq!(cibles.len(), 2);
        let ca = cibles.iter().find(|c| c.personne_id == a).unwrap();
        assert!(ca.exclusion.is_none());
        assert_eq!(ca.canaux, vec!["inapp", "push", "sms", "email"]);
        let cb = cibles.iter().find(|c| c.personne_id == b).unwrap();
        assert_eq!(cb.exclusion.as_deref(), Some("interdiction"));
        assert!(cb.canaux.is_empty());
    }

    #[test]
    fn une_exclusion_ordinaire_cede_a_un_lien_retenu() {
        let p = Uuid::new_v4();
        let (e1, e2) = (Uuid::new_v4(), Uuid::new_v4());
        let cibles = fusionner_familles(vec![
            (e1, resolu(ligne(p, None), Some(exclusion::LIEN_HORS_DATES))),
            (e2, resolu(ligne(p, None), None)),
        ]);
        assert_eq!(cibles.len(), 1);
        assert!(cibles[0].exclusion.is_none());
        assert_eq!(cibles[0].eleve_id, e2);
        // Dossier d'un enfant gelé : le parent est joint pour l'autre enfant, jamais pour lui seul.
        let gel = fusionner_familles(vec![
            (e1, resolu(ligne(p, None), Some(exclusion::GEL))),
            (e2, resolu(ligne(p, None), None)),
        ]);
        assert!(gel[0].exclusion.is_none() && gel[0].eleve_id == e2);
        let gel = fusionner_familles(vec![(e1, resolu(ligne(p, None), Some(exclusion::GEL)))]);
        assert_eq!(gel[0].exclusion.as_deref(), Some("gel"));
        // Aucun lien retenu : la raison du premier est gardée.
        let seule = fusionner_familles(vec![(
            e1,
            resolu(ligne(p, None), Some(exclusion::LIEN_HORS_DATES)),
        )]);
        assert_eq!(seule[0].exclusion.as_deref(), Some("lien_hors_dates"));
    }

    #[test]
    fn les_canaux_suivent_les_coordonnees() {
        let mut l = ligne(Uuid::new_v4(), None);
        l.push = false;
        l.email = None;
        assert_eq!(canaux_de(&l), vec!["sms"]);
        l.telephone = None;
        assert!(canaux_de(&l).is_empty());
    }
}
