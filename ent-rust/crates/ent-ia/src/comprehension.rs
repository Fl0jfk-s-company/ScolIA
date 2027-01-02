//! Compréhension déterministe d'une demande (socle 30, lot CH6a ; IA_COEUR §9.1). Le modèle n'est consulté qu'en **dernier** : une
//! demande servable sans modèle ne passe jamais par lui (R-CH3). Ordre fixe, le premier qui reconnaît la demande l'emporte :
//!
//! 1. **navigation** (« va aux absences ») : un code de destination, jamais une adresse libre ;
//! 2. **question fréquente** : une tâche sans modèle du registre (jamais un nom de tâche inventé : test de garde) ;
//! 3. **commande directe** : une commande du registre. Si elle est réservée à l'écran, la réponse le dit (l'assistant ne l'exécute pas) ;
//! 4. **filtre structuré** sur les élèves : un objet **typé et borné** ([`FiltreEleves`]), exécuté ensuite par le service de liste du
//!    socle propriétaire avec **la portée de la personne** — le modèle ne produit jamais de requête ;
//! 5. sinon [`Intention::Modele`].
//!
//! La reconnaissance est lexicale (mots entiers ou pluriels, accents et casse ignorés) et volontairement prudente : dans le doute, la
//! demande passe à l'étape suivante, jamais à une action.

use crate::pseudonymisation::normaliser;

/// Destinations de navigation connues (le client les traduit en route ; le cœur n'émet jamais d'URL).
pub const DESTINATIONS: &[(&str, &[&str])] = &[
    ("absences", &["absence", "absences", "appel"]),
    ("notes", &["note", "notes", "evaluation", "evaluations"]),
    (
        "messagerie",
        &["messagerie", "message", "messages", "mails"],
    ),
    ("agenda", &["agenda", "calendrier"]),
    ("emploi_du_temps", &["edt", "emploi"]),
    ("facturation", &["facture", "factures", "facturation"]),
    ("eleves", &["eleves", "eleve", "annuaire"]),
    ("assistant_reglages", &["assistant"]),
];

const VERBES_NAVIGATION: &[&str] = &[
    "va", "vas", "aller", "ouvre", "ouvrir", "affiche", "afficher", "montre", "montrer", "emmene", "amene", "voir",
];

/// Verbes d'écriture, d'effacement et d'envoi : une demande qui en contient un n'est jamais lue comme une consultation.
const VERBES_ECRITURE: &[&str] = &[
    "supprime", "supprimer", "efface", "effacer", "modifie", "modifier", "envoie", "envoyer", "publie", "publier", "transfere",
    "transferer", "change", "changer", "reinitialise", "reinitialiser", "ecris", "ecrire", "ajoute", "ajouter", "cree", "creer",
];

/// Questions fréquentes : (tâche sans modèle du registre, groupes de mots dont **tous** doivent apparaître — un seul groupe suffit).
pub const QUESTIONS_FREQUENTES: &[(&str, &[&[&str]])] = &[
    (
        "assistant.etat",
        &[
            &["assistant", "etat"],
            &["assistant", "actif"],
            &["assistant", "active"],
            &["assistant", "disponible"],
            &["quelles", "taches"],
        ],
    ),
    (
        "assistant.journal",
        &[
            &["journal", "assistant"],
            &["journal", "ia"],
            &["combien", "demandes"],
            &["usage", "assistant"],
        ],
    ),
    (
        "a_faire.expliquer",
        &[
            &["que", "dois", "faire"],
            &["quoi", "faire"],
            &["mes", "a", "faire"],
            &["reste", "a", "faire"],
        ],
    ),
    (
        "notifications.bilan_du_matin",
        &[
            &["familles", "prevenues"],
            &["familles", "non", "jointes"],
            &["familles", "a", "prevenir"],
        ],
    ),
    (
        "matin.resumer",
        &[
            &["resume", "matin"],
            &["resume", "journee"],
            &["resume", "jour"],
            &["resumer", "journee"],
        ],
    ),
];

/// Commandes directes : (commande du registre, groupes de mots). Une commande réservée à l'écran est reconnue **pour être refusée
/// clairement**, jamais exécutée.
pub const COMMANDES_DIRECTES: &[(&str, &[&[&str]])] = &[(
    "assistant.desactiver",
    &[
        &["desactive", "assistant"],
        &["desactiver", "assistant"],
        &["coupe", "assistant"],
        &["couper", "assistant"],
        &["arrete", "assistant"],
    ],
)];

/// Critères de filtre sur une liste d'élèves (liste fermée ; chaque critère correspond à une lecture déjà autorisée du socle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CritereEleves {
    AbsentsAujourdhui,
    AbsencesNonJustifiees,
    Retards,
    SansCompte,
    ImpayesFamille,
}

/// Filtre structuré sur les élèves. **Jamais** de texte libre : une classe est un code court, un critère est dans la liste fermée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiltreEleves {
    pub classe: Option<String>,
    pub critere: CritereEleves,
}

impl FiltreEleves {
    /// Valide un filtre (pour un filtre venu d'ailleurs que de cette reconnaissance, par exemple d'un schéma produit par un modèle).
    pub fn valide(&self) -> bool {
        self.classe.as_deref().is_none_or(|c| {
            (1..=12).contains(&c.chars().count())
                && c.chars().all(|x| x.is_ascii_alphanumeric() || x == '-')
        })
    }
}

