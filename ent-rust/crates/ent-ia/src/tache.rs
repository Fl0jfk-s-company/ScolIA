//! Les tâches typées (IA_COEUR §4.5) : liste fixe, comme les capacités. Une tâche définit les capacités qu'elle peut appeler (sous-ensemble
//! du registre), sa classe de traitement, son budget et le profil qui peut la lancer. L'IA ne reçoit jamais une « question libre ».

use crate::capacite::Capacite;
use crate::registre::capacite;
use crate::vocab::{ClasseTraitement, Genre, Profil, Sensibilite};
use ent_auth::Action;
use std::collections::HashSet;

#[derive(Debug, Clone, Copy)]
pub struct Tache {
    pub code: &'static str,
    /// Identifiants du registre que la tâche peut appeler, et rien d'autre.
    pub capacites: &'static [&'static str],
    pub classe: ClasseTraitement,
    /// La tâche appelle-t-elle un modèle de langage ? Non = entièrement déterministe, servie même coupe-circuit du modèle.
    pub avec_modele: bool,
    /// Si le modèle est coupé (plafond, quota, panne), la tâche se replie-t-elle sur sa version déterministe ? Sans repli : refus.
    pub degradable: bool,
    /// Profils pour lesquels la tâche existe (l'établissement l'ouvre ensuite, ou non, profil par profil).
    pub profils: &'static [Profil],
    pub budget_appels_capacites: u8,
    pub budget_jetons: u32,
    pub version_consignes: u16,
}

