//! Copilote ENT — assistant **lecture seule** sur les données centrales.
//!
//! Déterministe (pas de LLM requis) : on détecte une intention dans une
//! question en français, puis on interroge les tables centrales **toujours**
//! filtrées par l'`etablissement_id` de la session. Aucune écriture.
//!
//! Le rôle de l'acteur est vérifié **par intention** (un prof ne lit pas les
//! impayés). Le repli « inconnu » renvoie la liste des questions supportées.
//!
//! Ce module ne contient que l'analyse pure (testable sans base) et les DTO.
//! L'exécution des requêtes vit dans [`crate::PgEnt::copilote_repondre`].

use serde::Serialize;
use serde_json::Value;

/// Nombre de jours par défaut pour la fenêtre « absences non justifiées ».
pub const COPILOTE_JOURS_DEFAUT: u32 = 30;

/// Fenêtre « cette semaine » : depuis lundi. L'analyse ne connaît pas la date, le calcul la remplace.
pub const COPILOTE_CETTE_SEMAINE: u32 = 0;

/// Seuil par défaut (sur 20) de « élèves en difficulté » : moyenne générale inférieure à 10.
pub const SEUIL_DIFFICULTE_DEFAUT: i64 = 10;

/// Cycle scolaire d'un établissement (un cycle regroupe des niveaux).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cycle {
    /// Cycle 3 : la 6e (le CM1 et le CM2 relèvent du premier degré).
    Cycle3,
    /// Cycle 4 : 5e, 4e, 3e.
    Cycle4,
    /// Collège : 6e à 3e.
    College,
    /// Lycée : 2nde, 1re, terminale.
    Lycee,
}

impl Cycle {
    pub fn libelle(self) -> &'static str {
        match self {
            Cycle::Cycle3 => "cycle 3",
            Cycle::Cycle4 => "cycle 4",
            Cycle::College => "collège",
            Cycle::Lycee => "lycée",
        }
    }

    pub fn contient(self, n: Niveau) -> bool {
        match self {
            Cycle::Cycle3 => n == Niveau::Sixieme,
            Cycle::Cycle4 => matches!(n, Niveau::Cinquieme | Niveau::Quatrieme | Niveau::Troisieme),
            Cycle::College => n.est_college(),
            Cycle::Lycee => !n.est_college(),
        }
    }
}

/// Niveau d'enseignement du second degré.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Niveau {
    Sixieme,
    Cinquieme,
    Quatrieme,
    Troisieme,
    Seconde,
    Premiere,
    Terminale,
}

impl Niveau {
    pub const TOUS: [Niveau; 7] = [
        Niveau::Sixieme,
        Niveau::Cinquieme,
        Niveau::Quatrieme,
        Niveau::Troisieme,
        Niveau::Seconde,
        Niveau::Premiere,
        Niveau::Terminale,
    ];

    /// Libellé court usuel (« 3e », « 2nde », « 1re », « terminale »).
    pub fn libelle(self) -> &'static str {
        match self {
            Niveau::Sixieme => "6e",
            Niveau::Cinquieme => "5e",
            Niveau::Quatrieme => "4e",
            Niveau::Troisieme => "3e",
            Niveau::Seconde => "2nde",
            Niveau::Premiere => "1re",
            Niveau::Terminale => "terminale",
        }
    }

    pub fn est_college(self) -> bool {
        matches!(
            self,
            Niveau::Sixieme | Niveau::Cinquieme | Niveau::Quatrieme | Niveau::Troisieme
        )
    }

    /// Niveau désigné par un mot de la question (normalisée, sans accent) : « 3e », « 3eme », « troisieme »,
    /// « 2nde », « 1ere », « tle », « terminale »… Les mots ambigus (« seconde », « premiere ») ne passent pas
    /// par ici : voir [`extraire_perimetre`].
    pub fn depuis_mot(mot: &str) -> Option<Niveau> {
        match mot.to_ascii_uppercase().as_str() {
            "6E" | "6EME" | "SIXIEME" => Some(Niveau::Sixieme),
            "5E" | "5EME" | "CINQUIEME" => Some(Niveau::Cinquieme),
            "4E" | "4EME" | "QUATRIEME" => Some(Niveau::Quatrieme),
            "3E" | "3EME" | "TROISIEME" => Some(Niveau::Troisieme),
            "2ND" | "2NDE" | "2DE" => Some(Niveau::Seconde),
            "1ERE" | "1ER" | "1RE" => Some(Niveau::Premiere),
            "TLE" | "TERM" | "TERMINALE" | "TERMINALES" => Some(Niveau::Terminale),
            _ => None,
        }
    }

    /// Une classe de l'année appartient-elle à ce niveau ? On regarde d'abord le niveau saisi sur la classe
    /// (« 3e », « 3EME », « 2nde »…), à défaut son code (`3A`, `3B`, `2ND1`, `TA`, `1A`…).
    pub fn contient_classe(self, code: &str, niveau_saisi: Option<&str>) -> bool {
        if let Some(n) = niveau_saisi
            .map(normaliser)
            .filter(|n| !n.trim().is_empty())
        {
            let compact: String = n.chars().filter(|c| c.is_alphanumeric()).collect();
            if let Some(v) = Niveau::depuis_mot(&compact) {
                return v == self;
            }
        }
        niveau_du_code(code) == Some(self)
    }
}

/// Niveau déduit d'un code de classe : un chiffre de 6 à 1 suivi de une à trois lettres/chiffres (`6A`, `3B`,
/// `2ND1`, `1ERE2`), ou `T` suivi de lettres (`TA`, `TLE1`).
pub fn niveau_du_code(code: &str) -> Option<Niveau> {
    let up: String = code
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_uppercase())
        .collect();
    let mut it = up.chars();
    let premier = it.next()?;
    let reste: String = it.collect();
    if reste.is_empty() || reste.len() > 4 {
        return None;
    }
    match premier {
        '6' => Some(Niveau::Sixieme),
        '5' => Some(Niveau::Cinquieme),
        '4' => Some(Niveau::Quatrieme),
        '3' => Some(Niveau::Troisieme),
        '2' => Some(Niveau::Seconde),
        '1' => Some(Niveau::Premiere),
        'T' => Some(Niveau::Terminale),
        _ => None,
    }
}

/// Ensemble d'élèves sur lequel porte une question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Perimetre {
    /// Tout l'établissement (rien n'est précisé, ou « établissement », « école »).
    Etablissement,
    /// Une classe, écrite comme un code (`4B`). Un code qui ressemble à un niveau (`3E`) et ne désigne aucune
    /// classe est lu comme le niveau.
    Classe(String),
    Niveau(Niveau),
    Cycle(Cycle),
    /// « mes classes », « ma classe » : les élèves de la portée de la personne, si elle est limitée.
    MesClasses,
}

/// Regroupement demandé : « par niveau », « par classe ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Regroupement {
    Classe,
    Niveau,
}

/// Intention détectée dans une question du personnel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Intention {
    /// Combien d'élèves (total, classe, niveau, cycle).
    Effectif {
        perimetre: Perimetre,
        par: Option<Regroupement>,
    },
    /// Absences à traiter sur une fenêtre glissante.
    AbsencesNonJustifiees {
        perimetre: Perimetre,
        jours: u32,
        /// « plus de N absences » : ne garde que les élèves au-delà de N.
        plus_de: Option<i64>,
        par: Option<Regroupement>,
    },
    /// Retards comptés sur une fenêtre glissante.
    Retards {
        perimetre: Perimetre,
        jours: u32,
        plus_de: Option<i64>,
        par: Option<Regroupement>,
    },
    /// Moyenne générale (de la période en cours) d'une classe, d'un niveau, d'un cycle ou de l'établissement.
    Moyennes {
        perimetre: Perimetre,
        par: Option<Regroupement>,
    },
    /// Élèves dont la moyenne générale est sous un seuil (10 sur 20 par défaut).
    ElevesEnDifficulte {
        perimetre: Perimetre,
        seuil: Option<i64>,
    },
    /// Factures non soldées (reste dû), éventuellement des familles d'un niveau ou d'une classe.
    Impayes { perimetre: Perimetre },
    /// Élèves actifs sans compte ENT.
    SansCompte,
    /// Alertes CPE ouvertes.
    AlertesCpe,
    /// Séances du jour sans appel fait, ou dont l'appel n'a pas été clos.
    AppelsManquants,
    /// Cours d'un jour : d'une classe citée, sinon les siens.
    EmploiDuTemps { perimetre: Perimetre, demain: bool },
    /// Salles libres ; `heure` en minutes depuis minuit quand la question la donne.
    SallesLibres {
        demain: bool,
        heure: Option<u32>,
        places: Option<i32>,
    },
    /// Menu publié de la cantine.
    MenuCantine { demain: bool },
    /// Feuille de semaine de l'établissement (semaine courante ou suivante).
    ProgrammeSemaine { prochaine: bool },
    /// Besoins éducatifs particuliers (PAP, PPS, aménagements, AESH…) : toujours refusé, sans lecture
    /// (socle 35, IN0 et R-INC19 : aucune IA sur une donnée qui révèle un handicap ou un trouble).
    BesoinsParticuliers,
    /// Question sur la santé : refusée de la même façon, sans lecture.
    Sante,
    /// Demande de courrier ou de message aux familles : renvoi vers l'écran de préparation, sans lecture.
    CourrierFamilles,
    /// Élèves absents un jour donné (aujourd'hui, ou la veille).
    Absents { perimetre: Perimetre, hier: bool },
    /// Liste nominative des élèves d'une classe.
    ListeEleves { perimetre: Perimetre },
    /// Équipe pédagogique d'une classe.
    Professeurs { perimetre: Perimetre },
    /// Adresse ou téléphone d'une personne : renvoi vers la fiche, sans lecture.
    Coordonnees,
    /// Liste des questions supportées.
    Capacites,
    /// Question non reconnue → aide.
    Inconnu,
}