const CRITERES: &[(CritereEleves, &[&[&str]])] = &[
    (
        CritereEleves::AbsentsAujourdhui,
        &[
            &["absents", "aujourd"],
            &["absent", "aujourd"],
            &["absents"],
        ],
    ),
    (
        CritereEleves::AbsencesNonJustifiees,
        &[
            &["non", "justifiees"],
            &["absences", "justifier"],
            &["injustifiees"],
        ],
    ),
    (CritereEleves::Retards, &[&["retards"], &["en", "retard"]]),
    (
        CritereEleves::SansCompte,
        &[&["sans", "compte"], &["jamais", "connectes"]],
    ),
    (
        CritereEleves::ImpayesFamille,
        &[&["impayes"], &["factures", "impayees"]],
    ),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intention {
    Navigation {
        destination: &'static str,
    },
    QuestionFrequente {
        tache: &'static str,
    },
    /// Commande ouverte à l'IA : le socle prépare un brouillon (CH3b) ; rien n'est exécuté ici.
    CommandeDirecte {
        commande: &'static str,
    },
    /// Commande réservée à l'écran : l'assistant l'explique et renvoie vers l'écran.
    CommandeReserveeEcran {
        commande: &'static str,
    },
    Filtre(FiltreEleves),
    /// Rien de déterministe ne convient : seulement alors, le modèle (si la tâche et la politique le permettent).
    Modele,
}

fn mots(texte: &str) -> Vec<String> {
    normaliser(texte)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .map(str::to_string)
        .collect()
}

/// Le mot (ou son pluriel, ou un mot qui le prolonge de plus de 5 lettres) figure-t-il dans la demande ?
fn a_mot(tokens: &[String], mot: &str) -> bool {
    tokens.iter().any(|t| {
        t == mot
            || (t.len() == mot.len() + 1 && t.starts_with(mot) && t.ends_with('s'))
            || (mot.len() >= 5 && t.starts_with(mot))
    })
}

fn groupe_present(tokens: &[String], groupes: &[&[&str]]) -> bool {
    groupes.iter().any(|g| g.iter().all(|m| a_mot(tokens, m)))
}

fn classe_citee(tokens: &[String]) -> Option<String> {
    // « 6e B », « 3B », « 5A » : un chiffre, éventuellement « e », puis une lettre ou un code court.
    for (i, t) in tokens.iter().enumerate() {
        let c: Vec<char> = t.chars().collect();
        let chiffre = c.first().is_some_and(char::is_ascii_digit);
        if !chiffre {
            continue;
        }
        let reste: String = c[1..].iter().collect();
        let reste = reste.strip_prefix('e').unwrap_or(&reste);
        if reste.is_empty() {
            if let Some(suite) = tokens.get(i + 1) {
                if suite.len() == 1 && suite.chars().all(|x| x.is_ascii_alphabetic()) {
                    return Some(format!("{}{}", c[0], suite).to_uppercase());
                }
            }
        } else if reste.len() <= 2 && reste.chars().all(|x| x.is_ascii_alphabetic()) {
            return Some(format!("{}{}", c[0], reste).to_uppercase());
        }
    }
    None
}

/// Reconnaît une demande, dans l'ordre. Une demande vide ou trop longue (> 1 000 caractères) va au modèle... ou nulle part : la
/// politique et le budget décident ensuite.
pub fn comprendre(demande: &str) -> Intention {
    if demande.trim().is_empty() || demande.chars().count() > 1000 {
        return Intention::Modele;
    }
    let t = mots(demande);
    // Un verbe d'écriture (supprimer, envoyer, modifier…) n'est jamais une question ni une navigation : la demande ne peut devenir ni
    // réponse fréquente, ni liste, ni déplacement (le journal « supprimé » n'est pas « résumé »). Seule une commande déclarée du
    // registre peut la reconnaître ; sinon elle va au modèle, qui n'a aucune capacité d'écriture.
    let ecriture = VERBES_ECRITURE.iter().any(|v| a_mot(&t, v));
    // Un critère de liste d'élèves reconnu l'emporte sur la navigation (« montre-moi les élèves en retard » est une liste, pas l'annuaire).
    let a_critere = CRITERES.iter().any(|(_, g)| groupe_present(&t, g));
    // 1. navigation : un verbe de déplacement ET exactement une destination reconnue.
    if !ecriture && !a_critere && VERBES_NAVIGATION.iter().any(|v| a_mot(&t, v)) {
        let trouvees: Vec<&'static str> = DESTINATIONS
            .iter()
            .filter(|(_, ms)| ms.iter().any(|m| a_mot(&t, m)))
            .map(|(code, _)| *code)
            .collect();
        if trouvees.len() == 1 {
            return Intention::Navigation {
                destination: trouvees[0],
            };
        }
    }
    // 2. question fréquente.
    for (tache, groupes) in QUESTIONS_FREQUENTES {
        if !ecriture && groupe_present(&t, groupes) {
            return Intention::QuestionFrequente { tache };
        }
    }
    // 3. commande directe.
    for (commande, groupes) in COMMANDES_DIRECTES {
        if groupe_present(&t, groupes) {
            return match crate::registre::capacite(commande) {
                Some(c) if c.ouverte_ia => Intention::CommandeDirecte { commande },
                Some(c) => Intention::CommandeReserveeEcran { commande: c.id },
                None => Intention::Modele,
            };
        }
    }
    // 4. filtre structuré : un seul critère reconnu, sinon on ne devine pas.
    let criteres: Vec<CritereEleves> = CRITERES
        .iter()
        .filter(|(_, g)| groupe_present(&t, g))
        .map(|(c, _)| *c)
        .collect();
    if !ecriture
        && criteres.len() == 1
        && (a_mot(&t, "eleves") || a_mot(&t, "classe") || classe_citee(&t).is_some())
    {
        let f = FiltreEleves {
            classe: classe_citee(&t),
            critere: criteres[0],
        };
        if f.valide() {
            return Intention::Filtre(f);
        }
    }
    Intention::Modele
}