pub const TACHES: &[Tache] = &[
    Tache {
        code: "assistant.etat",
        capacites: &["assistant.etat.lire"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    Tache {
        code: "assistant.journal",
        capacites: &["assistant.journal.resumer"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    // Socle 38 (examens), lot EX16 : tâches typées, jamais de question libre.
    Tache {
        code: "examens.plan_proposer",
        capacites: &[
            "examens.placement.proposer",
            "examens.surveillances.proposer",
            "examens.oraux.planifier",
        ],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 6,
        budget_jetons: 4000,
        version_consignes: 1,
    },
    Tache {
        code: "examens.plan_controler",
        capacites: &["examens.plan.controler"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 3,
        budget_jetons: 2000,
        version_consignes: 1,
    },
    Tache {
        code: "examens.information_brouillon",
        capacites: &["examens.information.brouillonner"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 3000,
        version_consignes: 1,
    },
    Tache {
        code: "examens.mesure_expliquer",
        capacites: &["examens.mesure.expliquer"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 0,
        version_consignes: 1,
    },
    // Rédaction : le texte tapé par la personne est reformulé. Aucune donnée d'élève n'est jointe (C0) ; seul le texte saisi part chez le
    // fournisseur. La capacité appelée est l'état de l'assistant (C0), la seule disponible tant qu'aucun socle n'a déclaré les siennes.
    Tache {
        code: "texte.reformuler",
        capacites: &["assistant.etat.lire"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    // CH7a : rédaction d'un message à partir de la consigne tapée par la personne (aucune donnée d'élève jointe : C0). Le résultat est un
    // brouillon du socle 16 et une carte de confirmation ; rien ne part sans la confirmation de la personne.
    Tache {
        code: "message.preparer",
        capacites: &["message.envoyer_brouillon"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    // Conversation : réponse du modèle à un message de la personne, quand aucune question fréquente (déterministe) ne la sert. Aucune donnée
    // d'élève n'est jointe par le serveur (C0) ; l'historique est relu en base, jamais reçu du client. Sans repli : modèle coupé, refus.
    Tache {
        code: "conversation.repondre",
        capacites: &["assistant.etat.lire"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 800,
        version_consignes: 1,
    },
    // CH7 : résumé d'un fil de messagerie que la personne a le droit de lire (le service de messagerie en juge). Les messages partent
    // noms masqués ; un fil qui parle de santé ou de besoins particuliers n'est jamais envoyé.
    Tache {
        code: "messagerie.fil_resumer",
        capacites: &["assistant.etat.lire"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 800,
        version_consignes: 1,
    },
    // I-015 : traduire un message déjà écrit, pour sa lecture. La porte est celle de la messagerie (`ent-db/msg_traductions.rs`),
    // pas `ia.utiliser` : les familles ne reçoivent aucun droit d'assistant.
    Tache {
        code: "message.traduire",
        capacites: &["messagerie.message.traduire"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel, Profil::Responsable, Profil::EleveMajeur],
        budget_appels_capacites: 6,
        budget_jetons: 1024,
        version_consignes: 1,
    },
    // CH7b : répondre à une question à partir des documents publiés de l'établissement. Sans extrait trouvé, aucun appel au modèle ;
    // modèle coupé : les sources sont servies seules (R-CH25).
    Tache {
        code: "document.repondre",
        capacites: &["document.rechercher"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 1200,
        version_consignes: 1,
    },
    // CH7b : la recherche seule, sans modèle (servie même modèle coupé).
    Tache {
        code: "document.rechercher",
        capacites: &["document.rechercher"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    // CH4c : les questions fréquentes du copilote, **sans modèle** (déterministes, classe locale, servies même si le modèle est coupé, R-CH25).
    // `POST /copilote/ask` reste la façade ; ses droits sont ceux de ces capacités.
    Tache {
        code: "question.frequente",
        capacites: &[
            "copilote.effectif.lire",
            "copilote.absences_a_traiter.lire",
            "copilote.impayes.compter",
            "copilote.sans_compte.compter",
            "copilote.alertes_cpe.compter",
            "copilote.moyennes.lire",
            "copilote.appels.lire",
            "copilote.edt.lire",
            "copilote.salles_libres.lire",
            "copilote.menu.lire",
            "copilote.programme_semaine.lire",
            "copilote.classe.lister",
            "copilote.equipe.lire",
        ],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    // ───────── Socle 30, lot CH6a : tâches de compréhension et d'aide, puis socle 25 (P12). Jamais de question libre. ─────────
    Tache {
        code: "classes.lister",
        capacites: &["structure.classe.lire"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    Tache {
        code: "liste.filtrer",
        capacites: &["eleve.liste.filtrer"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    Tache {
        code: "eleve.resumer",
        capacites: &[
            "eleve.scolarite.lire",
            "assiduite.absences_non_justifiees.lire",
        ],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 3,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    Tache {
        code: "eleve.quoi_de_neuf",
        capacites: &["eleve.chronologie.lire"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    Tache {
        code: "classe.quoi_de_neuf",
        capacites: &[
            "structure.classe.lire",
            "evaluations.moyennes_classe.lire",
            "assiduite.absences_non_justifiees.lire",
        ],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 4,
        budget_jetons: 2000,
        version_consignes: 1,
    },
    Tache {
        code: "action.preparer",
        capacites: &["assiduite.absence.justifier", "messagerie.reponse.preparer"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    Tache {
        code: "a_faire.expliquer",
        capacites: &["notifications.a_faire.lire"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel, Profil::Responsable],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    Tache {
        code: "notifications.bilan_du_matin",
        capacites: &["notifications.bilan_matin.lire"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    Tache {
        code: "matin.resumer",
        capacites: &["portail.aujourdhui.lire"],
        classe: ClasseTraitement::Local,
        avec_modele: false,
        degradable: false,
        profils: &[Profil::Personnel, Profil::Responsable],
        budget_appels_capacites: 1,
        budget_jetons: 0,
        version_consignes: 1,
    },
    Tache {
        code: "paiements.expliquer_rejet",
        capacites: &["paiements.expliquer_rejet"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel, Profil::Responsable],
        budget_appels_capacites: 2,
        budget_jetons: 1000,
        version_consignes: 1,
    },
    Tache {
        code: "paiements.suggerer_identification",
        capacites: &["paiements.suggerer_identification"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    Tache {
        code: "paiements.resume_file",
        capacites: &["paiements.resume_file"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: true,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    Tache {
        code: "paiements.preparer_relance",
        capacites: &["paiements.preparer_relance"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Personnel],
        budget_appels_capacites: 2,
        budget_jetons: 1500,
        version_consignes: 1,
    },
    Tache {
        code: "paiements.preparer_plan",
        capacites: &["paiements.preparer_plan"],
        classe: ClasseTraitement::Standard,
        avec_modele: true,
        degradable: false,
        profils: &[Profil::Responsable],
        budget_appels_capacites: 2,
        budget_jetons: 1500,
        version_consignes: 1,
    },
];

/// Tâches dont la lecture est **filtrée ligne par ligne** au périmètre de la personne : un droit limité à ses classes suffit à la
/// lancer, elle n'en voit que ce périmètre. Toute autre tâche exige le droit sur tout l'établissement.
pub const TACHES_PORTEE_FILTREE: &[&str] = &["classes.lister"];

/// Tâches déclarées dont l'exécution n'existe pas encore (lots suivants) : ni montrées, ni ouvrables. Une ligne s'enlève au branchement.
pub const TACHES_A_VENIR: &[&str] = &[
    "liste.filtrer",
    "eleve.resumer",
    "eleve.quoi_de_neuf",
    "classe.quoi_de_neuf",
    "action.preparer",
    "paiements.expliquer_rejet",
    "paiements.suggerer_identification",
    "paiements.resume_file",
    "paiements.preparer_relance",
    "paiements.preparer_plan",
];

/// Les tâches du cœur puis celles des métiers ([`crate::metiers`]).
pub fn toutes() -> impl Iterator<Item = &'static Tache> {
    TACHES.iter().chain(crate::metiers::TACHES_METIERS)
}

pub fn tache(code: &str) -> Option<&'static Tache> {
    toutes().find(|t| t.code == code)
}

/// Règle de garde d'une tâche enfreinte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViolationTache {
    CodeEnDouble(&'static str),
    SansProfil(&'static str),
    SansCapacite(&'static str),
    CapaciteInconnue(&'static str, &'static str),
    /// Une tâche n'appelle une commande que si elle est ouverte à l'IA (les autres restent à l'écran).
    CommandeFermeeAppelee(&'static str, &'static str),
    /// La sensibilité d'une capacité dépasse ce que la classe de traitement admet.
    SensibiliteHorsClasse(&'static str, &'static str),
    /// Sans modèle, la classe est « local » (aucun envoi externe).
    SansModeleHorsLocal(&'static str),
    /// Un repli déterministe n'a de sens que pour une tâche qui appelle un modèle.
    RepliSansModele(&'static str),
    BudgetIncoherent(&'static str),
    /// Du C3 : classe « sensible » obligatoire.
    SensibleHorsClasseSensible(&'static str),
}

impl Tache {
    /// Capacités résolues (celles qui existent au registre).
    pub fn capacites_resolues(&self) -> impl Iterator<Item = &'static Capacite> + '_ {
        self.capacites.iter().filter_map(|id| capacite(id))
    }

    /// Union, sans doublon, des droits D-017 de toutes ses capacités : la personne doit **tous** les détenir.
    pub fn droits_requis(&self) -> Vec<Action> {
        let mut vus = Vec::new();
        for c in self.capacites_resolues() {
            for d in c.droits {
                if !vus.contains(d) {
                    vus.push(*d);
                }
            }
        }
        vus
    }

    /// Sensibilité la plus haute des capacités appelées (C0 si aucune).
    pub fn sensibilite_max(&self) -> Sensibilite {
        self.capacites_resolues()
            .map(|c| c.sensibilite)
            .max()
            .unwrap_or(Sensibilite::C0)
    }

    pub fn viole(&self) -> Vec<ViolationTache> {
        let code = self.code;
        let mut v = Vec::new();
        if self.profils.is_empty() {
            v.push(ViolationTache::SansProfil(code));
        }
        if self.capacites.is_empty() {
            v.push(ViolationTache::SansCapacite(code));
        }
        for id in self.capacites {
            match capacite(id) {
                None => v.push(ViolationTache::CapaciteInconnue(code, id)),
                Some(c) => {
                    if c.genre == Genre::Commande && !c.ouverte_ia {
                        v.push(ViolationTache::CommandeFermeeAppelee(code, id));
                    }
                    if !self.classe.admet(c.sensibilite) {
                        v.push(ViolationTache::SensibiliteHorsClasse(code, id));
                    }
                }
            }
        }
        if !self.avec_modele && self.classe != ClasseTraitement::Local {
            v.push(ViolationTache::SansModeleHorsLocal(code));
        }
        if self.degradable && !self.avec_modele {
            v.push(ViolationTache::RepliSansModele(code));
        }
        if self.avec_modele != (self.budget_jetons > 0) || self.budget_appels_capacites == 0 {
            v.push(ViolationTache::BudgetIncoherent(code));
        }
        if self.sensibilite_max() >= Sensibilite::C3 && self.classe != ClasseTraitement::Sensible {
            v.push(ViolationTache::SensibleHorsClasseSensible(code));
        }
        v
    }
}

/// Contrôle un jeu de tâches (unicité des codes et règles de chacune) contre le registre compilé.
pub fn valider_taches(taches: &[Tache]) -> Result<(), Vec<ViolationTache>> {
    let mut v = Vec::new();
    let mut vus = HashSet::new();
    for t in taches {
        if !vus.insert(t.code) {
            v.push(ViolationTache::CodeEnDouble(t.code));
        }
        v.extend(t.viole());
    }
    if v.is_empty() {
        Ok(())
    } else {
        Err(v)
    }
}