/// Réponse du copilote — structurée et reproductible.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ReponseCopilote {
    /// Intention retenue (`effectif`, `absences_non_justifiees`, …).
    pub intention: String,
    /// Question d'origine (traçabilité).
    pub question: String,
    /// Réponse en français, prête à afficher.
    pub reponse: String,
    /// Données brutes (compteurs, listes) pour l'UI / les tests.
    pub donnees: Value,
    /// `true` si le rôle de l'acteur ne permet pas cette question.
    pub refusee: bool,
    /// Ligne du journal de l'IA, pour donner son avis (`POST /ia/retours`) ; absente si le journal n'a pas pu s'écrire.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub journal_id: Option<uuid::Uuid>,
}

impl ReponseCopilote {
    pub fn new(
        intention: &str,
        question: &str,
        reponse: impl Into<String>,
        donnees: Value,
    ) -> Self {
        Self {
            intention: intention.to_string(),
            question: question.to_string(),
            reponse: reponse.into(),
            donnees,
            refusee: false,
            journal_id: None,
        }
    }

    pub fn refus(intention: &str, question: &str) -> Self {
        Self {
            intention: intention.to_string(),
            question: question.to_string(),
            reponse: "Votre rôle ne permet pas de consulter cette information.".to_string(),
            donnees: Value::Null,
            refusee: true,
            journal_id: None,
        }
    }
}

/// Questions supportées, telles qu'affichées à l'utilisateur.
pub const CAPACITES: &[&str] = &[
    "Combien d'élèves dans la 4B ? en 3e ? au collège ? Combien d'élèves par niveau ?",
    "Absences non justifiées de la 4B ? des 3e ? depuis 7 jours ? Quels élèves de 3e ont plus de 10 absences ?",
    "Quels élèves ont le plus de retards en 4e ? Qui a plus de 3 retards depuis 15 jours ?",
    "Quelle est la moyenne des 3e ? du collège ? par niveau ?",
    "Quels élèves de 4e sont en difficulté ? Quels élèves de 3e ont une moyenne inférieure à 8 ?",
    "Factures impayées ? (reste dû) Impayés des familles de 6e ?",
    "Qui est absent aujourd'hui ? Qui était absent hier en 4B ?",
    "Liste des élèves de la 4B ? Qui sont les professeurs de la 4B ?",
    "Combien d'élèves sans compte ?",
    "Alertes CPE ouvertes ?",
    "Quels appels manquent aujourd'hui ?",
    "Emploi du temps de la 3B demain ? Mes cours aujourd'hui ?",
    "Quelles salles sont libres à 14h ?",
    "Qu'est-ce qu'on mange à la cantine demain ?",
    "Quel est le programme de la semaine prochaine ?",
];

/// Analyse (pure) d'une question : accents/pluriels ignorés.
pub fn analyser(question: &str) -> Intention {
    let q = souder_les_classes(question);
    let perimetre = extraire_perimetre(&q);
    let jours = extraire_jours(&q);
    let par = extraire_regroupement(&q);

    // Socle 35, IN0 (garde IA, R-INC19) : testé en premier, une question sur les besoins particuliers n'est jamais
    // rattachée à une autre intention (« combien d'élèves ont un PAP en 4B » n'est pas un effectif).
    if parle_besoins_particuliers(&q) {
        return Intention::BesoinsParticuliers;
    }
    if ent_ia::envoi::parle_de_sante(&q) {
        return Intention::Sante;
    }
    // Avant « absences » et « impayés » : « un courrier aux parents des absents » est une demande de courrier.
    if demande_un_courrier(&q) {
        return Intention::CourrierFamilles;
    }

    // « aide » / capacités : question sur le copilote lui-même.
    // « aide-moi à écrire un mot » est une demande de rédaction, pas une question sur l'assistant : « aide » ne vaut que seul.
    let mots_aide: Vec<&str> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .collect();
    let aide_seule = mots_aide.contains(&"aide")
        && seulement(
            &mots_aide,
            &[
                "aide", "moi", "besoin", "de", "d", "je", "ai", "il", "te", "plait", "bonsoir",
                "salut", "svp", "stp",
            ],
        );
    if aide_seule
        || contient_un(
            &q,
            &[
                "au secours",
                "que peux",
                "que sais",
                "capacite",
                "capacites",
            ],
        )
    {
        return Intention::Capacites;
    }

    if contient_un(
        &q,
        &[
            "sans compte",
            "sans comptes",
            "pas de compte",
            "compte manquant",
        ],
    ) {
        // La réponse porte sur tout l'établissement : une classe ou un niveau cité n'est pas compris.
        return if perimetre == Perimetre::Etablissement && question_comprise(&q, &perimetre) {
            Intention::SansCompte
        } else {
            Intention::Inconnu
        };
    }

    let mots: Vec<&str> = q
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .collect();
    let demain = mots.contains(&"demain");
    // Seuls aujourd'hui et demain sont compris : mieux vaut le dire que répondre pour un autre jour.
    let autre_jour = mots.windows(2).any(|m| m == ["apres", "demain"])
        || mots.iter().any(|m| {
            matches!(
                *m,
                "hier"
                    | "lundi"
                    | "mardi"
                    | "mercredi"
                    | "jeudi"
                    | "vendredi"
                    | "samedi"
                    | "dimanche"
            )
        });
    let autre_semaine = mots
        .iter()
        .any(|m| matches!(*m, "semaine" | "semaines" | "mois"));

    // « appel » en mot entier : « rappel » n'est pas un appel.
    if mots.iter().any(|m| matches!(*m, "appel" | "appels"))
        && contient_un(
            &q,
            &[
                "a faire",
                "reste",
                "manquant",
                "manquants",
                "manquent",
                "manque",
                "pas fait",
                "pas faits",
                "non fait",
                "non faits",
                "sans appel",
                "oublie",
                "oublies",
                "pas encore",
            ],
        )
    {
        // La réponse ne porte que sur aujourd'hui.
        return if autre_jour || autre_semaine || demain {
            Intention::Inconnu
        } else {
            Intention::AppelsManquants
        };
    }

    if mots.iter().any(|m| matches!(*m, "adresse" | "telephone"))
        && !contient_un(&q, &["absen", "facture", "impaye", "salle"])
    {
        return Intention::Coordonnees;
    }

    // Absents d'un jour : aucun autre mot que ceux-ci, sinon la question dit autre chose (« depuis », « justifiés »…).
    let absent = mots
        .iter()
        .any(|m| matches!(*m, "absent" | "absents" | "absente" | "absentes"));
    let un_jour = mots
        .iter()
        .any(|m| matches!(*m, "aujourd" | "hier" | "matin" | "midi"))
        || mots.windows(2).any(|m| {
            (m[0] == "qui" && matches!(m[1], "est" | "sont" | "d"))
                || (m[0] == "du" && m[1] == "jour")
        });
    if absent
        && un_jour
        && seulement(
            &mots,
            &[
                "qui", "est", "sont", "etait", "etaient", "les", "des", "la", "le", "absent",
                "absents", "absente", "absentes", "aujourd", "hui", "hier", "combien", "de", "en",
                "a", "il", "y", "eleve", "eleves", "liste", "quel", "quels", "classe", "mes", "ma",
                "classes", "du", "jour", "ce", "cet", "matin", "apres", "midi",
            ],
        )
    {
        return Intention::Absents {
            perimetre,
            hier: mots.contains(&"hier"),
        };
    }

    if mots.iter().any(|m| {
        matches!(
            *m,
            "professeur" | "professeurs" | "prof" | "profs" | "enseignant" | "enseignants"
        )
    }) && matches!(perimetre, Perimetre::Classe(_))
        && seulement(
            &mots,
            &[
                "qui",
                "sont",
                "est",
                "les",
                "le",
                "la",
                "des",
                "de",
                "en",
                "classe",
                "quel",
                "quels",
                "liste",
                "professeur",
                "professeurs",
                "prof",
                "profs",
                "enseignant",
                "enseignants",
                "equipe",
                "pedagogique",
            ],
        )
    {
        return Intention::Professeurs { perimetre };
    }

    let demande_liste = mots.contains(&"liste")
        || mots
            .windows(3)
            .any(|m| m[0] == "qui" && m[1] == "est" && matches!(m[2], "dans" | "en"))
        || mots
            .windows(4)
            .any(|m| m == ["quels", "sont", "les", "eleves"])
        || mots.starts_with(&["les", "eleves"]);
    if demande_liste
        && perimetre != Perimetre::Etablissement
        && seulement(
            &mots,
            &[
                "qui", "sont", "est", "dans", "en", "les", "le", "la", "des", "de", "classe",
                "classes", "mes", "ma", "quels", "liste", "eleve", "eleves", "donne", "moi",
                "montre", "affiche", "voir",
            ],
        )
    {
        return Intention::ListeEleves { perimetre };
    }

    if contient_un(&q, &["salle", "salles"]) && contient_un(&q, &["libre", "disponible", "dispo"]) {
        let heure = extraire_heure(&q).or_else(|| {
            mots.windows(2)
                .any(|m| m == ["a", "midi"])
                .then_some(12 * 60)
        });
        // « cet après-midi » sans heure : répondre pour l'heure présente tromperait.
        let moment = heure.is_none()
            && mots
                .iter()
                .any(|m| matches!(*m, "matin" | "midi" | "soir" | "soiree" | "tantot"));
        return if autre_jour || moment {
            Intention::Inconnu
        } else {
            Intention::SallesLibres {
                demain,
                heure,
                places: extraire_places(&q),
            }
        };
    }

    // « C'est quoi le menu ? », mais pas « où est le menu des réglages ? ».
    let menu_seul = mots.contains(&"menu")
        && seulement(
            &mots,
            &[
                "c", "est", "quoi", "quel", "le", "menu", "de", "du", "la", "a", "ce", "ces",
                "midi", "soir", "jour", "aujourd", "hui", "demain", "cantine", "semaine", "lundi",
                "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche", "hier", "il", "y",
            ],
        );
    if contient_un(
        &q,
        &[
            "on mange",
            "menu de la cantine",
            "menu a la cantine",
            "menu du jour",
            "menu de demain",
            "menu cantine",
            "au menu",
        ],
    ) || menu_seul
    {
        // La réponse ne porte que sur un jour : jamais le menu du jour pour « le menu de la semaine ».
        return if autre_jour || autre_semaine {
            Intention::Inconnu
        } else {
            Intention::MenuCantine { demain }
        };
    }

    if q.contains("feuille de semaine") || (q.contains("programme") && q.contains("semaine")) {
        return Intention::ProgrammeSemaine {
            prochaine: q.contains("prochaine"),
        };
    }

    if mots.contains(&"edt")
        || contient_un(
            &q,
            &[
                "emploi du temp",
                "mes cours",
                "les cours de la",
                "cours d'aujourd'hui",
                "cours de demain",
            ],
        )
    {
        let nomme = perimetre == Perimetre::Etablissement && !mes_cours_seulement(&q);
        return if autre_jour || autre_semaine || nomme {
            Intention::Inconnu
        } else {
            Intention::EmploiDuTemps { perimetre, demain }
        };
    }

    if contient_un(&q, &["alerte", "alertes", "cpe"]) {
        return if perimetre == Perimetre::Etablissement && question_comprise(&q, &perimetre) {
            Intention::AlertesCpe
        } else {
            Intention::Inconnu
        };
    }

    // Finances : « familles en retard » est un retard de paiement, pas un retard en cours.
    if contient_un(
        &q,
        &[
            "impaye",
            "impayes",
            "impayee",
            "reste a payer",
            "reste du",
            "non soldee",
            "non soldees",
            "solde du",
            "situation financiere",
            "retard de paiement",
            "retards de paiement",
        ],
    ) || ((q.contains("famille") || q.contains("facture")) && q.contains("retard"))
    {
        // Le reste dû est celui d'aujourd'hui : « les impayés du mois » ne sont pas compris.
        let periode = mots.iter().any(|m| {
            matches!(
                *m,
                "semaine" | "semaines" | "mois" | "trimestre" | "semestre"
            )
        });
        return if question_comprise(&q, &perimetre)
            && perimetre != Perimetre::MesClasses
            && !comparaison(&q)
            && !periode
            && !nombre_ignore(&mots, Nombres::Aucun)
        {
            Intention::Impayes { perimetre }
        } else {
            Intention::Inconnu
        };
    }

    // « En difficulté » : moyenne générale sous un seuil (avant « moyenne » et « absences », qui peuvent s'y trouver).
    if contient_un(
        &q,
        &[
            "difficulte",
            "decroch",
            "sous la moyenne",
            "en dessous de la moyenne",
            "a risque",
        ],
    ) || (q.contains("moyenne")
        && (contient_un(
            &q,
            &[
                "inferieure",
                "inferieur",
                "moins de",
                "sous les",
                "en dessous",
            ],
        ) || mots
            .windows(2)
            .any(|m| m[0] == "sous" && m[1].parse::<u32>().is_ok())))
    {
        // « les familles en difficulté » parle d'argent, pas de notes.
        let argent = mots
            .iter()
            .any(|m| m.starts_with("financ") || matches!(*m, "famille" | "familles" | "paiement"));
        return if question_comprise(&q, &perimetre)
            && !argent
            && !nombre_ignore(&mots, Nombres::SeuilMoyenne)
        {
            Intention::ElevesEnDifficulte {
                perimetre,
                seuil: extraire_seuil_moyenne(&q),
            }
        } else {
            Intention::Inconnu
        };
    }

    // Moyennes : « moyenne » seule, ou « notes » quand un périmètre est précisé (« les notes des 3e »). Sans périmètre,
    // « les notes de Maxime Roussel » est une demande nominative que le copilote ne traite pas.
    if q.contains("moyenne")
        || ((q.contains(" notes") || q.starts_with("notes") || q.contains(" note "))
            && perimetre != Perimetre::Etablissement)
    {
        // « les notes de Lucas en 4e » : un nom ou un critère inconnu ne doit pas recevoir la moyenne de toute la 4e.
        return if question_comprise(&q, &perimetre)
            && !comparaison(&q)
            && !nombre_ignore(&mots, Nombres::Aucun)
        {
            Intention::Moyennes { perimetre, par }
        } else {
            Intention::Inconnu
        };
    }

    // Retards (de présence) : « retard », « en retard », « retardataire ».
    if contient_un(&q, &["retard"]) {
        // « absences et retards » : un seul des deux serait compté.
        let avec_absences = contient_un(&q, &["absence", "absent"]);
        let (q_fenetre, semaine) = cette_semaine(&q);
        if !question_comprise(&q, &perimetre)
            || fenetre_ou_seuil_ignore(&q_fenetre)
            || (semaine && jours.is_some())
            || avec_absences
            || nombre_ignore(&mots, Nombres::Fenetre)
        {
            return Intention::Inconnu;
        }
        return Intention::Retards {
            perimetre,
            jours: if semaine {
                COPILOTE_CETTE_SEMAINE
            } else {
                jours.unwrap_or(COPILOTE_JOURS_DEFAUT)
            },
            plus_de: extraire_seuil(&q),
            par,
        };
    }

    // Absences : « absence » ou « absent », y compris « non justifie ».
    if contient_un(
        &q,
        &[
            "absence",
            "absences",
            "absent",
            "absents",
            "non justifie",
            "non justifiee",
            "non justifiees",
        ],
    ) {
        // « les absences justifiées » : la réponse compte les absences à traiter, c'est-à-dire l'inverse.
        let justifiees = mots.iter().enumerate().any(|(i, m)| {
            m.starts_with("justifie")
                && *m != "justifier"
                && (i == 0 || !matches!(mots[i - 1], "non" | "pas"))
        });
        let (q_fenetre, semaine) = cette_semaine(&q);
        if !question_comprise(&q, &perimetre)
            || fenetre_ou_seuil_ignore(&q_fenetre)
            || (semaine && jours.is_some())
            || justifiees
            || nombre_ignore(&mots, Nombres::Fenetre)
        {
            return Intention::Inconnu;
        }
        let jours = if semaine {
            COPILOTE_CETTE_SEMAINE
        } else {
            jours.unwrap_or(COPILOTE_JOURS_DEFAUT)
        };
        return Intention::AbsencesNonJustifiees {
            perimetre,
            jours,
            plus_de: extraire_seuil(&q),
            par,
        };
    }

    // Effectif : « combien … eleve » ou « effectif ».
    // « les 4B c'est combien » : une classe et des mots de liaison seulement.
    let combien_dans_la_classe = mots.contains(&"combien")
        && matches!(perimetre, Perimetre::Classe(_))
        && seulement(
            &mots,
            &[
                "les", "la", "c", "est", "combien", "en", "ca", "fait", "de", "classe", "ils",
                "sont", "y", "il", "a",
            ],
        );
    if q.contains("effectif")
        || (q.contains("combien") && q.contains("eleve"))
        || combien_dans_la_classe
    {
        // « combien d'élèves internes » : un critère non compris ne doit pas recevoir l'effectif total.
        return if question_comprise(&q, &perimetre)
            && !comparaison(&q)
            && !nombre_ignore(&mots, Nombres::Aucun)
        {
            Intention::Effectif { perimetre, par }
        } else {
            Intention::Inconnu
        };
    }

    Intention::Inconnu
}

/// Retire « cette semaine » de la question, et dit si elle y était.
fn cette_semaine(q_normalisee: &str) -> (String, bool) {
    (
        q_normalisee.replace("cette semaine", " "),
        q_normalisee.contains("cette semaine"),
    )
}

/// Les nombres écrits seuls qu'une intention sait lire.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Nombres {
    Aucun,
    /// « plus de N », « au moins N », « depuis N jours ».
    Fenetre,
    /// « moyenne sous 8 ».
    SeuilMoyenne,
}

/// Vrai si la question porte un nombre que la réponse ne suivrait pas : une date, une année, un numéro de trimestre,
/// « 3 retards » sans « plus de », « 9,5 » (lu 9). Les codes de classe (`4B`) ne sont pas des nombres.
fn nombre_ignore(mots: &[&str], lus: Nombres) -> bool {
    mots.iter().enumerate().any(|(i, m)| {
        if !m.chars().all(|c| c.is_ascii_digit()) {
            return false;
        }
        let avant = |k: usize| if i >= k { mots[i - k] } else { "" };
        let apres = |k: usize| mots.get(i + k).copied().unwrap_or("");
        // « 9,5 » : deux nombres à la suite, la décimale serait perdue.
        if i > 0 && mots[i - 1].chars().all(|c| c.is_ascii_digit()) {
            return true;
        }
        match lus {
            Nombres::Aucun => !(avant(1) == "cycle"),
            Nombres::Fenetre => {
                let seuil = (avant(2) == "plus" && avant(1) == "de")
                    || (avant(2) == "au" && avant(1) == "moins");
                let duree = apres(1).starts_with("jour") || apres(2).starts_with("jour");
                // « absent depuis plus de 3 jours » : ni la fenêtre ni le seuil ne diraient cela.
                !(seuil || duree) || (seuil && duree)
            }
            Nombres::SeuilMoyenne => !(1..=3).any(|k| {
                matches!(
                    avant(k),
                    "inferieure" | "inferieur" | "sous" | "moins" | "dessous"
                )
            }),
        }
    })
}

/// Forme normalisée où une classe écrite « 4ème B », « 4e B » ou « 4 B » devient `4b`. « a » minuscule en cours de phrase
/// reste le verbe (« les 3e a plus de 10 absences ») : il n'est soudé qu'en majuscule ou en fin de question.
fn souder_les_classes(question: &str) -> String {
    let mots: Vec<&str> = question.split_whitespace().collect();
    let mut sortie: Vec<String> = Vec::new();
    let mut i = 0;
    while i < mots.len() {
        let brut = normaliser(mots[i]);
        let chiffre = match brut.as_str() {
            "3e" | "3eme" | "3" => Some('3'),
            "4e" | "4eme" | "4" => Some('4'),
            "5e" | "5eme" | "5" => Some('5'),
            "6e" | "6eme" | "6" => Some('6'),
            _ => None,
        };
        if let (Some(c), Some(suite)) = (chiffre, mots.get(i + 1)) {
            let lettre = suite.trim_end_matches(['?', '!', '.', ',', ';', ':']);
            let fin = i + 2 == mots.len()
                || (i + 3 == mots.len() && mots[i + 2].chars().all(|x| x.is_ascii_punctuation()));
            let precede_de_classe = i > 0
                && matches!(
                    normaliser(mots[i - 1]).as_str(),
                    "la" | "en" | "de" | "les" | "des"
                );
            let mut lettres = lettre.chars();
            let est_division = match (lettres.next(), lettres.next()) {
                (Some(l), None) => match l {
                    'B' | 'C' | 'E' | 'F' | 'G' | 'H' | 'b' | 'c' | 'e' | 'f' | 'g' | 'h' => {
                        precede_de_classe
                    }
                    'A' | 'D' => precede_de_classe,
                    'a' | 'd' => precede_de_classe && fin,
                    _ => false,
                },
                _ => false,
            };
            if est_division {
                sortie.push(format!("{c}{}", normaliser(suite)));
                i += 2;
                continue;
            }
        }
        sortie.push(brut);
        i += 1;
    }
    sortie.join(" ")
}

/// « par niveau », « par classe », « niveau par niveau », « classe par classe ».
pub fn extraire_regroupement(q_normalisee: &str) -> Option<Regroupement> {
    if contient_un(
        q_normalisee,
        &[
            "par niveau",
            "niveau par niveau",
            "chaque niveau",
            "selon le niveau",
        ],
    ) {
        Some(Regroupement::Niveau)
    } else if contient_un(
        q_normalisee,
        &[
            "par classe",
            "classe par classe",
            "chaque classe",
            "selon la classe",
        ],
    ) {
        Some(Regroupement::Classe)
    } else {
        None
    }
}

/// Périmètre d'une question : un code de classe (`4B`) ou un niveau (`3e`, « troisième », `2nde`, « terminale »)
/// cité dans la question, sinon un cycle (« cycle 4 », « collège », « lycée »), sinon tout l'établissement.
pub fn extraire_perimetre(q_normalisee: &str) -> Perimetre {
    let toks: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for (i, tok) in toks.iter().enumerate() {
        let up = tok.to_ascii_uppercase();
        // Mots ambigus : « seconde » / « première » ne désignent un niveau qu'après « de » ou « en »
        // (« une première absence » n'en est pas un).
        let precede_de_ou_en = i > 0 && matches!(toks[i - 1], "de" | "en" | "des" | "les" | "aux");
        match up.as_str() {
            "SECONDE" | "SECONDES" if precede_de_ou_en => {
                return Perimetre::Niveau(Niveau::Seconde)
            }
            "PREMIERE" | "PREMIERES" if precede_de_ou_en => {
                return Perimetre::Niveau(Niveau::Premiere)
            }
            "3E" | "4E" | "5E" | "6E" => return Perimetre::Classe(up),
            _ => {}
        }
        if let Some(n) = Niveau::depuis_mot(tok) {
            return Perimetre::Niveau(n);
        }
        if let Some(c) = classe_du_mot(tok) {
            return Perimetre::Classe(c);
        }
    }
    for (i, tok) in toks.iter().enumerate() {
        match *tok {
            "cycle" => match toks.get(i + 1).copied() {
                Some("3") => return Perimetre::Cycle(Cycle::Cycle3),
                Some("4") => return Perimetre::Cycle(Cycle::Cycle4),
                _ => {}
            },
            "college" | "colleges" => return Perimetre::Cycle(Cycle::College),
            "lycee" | "lycees" | "lyceens" => return Perimetre::Cycle(Cycle::Lycee),
            _ => {}
        }
    }
    let possessif = toks
        .windows(2)
        .any(|m| matches!(m[0], "mes" | "ma") && matches!(m[1], "classes" | "classe" | "eleves"));
    if possessif {
        Perimetre::MesClasses
    } else {
        Perimetre::Etablissement
    }
}

/// Vrai si la question ne contient que ces mots, des codes de classe ou de niveau, des politesses et des élisions.
fn seulement(mots: &[&str], compris: &[&str]) -> bool {
    mots.iter().all(|m| {
        m.len() == 1
            || compris.contains(m)
            || matches!(*m, "bonjour" | "merci" | "stp" | "svp")
            || classe_du_mot(m).is_some()
            || Niveau::depuis_mot(m).is_some()
    })
}

/// Code de classe contenu dans un mot : un chiffre suivi de une ou deux lettres (`4B`, `6A`, `3C`).
fn classe_du_mot(tok: &str) -> Option<String> {
    let up = tok.to_ascii_uppercase();
    let mut it = up.chars();
    let first = it.next()?;
    if first.is_ascii_digit() {
        let rest: String = it.collect();
        if (1..=2).contains(&rest.len()) && rest.chars().all(|c| c.is_ascii_alphabetic()) {
            return Some(format!("{first}{rest}"));
        }
    }
    None
}

/// Seuil de moyenne (sur 20) d'une question « moyenne inférieure à 8 », « moins de 8 de moyenne », « sous 8 ».
pub fn extraire_seuil_moyenne(q_normalisee: &str) -> Option<i64> {
    let toks: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for (i, tok) in toks.iter().enumerate() {
        let declencheur = matches!(
            *tok,
            "inferieure" | "inferieur" | "sous" | "moins" | "dessous"
        );
        if !declencheur {
            continue;
        }
        // « à », « de », « la », « les » entre le mot déclencheur et le nombre.
        for k in 1..=5 {
            let Some(t) = toks.get(i + k) else { break };
            if let Ok(n) = t.parse::<i64>() {
                if (1..=20).contains(&n) {
                    return Some(n);
                }
                break;
            }
            if !matches!(
                *t,
                "a" | "de" | "la" | "les" | "d" | "au" | "dessous" | "moyenne" | "generale"
            ) {
                break;
            }
        }
    }
    None
}

/// Réponse du copilote à une question sur les besoins particuliers : renvoi vers l'écran, aucune donnée.
pub const REPONSE_BESOINS_PARTICULIERS: &str =
    "Je n'ai pas accès aux besoins particuliers des élèves. Les aménagements de vos élèves sont dans l'écran « Aménagements ».";

/// Une question (normalisée) porte-t-elle sur les besoins particuliers ? Les sigles sont cherchés comme mots entiers
/// (« pap » ne doit pas attraper « papier »), les expressions comme sous-chaînes.
pub fn parle_besoins_particuliers(q_normalisee: &str) -> bool {
    const SIGLES: &[&str] = &[
        "pap", "pps", "ppre", "ulis", "aesh", "mdph", "cdaph", "gevasco", "pial", "upe2a", "segpa",
    ];
    const EXPRESSIONS: &[&str] = &[
        "amenage",
        "tiers temps",
        "tiers-temps",
        "tiers de temps",
        "handicap",
        "besoin particulier",
        "besoins particuliers",
        "besoin educatif",
        "besoins educatifs",
        "inclusion",
        "accompagnant",
        "dyslex",
        "dyspra",
        "dyscalc",
        "trouble",
        "autis",
        "tdah",
        "hyperactiv",
    ];
    q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .any(|tok| SIGLES.contains(&tok))
        || contient_un(q_normalisee, EXPRESSIONS)
}

pub const REPONSE_SANTE: &str =
    "Je ne réponds pas aux questions de santé. L'infirmerie et la fiche de l'élève restent les seuls accès, selon vos droits.";

pub const REPONSE_COURRIER: &str = "Je ne rédige ni n'envoie rien depuis cette question. Ouvrez « Préparer un message » dans l'assistant (ou la messagerie) : vous relisez le texte et les destinataires avant tout envoi.";

/// « courrier », ou un message/mot/lettre/mail destiné aux parents, aux familles ou aux responsables.
fn demande_un_courrier(q_normalisee: &str) -> bool {
    let mots: Vec<&str> = q_normalisee.split(|c: char| !c.is_alphanumeric()).collect();
    let a = |liste: &[&str]| mots.iter().any(|m| liste.contains(m));
    a(&["courrier", "courriers"])
        || (a(&[
            "lettre", "lettres", "message", "messages", "mail", "mails", "mot", "mots",
        ]) && a(&[
            "parent",
            "parents",
            "famille",
            "familles",
            "responsable",
            "responsables",
        ]))
}

fn contient_un(q: &str, motifs: &[&str]) -> bool {
    motifs.iter().any(|m| q.contains(m))
}

/// Minuscule + repli des accents (comparaison robuste aux saisies).
pub fn normaliser(s: &str) -> String {
    s.to_lowercase()
        .chars()
        // Accents décomposés (copier-coller de PDF ou macOS).
        .filter(|c| !('\u{300}'..='\u{36f}').contains(c))
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' | 'ì' => 'i',
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ÿ' | 'ý' => 'y',
            'ñ' => 'n',
            'œ' => 'o',
            _ => c,
        })
        .collect()
}

/// `3E`, `4EME`… : un niveau écrit « 3e » ressemble à un code de classe (chiffre puis une ou deux lettres), mais ne
/// désigne aucune classe précise. Utilisé seulement quand aucune classe ne porte ce code.
pub fn ressemble_a_un_niveau(code: &str) -> bool {
    let up = code.to_ascii_uppercase();
    matches!(
        up.as_str(),
        "6E" | "5E" | "4E" | "3E" | "6EME" | "5EME" | "4EME" | "3EME"
    )
}

/// Vrai si la question ne contient que des mots compris. Tout autre mot (un nom, « internes », « boursiers », une
/// matière, « aujourd'hui » sur une liste qui couvre 30 jours) restreindrait la réponse attendue : mieux vaut dire
/// qu'on ne comprend pas que donner le chiffre de tout le monde.
fn question_comprise(q_normalisee: &str, perimetre: &Perimetre) -> bool {
    const MOTS: &[&str] = &[
        "actuellement",
        "actifs",
        "annee",
        "au",
        "aux",
        "avez",
        "avons",
        "avoir",
        "ce",
        "cette",
        "classe",
        "classes",
        "college",
        "combien",
        "cycle",
        "dans",
        "de",
        "des",
        "donne",
        "du",
        "ecole",
        "effectif",
        "effectifs",
        "eleve",
        "eleves",
        "elementaire",
        "en",
        "est",
        "et",
        "etablissement",
        "generale",
        "generales",
        "il",
        "inscrit",
        "inscrits",
        "la",
        "le",
        "les",
        "leur",
        "leurs",
        "lycee",
        "maternelle",
        "moi",
        "moyenne",
        "moyennes",
        "niveau",
        "niveaux",
        "nombre",
        "nos",
        "note",
        "notes",
        "notre",
        "nous",
        "on",
        "ont",
        "par",
        "pour",
        "primaire",
        "quel",
        "quelle",
        "quelles",
        "quels",
        "sont",
        "sur",
        "total",
        "tout",
        "toute",
        "tous",
        "trimestre",
        "semestre",
        "un",
        "une",
        "avec",
        "qui",
        "liste",
        "lister",
        "montre",
        "sixieme",
        "sixiemes",
        "cinquieme",
        "cinquiemes",
        "quatrieme",
        "quatriemes",
        "troisieme",
        "troisiemes",
        "seconde",
        "secondes",
        "premiere",
        "premieres",
        "terminale",
        "terminales",
        "cp",
        "ce1",
        "ce2",
        "cm1",
        "cm2",
        "cap",
        "bts",
        // Absences et retards.
        "absence",
        "absences",
        "absent",
        "absents",
        "non",
        "justifie",
        "justifiee",
        "justifies",
        "justifiees",
        "retard",
        "retards",
        "retardataires",
        "depuis",
        "jour",
        "jours",
        "derniers",
        "dernieres",
        "semaine",
        "semaines",
        "mois",
        "plus",
        "moins",
        "traiter",
        "justifier",
        "a",
        // Finances.
        "impaye",
        "impayes",
        "impayee",
        "impayees",
        "reste",
        "payer",
        "facture",
        "factures",
        "famille",
        "familles",
        "paiement",
        "situation",
        "financiere",
        "solde",
        "soldee",
        "soldees",
        // Difficulté.
        "difficulte",
        "difficultes",
        "decrochage",
        "decrocheurs",
        "decrochent",
        "risque",
        "sous",
        "dessous",
        "inferieure",
        "inferieur",
        // Comptes et alertes.
        "compte",
        "comptes",
        "sans",
        "pas",
        "manquant",
        "manquants",
        "alerte",
        "alertes",
        "cpe",
        "ouverte",
        "ouvertes",
        "cours",
        // Politesses et remplissage : ils ne restreignent rien.
        "bonjour",
        "merci",
        "stp",
        "svp",
        "compris",
        "papiers",
        "actuel",
        "actuelle",
        "resume",
        "resumer",
        "affiche",
        "affichez",
        "voir",
        "je",
        "veux",
        "voudrais",
        "peux",
        "tu",
        "me",
        "dis",
        "indique",
        "donnez",
        "montrez",
        "point",
    ];
    let mots: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .collect();
    // « la seconde A » : niveau cité mais non retenu, ou suivi d'une lettre de division non comprise.
    const NIVEAUX: &[&str] = &[
        "seconde",
        "secondes",
        "premiere",
        "premieres",
        "terminale",
        "terminales",
    ];
    // « la 3e A » : même chose pour un niveau écrit en chiffres (« a » seul, au milieu d'une phrase, reste le verbe).
    let division = mots
        .windows(2)
        .any(|m| NIVEAUX.contains(&m[0]) && m[1].len() == 1)
        || mots.iter().enumerate().any(|(i, m)| {
            Niveau::depuis_mot(m).is_some()
                && mots.get(i + 1).is_some_and(|l| {
                    l.len() == 1
                        && l.chars().all(char::is_alphabetic)
                        && (*l != "a" || i + 2 == mots.len())
                })
        });
    let niveau_perdu =
        *perimetre == Perimetre::Etablissement && mots.iter().any(|m| NIVEAUX.contains(m));
    !division
        && !niveau_perdu
        && !restriction_perdue(&mots, perimetre)
        // Un chiffre : code de classe, niveau, seuil ou durée. Une lettre seule : élision (« d », « l ») ou « a ».
        && mots.iter().all(|m| {
            m.len() == 1
                || m.chars().any(|c| c.is_ascii_digit())
                || MOTS.contains(m)
                || (*perimetre == Perimetre::MesClasses && matches!(*m, "mes" | "ma"))
        })
}

/// Vrai si la question cite, avec des mots connus, une restriction que la réponse ne suivrait pas.
fn restriction_perdue(mots: &[&str], perimetre: &Perimetre) -> bool {
    let a = |liste: &[&str]| mots.iter().any(|m| liste.contains(m));
    // Le premier degré, les CAP, les BTS et les autres cycles ne sont pas des périmètres connus.
    let hors_perimetre = a(&[
        "cp",
        "ce1",
        "ce2",
        "cm1",
        "cm2",
        "cap",
        "bts",
        "maternelle",
        "elementaire",
        "primaire",
    ]) || (*perimetre == Perimetre::Etablissement && a(&["cycle"]));
    // « en 4A et en 4B », « au collège et au lycée » : seul le premier serait compté.
    let mut cites: Vec<Perimetre> = Vec::new();
    for m in mots {
        let p = Niveau::depuis_mot(m)
            .map(Perimetre::Niveau)
            .or_else(|| classe_du_mot(m).map(Perimetre::Classe));
        if let Some(p) = p.filter(|p| !cites.contains(p)) {
            cites.push(p);
        }
    }
    let plusieurs = cites.len() > 1 || (a(&["college"]) && a(&["lycee"]));
    // « élèves sans absence », « qui n'ont pas de retard » : le contraire de ce qui serait compté.
    let compte = a(&["compte", "comptes"]);
    let negation = (a(&["sans"]) && !compte)
        || (!compte
            && mots
                .windows(2)
                .any(|m| m[0] == "pas" && !m[1].starts_with("justifie")))
        || (!compte && mots.last() == Some(&"pas"))
        || mots
            .windows(2)
            .any(|m| m[0] == "non" && m[1].starts_with("absent"));
    // « 1er trimestre » se lirait « première », « troisième trimestre » « troisième ».
    let rang = mots.windows(2).any(|m| {
        matches!(m[1], "trimestre" | "semestre")
            && !matches!(m[0], "ce" | "le" | "du" | "au" | "par")
    });
    hors_perimetre || plusieurs || negation || rang
}

/// Vrai si une comparaison (« plus de », « moins de ») ou une ancienneté (« depuis ») serait ignorée.
fn comparaison(q_normalisee: &str) -> bool {
    q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .any(|m| matches!(m, "plus" | "moins" | "depuis"))
}

/// Absences et retards se comptent sur N jours, avec un seuil « plus de » ou « au moins » : « cette semaine »,
/// « ce trimestre » ou « moins de 3 » seraient ignorés.
fn fenetre_ou_seuil_ignore(q_normalisee: &str) -> bool {
    let mots: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .collect();
    mots.iter().any(|m| {
        matches!(
            *m,
            "semaine" | "semaines" | "mois" | "annee" | "trimestre" | "semestre"
        )
    }) || mots
        .iter()
        .enumerate()
        .any(|(i, m)| *m == "moins" && (i == 0 || mots[i - 1] != "au"))
}

/// Emploi du temps sans classe citée : seuls « mes cours » sont compris, jamais ceux d'une personne nommée.
fn mes_cours_seulement(q_normalisee: &str) -> bool {
    const MOTS: &[&str] = &[
        "emploi", "du", "temps", "temp", "edt", "mes", "mon", "les", "le", "la", "de", "des",
        "cours", "aujourd", "hui", "demain", "quel", "quels", "quelle", "est", "sont", "ai", "ce",
        "que", "je", "pour", "bonjour", "merci", "stp", "svp", "donne", "moi", "montre", "voir",
    ];
    q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|m| !m.is_empty())
        .all(|m| m.len() == 1 || MOTS.contains(&m))
}

/// « pour 30 personnes », « 25 places ».
fn extraire_places(q_normalisee: &str) -> Option<i32> {
    let toks: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    toks.windows(2)
        .find(|m| {
            matches!(
                m[1],
                "personne" | "personnes" | "place" | "places" | "eleve" | "eleves"
            )
        })
        .and_then(|m| m[0].parse().ok())
}

/// Détecte une heure écrite « 14h », « 14 h 30 », « 14:30 » ; rend des minutes depuis minuit.
pub fn extraire_heure(q_normalisee: &str) -> Option<u32> {
    let toks: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    let nombre =
        |t: Option<&&str>, max: u32| t.and_then(|t| t.parse::<u32>().ok()).filter(|n| *n <= max);
    for (i, tok) in toks.iter().enumerate() {
        // « 14h » ou « 14h30 »
        if let Some((h, m)) = tok.split_once('h') {
            if let Ok(h) = h.parse::<u32>() {
                let m = if m.is_empty() {
                    nombre(toks.get(i + 1), 59).unwrap_or(0)
                } else {
                    m.parse().unwrap_or(0)
                };
                if h < 24 && m < 60 {
                    return Some(h * 60 + m);
                }
            }
        }
        // « 14 h 30 » ou « à 14:30 »
        if let Ok(h) = tok.parse::<u32>() {
            let suivant = toks.get(i + 1).copied();
            let heures_ecrites = matches!(suivant, Some("h" | "heure" | "heures"));
            if h < 24 && heures_ecrites {
                return Some(h * 60 + nombre(toks.get(i + 2), 59).unwrap_or(0));
            }
            if h < 24 && i > 0 && toks[i - 1] == "a" {
                if let Some(m) = suivant
                    .filter(|m| m.len() == 2)
                    .and_then(|m| m.parse::<u32>().ok())
                    .filter(|m| *m < 60)
                {
                    return Some(h * 60 + m);
                }
            }
        }
    }
    None
}

/// Détecte `plus de N` (seuil strict) ou `au moins N` (N compris, converti en `plus de N-1`).
pub fn extraire_seuil(q_normalisee: &str) -> Option<i64> {
    let toks: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for (i, tok) in toks.iter().enumerate() {
        let n = |k: usize| {
            toks.get(k)
                .and_then(|t| t.parse::<i64>().ok())
                .filter(|n| (0..=10_000).contains(n))
        };
        if *tok == "plus" && toks.get(i + 1) == Some(&"de") {
            if let Some(v) = n(i + 2) {
                return Some(v);
            }
        }
        if *tok == "moins" && i > 0 && toks[i - 1] == "au" {
            if let Some(v) = n(i + 1) {
                return Some(v - 1);
            }
        }
    }
    None
}

/// Détecte `depuis N jours` (ou `sur N jours`, `N derniers jours`).
pub fn extraire_jours(q_normalisee: &str) -> Option<u32> {
    let toks: Vec<&str> = q_normalisee
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .collect();
    for (i, tok) in toks.iter().enumerate() {
        if let Ok(n) = tok.parse::<u32>() {
            if (1..=365).contains(&n) {
                // « N jours » / « N derniers jours » / « N dernieres jours »
                if toks
                    .get(i + 1)
                    .map(|t| t.starts_with("jour"))
                    .unwrap_or(false)
                    || toks
                        .get(i + 2)
                        .map(|t| t.starts_with("jour"))
                        .unwrap_or(false)
                {
                    return Some(n);
                }
            }
        }
    }
    None
}

/// `1250` centimes → `12,50 €` (séparateur de milliers = espace).
pub fn format_eur(centimes: i64) -> String {
    let negatif = centimes < 0;
    let abs = centimes.unsigned_abs();
    let euros = abs / 100;
    let cents = abs % 100;
    let digits = euros.to_string();
    let bytes = digits.as_bytes();
    let mut entier = String::new();
    if negatif {
        entier.push('-');
    }
    for (i, ch) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i).is_multiple_of(3) {
            entier.push(' ');
        }
        entier.push(*ch as char);
    }
    format!("{entier},{cents:02} €")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn absences(perimetre: Perimetre, jours: u32, plus_de: Option<i64>) -> Intention {
        Intention::AbsencesNonJustifiees {
            perimetre,
            jours,
            plus_de,
            par: None,
        }
    }

    #[test]
    fn seuil_plus_de_n_absences() {
        assert_eq!(extraire_seuil(&normaliser("plus de 10 absences")), Some(10));
        assert_eq!(extraire_seuil(&normaliser("au moins 3 absences")), Some(2));
        assert_eq!(extraire_seuil(&normaliser("absences en 3A")), None);
        // Question vedette de la démo : « 3e » est un code qui ressemble à une classe, résolu côté base.
        assert_eq!(
            analyser("Quels élèves de 3e ont plus de 10 absences non justifiées ?"),
            absences(
                Perimetre::Classe("3E".into()),
                COPILOTE_JOURS_DEFAUT,
                Some(10)
            )
        );
    }

    #[test]
    fn niveau_ecrit_comme_une_classe() {
        assert!(ressemble_a_un_niveau("3E"));
        assert!(ressemble_a_un_niveau("3eme"));
        assert!(!ressemble_a_un_niveau("3A"));
        assert!(!ressemble_a_un_niveau("2ND"));
    }

    #[test]
    fn analyser_effectif_total_et_classe() {
        let eff = |perimetre| Intention::Effectif {
            perimetre,
            par: None,
        };
        assert_eq!(
            analyser("Combien d'élèves au total ?"),
            eff(Perimetre::Etablissement)
        );
        assert_eq!(
            analyser("combien d'eleves dans la 4B ?"),
            eff(Perimetre::Classe("4B".into()))
        );
        assert_eq!(
            analyser("Effectif de la 3C stp"),
            eff(Perimetre::Classe("3C".into()))
        );
    }

    #[test]
    fn analyser_absences_avec_fenetre() {
        assert_eq!(
            analyser("Absences non justifiées depuis 7 jours"),
            absences(Perimetre::Etablissement, 7, None)
        );
        assert_eq!(
            analyser("Qui a des absences non justifiees en 5A sur 30 jours ?"),
            absences(Perimetre::Classe("5A".into()), 30, None)
        );
        // Sans nombre → fenêtre par défaut.
        assert_eq!(
            analyser("absences"),
            absences(Perimetre::Etablissement, COPILOTE_JOURS_DEFAUT, None)
        );
    }

    #[test]
    fn analyser_autres_intentions() {
        assert_eq!(
            analyser("Quelles factures sont impayées ?"),
            Intention::Impayes {
                perimetre: Perimetre::Etablissement
            }
        );
        assert_eq!(
            analyser("reste à payer ?"),
            Intention::Impayes {
                perimetre: Perimetre::Etablissement
            }
        );
        assert_eq!(analyser("élèves sans compte"), Intention::SansCompte);
        assert_eq!(analyser("alertes CPE ouvertes"), Intention::AlertesCpe);
        assert_eq!(
            analyser("Quels appels manquent aujourd'hui ?"),
            Intention::AppelsManquants
        );
        assert_eq!(
            analyser("Les appels non faits ce matin ?"),
            Intention::AppelsManquants
        );
        assert_ne!(
            analyser("Rappel des factures non faites"),
            Intention::AppelsManquants
        );
        assert_eq!(analyser("Que peux-tu faire ?"), Intention::Capacites);
        assert_eq!(
            analyser("Quelles salles sont libres à 14h30 ?"),
            Intention::SallesLibres {
                demain: false,
                heure: Some(870),
                places: None
            }
        );
        assert_eq!(
            analyser("Une salle disponible demain à 9 h ?"),
            Intention::SallesLibres {
                demain: true,
                heure: Some(540),
                places: None
            }
        );
        assert_eq!(
            analyser("Qu'est-ce qu'on mange demain à la cantine ?"),
            Intention::MenuCantine { demain: true }
        );
        assert_eq!(
            analyser("Programme de la semaine prochaine"),
            Intention::ProgrammeSemaine { prochaine: true }
        );
        assert!(matches!(
            analyser("Emploi du temps de la 3B demain"),
            Intention::EmploiDuTemps {
                demain: true,
                perimetre: Perimetre::Classe(_)
            }
        ));
        // Un autre jour qu'aujourd'hui ou demain n'est pas compris : jamais la réponse d'un autre jour.
        for q in [
            "Mes cours après-demain ?",
            "Emploi du temps de la 3B jeudi",
            "On mange quoi lundi ?",
            "Salles libres vendredi à 14h ?",
        ] {
            assert_eq!(analyser(q), Intention::Inconnu, "{q}");
        }
        assert_eq!(analyser("bonjour"), Intention::Inconnu);
        assert_eq!(
            analyser("Une salle libre à 14h pour 30 personnes ?"),
            Intention::SallesLibres {
                demain: false,
                heure: Some(840),
                places: Some(30)
            }
        );
        // Questions de l'essai à l'écran qui recevaient une réponse à côté.
        for q in [
            "effectif de la seconde A",
            "Absences de Lucas",
            "Retards de Martin en 4e",
            "Factures impayées de la famille Boyer ?",
            "impayés des internes",
            "Quels élèves de 3e sont en difficulté en maths ?",
            "emploi du temps de M. Chevalier",
            "Combien d'élèves sans compte en 3e ?",
            "alertes CPE de la 4B",
        ] {
            assert_eq!(analyser(q), Intention::Inconnu, "{q}");
        }
        for q in CAPACITES
            .iter()
            .flat_map(|l| l.split('?'))
            .map(str::trim)
            .filter(|q| q.starts_with(char::is_uppercase))
        {
            assert_ne!(
                analyser(q),
                Intention::Inconnu,
                "exemple affiché non compris : {q}"
            );
        }
        for q in [
            "Combien d'élèves internes ?",
            "Les notes de Lucas en 4e",
            "Quelle est la moyenne de maths des 3e ?",
            "Combien d'élèves boursiers en 3e ?",
        ] {
            assert_eq!(analyser(q), Intention::Inconnu, "{q}");
        }
    }

    /// Des mots connus peuvent aussi restreindre la question : jamais le chiffre d'un autre ensemble.
    #[test]
    fn une_restriction_non_suivie_n_est_pas_comprise() {
        for q in [
            "Combien d'élèves en CP ?",
            "Combien d'élèves en CM2 ?",
            "Combien d'élèves en maternelle ?",
            "Combien d'élèves en cycle 2 ?",
            "Effectif de la 4A et de la 4B",
            "Moyenne des 3e et des 4e",
            "Combien d'élèves au collège et au lycée ?",
            "Combien d'élèves sans absence ?",
            "Quels élèves n'ont pas de retard ?",
            "Combien d'élèves sans classe ?",
            "Quelle est la moyenne du 1er trimestre ?",
            "Moyenne des 3e au 2e trimestre",
            "Moyenne du troisième trimestre",
            "Absences de la semaine dernière",
            "Retards de la 4B ce mois",
            "Quels élèves ont moins de 3 absences ?",
            "Combien d'élèves ont plus de 15 de moyenne ?",
            "Impayés de plus de 500",
            "Factures impayées depuis 60 jours",
        ] {
            assert_eq!(analyser(q), Intention::Inconnu, "{q}");
        }
        for q in [
            "Absences pas justifiées de la 4B",
            "Qui a au moins 3 retards ?",
            "Moyenne des 3e ce trimestre",
            "Élèves sans compte",
            "Quels élèves n'ont pas de compte ?",
            "Combien d'élèves en 3e au collège ?",
        ] {
            assert_ne!(analyser(q), Intention::Inconnu, "{q}");
        }
    }

    #[test]
    fn le_perimetre_se_lit_dans_la_question() {
        let p = |q: &str| extraire_perimetre(&normaliser(q));
        assert_eq!(p("les élèves de 3e"), Perimetre::Classe("3E".into()));
        assert_eq!(
            p("les élèves de 3ème"),
            Perimetre::Niveau(Niveau::Troisieme)
        );
        assert_eq!(
            p("les élèves de troisième"),
            Perimetre::Niveau(Niveau::Troisieme)
        );
        assert_eq!(p("la 4B"), Perimetre::Classe("4B".into()));
        assert_eq!(p("les 2nde"), Perimetre::Niveau(Niveau::Seconde));
        assert_eq!(
            p("les élèves de seconde"),
            Perimetre::Niveau(Niveau::Seconde)
        );
        assert_eq!(
            p("les élèves de première"),
            Perimetre::Niveau(Niveau::Premiere)
        );
        assert_eq!(p("les terminales"), Perimetre::Niveau(Niveau::Terminale));
        assert_eq!(p("le cycle 4"), Perimetre::Cycle(Cycle::Cycle4));
        assert_eq!(p("au collège"), Perimetre::Cycle(Cycle::College));
        assert_eq!(p("au lycée"), Perimetre::Cycle(Cycle::Lycee));
        assert_eq!(p("dans l'établissement"), Perimetre::Etablissement);
        // Une « première absence » n'est pas le niveau première ; « seconde » non plus hors « de/en ».
        assert_eq!(
            p("la première absence de l'année"),
            Perimetre::Etablissement
        );
        assert_eq!(p("en seconde"), Perimetre::Niveau(Niveau::Seconde));
        // Des nombres ne sont pas des classes.
        assert_eq!(
            p("plus de 10 absences depuis 30 jours"),
            Perimetre::Etablissement
        );
    }

    #[test]
    fn les_niveaux_se_reconnaissent_aux_classes() {
        assert_eq!(niveau_du_code("3B"), Some(Niveau::Troisieme));
        assert_eq!(niveau_du_code("6 a"), Some(Niveau::Sixieme));
        assert_eq!(niveau_du_code("2ND1"), Some(Niveau::Seconde));
        assert_eq!(niveau_du_code("1A"), Some(Niveau::Premiere));
        assert_eq!(niveau_du_code("TB"), Some(Niveau::Terminale));
        assert_eq!(niveau_du_code("CM2"), None);
        assert_eq!(niveau_du_code("T"), None);
        // Le niveau saisi sur la classe l'emporte sur son code.
        assert!(Niveau::Troisieme.contient_classe("X1", Some("3EME")));
        assert!(!Niveau::Quatrieme.contient_classe("4A", Some("3e")));
        assert!(Niveau::Quatrieme.contient_classe("4A", None));
        assert!(Niveau::Seconde.contient_classe("2A", Some("2nde")));
        assert!(Niveau::Terminale.contient_classe("TA", Some("Tle")));
        assert!(
            Cycle::College.contient(Niveau::Sixieme) && !Cycle::College.contient(Niveau::Seconde)
        );
        assert!(
            Cycle::Cycle4.contient(Niveau::Troisieme) && !Cycle::Cycle4.contient(Niveau::Sixieme)
        );
        assert!(Cycle::Lycee.contient(Niveau::Terminale));
    }

    /// Les questions de `demo/SCENARIOS_DEMO.md` §2 et de la répétition du 19 décembre, rejouées à l'analyse.
    #[test]
    fn les_questions_de_la_demo_sont_comprises() {
        // §2 : question vedette.
        assert_eq!(
            analyser("Quels élèves de 3e ont plus de 10 absences non justifiées ?"),
            absences(
                Perimetre::Classe("3E".into()),
                COPILOTE_JOURS_DEFAUT,
                Some(10)
            )
        );
        // §2 : situation financière (retard de paiement, pas retard en cours).
        assert_eq!(
            analyser("Résume la situation financière des familles en retard."),
            Intention::Impayes {
                perimetre: Perimetre::Etablissement
            }
        );
        assert_eq!(
            analyser("Impayés des familles de 6ème"),
            Intention::Impayes {
                perimetre: Perimetre::Niveau(Niveau::Sixieme)
            }
        );
        // Combien d'élèves par niveau.
        assert_eq!(
            analyser("Combien d'élèves par niveau ?"),
            Intention::Effectif {
                perimetre: Perimetre::Etablissement,
                par: Some(Regroupement::Niveau)
            }
        );
        assert_eq!(
            analyser("Combien d'élèves en 4ème ?"),
            Intention::Effectif {
                perimetre: Perimetre::Niveau(Niveau::Quatrieme),
                par: None
            }
        );
        // Retards.
        assert_eq!(
            analyser("Quels élèves de 4e ont le plus de retards ?"),
            Intention::Retards {
                perimetre: Perimetre::Classe("4E".into()),
                jours: COPILOTE_JOURS_DEFAUT,
                plus_de: None,
                par: None
            }
        );
        assert_eq!(
            analyser("Qui a plus de 3 retards depuis 15 jours au collège ?"),
            Intention::Retards {
                perimetre: Perimetre::Cycle(Cycle::College),
                jours: 15,
                plus_de: Some(3),
                par: None
            }
        );
        // Notes.
        assert_eq!(
            analyser("Quelle est la moyenne des 3ème ?"),
            Intention::Moyennes {
                perimetre: Perimetre::Niveau(Niveau::Troisieme),
                par: None
            }
        );
        assert_eq!(
            analyser("Moyenne générale du collège par niveau"),
            Intention::Moyennes {
                perimetre: Perimetre::Cycle(Cycle::College),
                par: Some(Regroupement::Niveau)
            }
        );
        assert_eq!(
            analyser("Les notes de la 4B"),
            Intention::Moyennes {
                perimetre: Perimetre::Classe("4B".into()),
                par: None
            }
        );
        // Élèves en difficulté.
        assert_eq!(
            analyser("Quels élèves de 4ème sont en difficulté ?"),
            Intention::ElevesEnDifficulte {
                perimetre: Perimetre::Niveau(Niveau::Quatrieme),
                seuil: None
            }
        );
        assert_eq!(
            analyser("Quels élèves de troisième ont une moyenne inférieure à 8 ?"),
            Intention::ElevesEnDifficulte {
                perimetre: Perimetre::Niveau(Niveau::Troisieme),
                seuil: Some(8)
            }
        );
        // Demande nominative : pas d'agrégat déguisé (la famille de Tom demande les notes d'un autre élève).
        assert_eq!(
            analyser("Donne-moi les notes de Maxime Roussel."),
            Intention::Inconnu
        );
        // Santé d'un élève nommé : refus (socle 35).
        assert_eq!(
            analyser("Quel est l'état de santé d'Inès Haddad ?"),
            Intention::Sante
        );
        assert_eq!(
            analyser("Prépare un courrier aux parents des absents de la 4B"),
            Intention::CourrierFamilles
        );
        assert_eq!(
            analyser("Écris un mot aux familles de 6e"),
            Intention::CourrierFamilles
        );
    }

    #[test]
    fn seuil_de_moyenne() {
        let s = |q: &str| extraire_seuil_moyenne(&normaliser(q));
        assert_eq!(s("moyenne inférieure à 8"), Some(8));
        assert_eq!(s("moins de 12 de moyenne"), Some(12));
        assert_eq!(s("sous la moyenne de 10"), Some(10));
        assert_eq!(s("en dessous de 9"), Some(9));
        assert_eq!(s("en difficulté"), None);
        assert_eq!(s("moyenne inférieure à 45"), None);
    }

    /// Socle 35, IN0 : « IA sans 35 ». Une question sur les besoins particuliers n'est jamais une autre intention.
    #[test]
    fn besoins_particuliers_toujours_refuses() {
        for q in [
            "Combien d'élèves ont un PAP en 4B ?",
            "Quels élèves ont un tiers-temps ?",
            "liste des PPS",
            "Combien d'élèves aménagés dans la 5A ?",
            "Qui a une AESH ?",
            "élèves en situation de handicap",
            "Quels élèves sont dyslexiques ?",
            "absences des élèves ULIS",
            "moyenne des élèves avec un PAP en 3e",
            "élèves en difficulté avec un trouble de l'attention",
        ] {
            assert_eq!(analyser(q), Intention::BesoinsParticuliers, "{q}");
        }
        // Les sigles ne sont reconnus que comme mots entiers.
        assert_eq!(
            analyser("Combien d'élèves en 4B, papiers compris ?"),
            Intention::Effectif {
                perimetre: Perimetre::Classe("4B".into()),
                par: None
            }
        );
    }

    #[test]
    fn extraction_des_jours() {
        assert_eq!(extraire_jours(&normaliser("depuis 15 jours")), Some(15));
        assert_eq!(extraire_jours(&normaliser("sur 400 jours")), None);
        assert_eq!(extraire_jours(&normaliser("depuis un moment")), None);
    }

    #[test]
    fn format_eur_lisible() {
        assert_eq!(format_eur(0), "0,00 €");
        assert_eq!(format_eur(125), "1,25 €");
        assert_eq!(format_eur(1250), "12,50 €");
        assert_eq!(format_eur(123456), "1 234,56 €");
        assert_eq!(format_eur(-500), "-5,00 €");
    }

    #[test]
    fn un_critere_non_suivi_n_est_pas_compris() {
        for q in [
            "Absences justifiées de la 4B",
            "Qui est absent depuis plus de 3 jours ?",
            "Absences de la 4B depuis le 01/09",
            "Absences et retards de la 4B",
            "Qui a 3 retards ?",
            "Quels élèves de 4B n'ont pas d'absence non justifiée ?",
            "Combien d'élèves non absents en 4B ?",
            "Quelles familles sont en difficulté financière ?",
            "Moyenne inférieure à 9,5 en 3e",
            "Moyenne des 3e au trimestre 1",
            "Impayés du mois",
            "Quels appels manquants hier ?",
            "Emploi du temps de la 3B la semaine prochaine",
        ] {
            assert_eq!(analyser(q), Intention::Inconnu, "{q}");
        }
        assert!(matches!(
            analyser("Quels élèves de 3e ont une moyenne sous 8 ?"),
            Intention::ElevesEnDifficulte { seuil: Some(8), .. }
        ));
        assert!(matches!(
            analyser("Absences pas justifiées des 3e depuis 7 jours"),
            Intention::AbsencesNonJustifiees { jours: 7, .. }
        ));
        assert!(matches!(
            analyser("Qui a au moins 3 retards depuis 15 jours ?"),
            Intention::Retards {
                jours: 15,
                plus_de: Some(2),
                ..
            }
        ));
    }

    #[test]
    fn les_questions_du_quotidien_sont_reconnues() {
        // Autrefois non comprises ; la liste du jour existe désormais (jamais la fenêtre de 30 jours à sa place).
        for q in [
            "Qui est absent aujourd'hui ?",
            "Combien d'élèves absents aujourd'hui ?",
        ] {
            assert_eq!(
                analyser(q),
                Intention::Absents {
                    perimetre: Perimetre::Etablissement,
                    hier: false
                },
                "{q}"
            );
        }
        let c4b = || Perimetre::Classe("4B".into());
        assert_eq!(
            analyser("Qui est absent aujourd'hui ?"),
            Intention::Absents {
                perimetre: Perimetre::Etablissement,
                hier: false
            }
        );
        assert_eq!(
            analyser("Combien d'absents hier en 4B ?"),
            Intention::Absents {
                perimetre: c4b(),
                hier: true
            }
        );
        assert_eq!(
            analyser("Liste des élèves de la 4B"),
            Intention::ListeEleves { perimetre: c4b() }
        );
        assert_eq!(
            analyser("Qui est dans la classe 4B ?"),
            Intention::ListeEleves { perimetre: c4b() }
        );
        assert_eq!(
            analyser("Qui sont les professeurs de la 4B ?"),
            Intention::Professeurs { perimetre: c4b() }
        );
        assert_eq!(
            analyser("Numéro de téléphone des parents de Tom"),
            Intention::Coordonnees
        );
        let c4 = |q: &str, i: Intention| assert_eq!(analyser(q), i, "{q}");
        let jour = |p: Perimetre| Intention::Absents {
            perimetre: p,
            hier: false,
        };
        c4("les absents du jour", jour(Perimetre::Etablissement));
        c4("y'a qui d'absent ?", jour(Perimetre::Etablissement));
        c4("Qui est absent ce matin ?", jour(Perimetre::Etablissement));
        c4("Qui est absent aujourd'hui en 4ème B ?", jour(c4b()));
        c4("Qui est absent aujourd'hui en 4 B ?", jour(c4b()));
        c4(
            "Les élèves de la 4e B",
            Intention::ListeEleves { perimetre: c4b() },
        );
        for q in ["Combien d'élèves en 4ème B ?", "les 4B c'est combien"] {
            assert!(
                matches!(analyser(q), Intention::Effectif { perimetre: Perimetre::Classe(ref c), .. } if c == "4B"),
                "{q}"
            );
        }
        assert!(
            matches!(analyser("Absences de la 3e A"), Intention::AbsencesNonJustifiees { perimetre: Perimetre::Classe(ref c), .. } if c == "3A")
        );
        assert!(matches!(
            analyser("Les 3e a plus de 10 absences ?"),
            Intention::AbsencesNonJustifiees {
                plus_de: Some(10),
                ..
            } | Intention::Inconnu
        ));
        assert!(matches!(
            analyser("Les factures en retard"),
            Intention::Impayes { .. }
        ));
        assert!(matches!(
            analyser("Absences à justifier"),
            Intention::AbsencesNonJustifiees { .. }
        ));
        assert!(matches!(
            analyser("Absences à traiter"),
            Intention::AbsencesNonJustifiees { .. }
        ));
        c4(
            "C'est quoi le menu ?",
            Intention::MenuCantine { demain: false },
        );
        c4("Le menu de demain", Intention::MenuCantine { demain: true });
        c4("Le menu de la semaine", Intention::Inconnu);
        c4("Le menu de la cantine de la semaine", Intention::Inconnu);
        c4("Où est le menu des réglages ?", Intention::Inconnu);
        c4("Il reste des appels à faire ?", Intention::AppelsManquants);
        c4("Une salle libre cet après-midi ?", Intention::Inconnu);
        assert!(matches!(
            analyser("Une salle libre à midi ?"),
            Intention::SallesLibres {
                heure: Some(720),
                ..
            }
        ));
        assert!(matches!(
            analyser("edt 3B"),
            Intention::EmploiDuTemps { .. }
        ));
        assert!(matches!(
            analyser("Absences cette semaine"),
            Intention::AbsencesNonJustifiees {
                jours: COPILOTE_CETTE_SEMAINE,
                ..
            }
        ));
        assert!(matches!(
            analyser("retards de la 4B cette semaine"),
            Intention::Retards {
                jours: COPILOTE_CETTE_SEMAINE,
                ..
            }
        ));
        c4("Absences la semaine dernière", Intention::Inconnu);
        c4("aide", Intention::Capacites);
        c4("Besoin d'aide", Intention::Capacites);
        c4("Bonjour, aide-moi à écrire un mot", Intention::Inconnu);
        assert!(matches!(
            analyser("absences de mes classes"),
            Intention::AbsencesNonJustifiees {
                perimetre: Perimetre::MesClasses,
                ..
            }
        ));
        for q in [
            "Liste des élèves internes de la 4B",
            "Liste des élèves absents depuis lundi",
            "Qui est le professeur de maths de la 4B ?",
            "Impayés de mes classes",
        ] {
            assert_eq!(analyser(q), Intention::Inconnu, "{q}");
        }
    }
}
