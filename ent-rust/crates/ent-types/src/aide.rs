//! Socle 28, lot MS10 : aide de l'ENT. Fiches courtes liées aux écrans, parcours par profil, nouveautés, et une recherche qui comprend
//! une question en langage courant. **Tout est ici**, livré avec l'application : l'aide correspond toujours à la version en service,
//! ne lit aucune donnée de l'établissement et ne parle à aucun service extérieur (R-MSE19).

use crate::evaluations_v6::normaliser;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

pub struct Fiche {
    pub code: &'static str,
    pub titre: &'static str,
    /// Profils concernés (codes de `portail_perso::PROFILS`) ; vide : tout le monde.
    pub profils: &'static [&'static str],
    /// Débuts d'adresses des écrans que la fiche explique.
    pub ecrans: &'static [&'static str],
    /// Mots que les gens emploient, en plus de ceux du titre.
    pub mots: &'static str,
    pub etapes: &'static [&'static str],
    /// Une précision utile, facultative.
    pub astuce: Option<&'static str>,
}

macro_rules! f {
    ($c:literal, $t:literal, $p:expr, $e:expr, $m:literal, $s:expr, $a:expr) => {
        Fiche {
            code: $c,
            titre: $t,
            profils: &$p,
            ecrans: &$e,
            mots: $m,
            etapes: &$s,
            astuce: $a,
        }
    };
}

const FAM: &str = "famille";
const ELV: &str = "eleve";
const PRO: &str = "professeur";
const VS: &str = "vie_scolaire";
const ACC: &str = "accueil";
const SEC: &str = "secretariat";
const DIR: &str = "direction";
const CPT: &str = "comptabilite";
const PER: &str = "personnel";

pub const FICHES: &[Fiche] = &[
    // ── Pour tout le monde ──
    f!("premiere-connexion", "Se connecter la première fois", [], ["/web/securite"],
       "activer compte invitation lien courriel mot de passe expiré connexion login identifiant",
       ["Ouvrez le lien reçu par courriel : il ne sert qu'une fois.",
        "Choisissez votre mot de passe, puis connectez-vous.",
        "Ajoutez une clé d'accès (empreinte, visage ou code de l'appareil) dans « Sécurité » : c'est plus simple et plus sûr."],
       Some("Lien expiré ? Le secrétariat peut vous en renvoyer un, ou activer le compte avec vous au guichet.")),
    f!("vrai-message", "Reconnaître un vrai message de l'établissement", [], ["/web/messagerie"],
       "arnaque hameçonnage phishing faux courriel sms pirate code lien",
       ["L'établissement ne demande jamais votre mot de passe ni un code, ni par message ni par téléphone.",
        "Regardez l'adresse du lien : elle est la même que celle de votre ENT habituel.",
        "Au moindre doute, n'ouvrez rien et appelez l'établissement."],
       Some("Vous avez cliqué ? Changez votre mot de passe tout de suite et prévenez l'établissement.")),
    f!("mot-de-passe", "Mot de passe ou appareil perdu", [], ["/web/securite"],
       "oublié réinitialiser téléphone volé clé accès passkey sécurité pirater",
       ["Sur la page de connexion, choisissez « Mot de passe oublié » et suivez le lien reçu.",
        "Dans « Sécurité », retirez l'appareil perdu et fermez les connexions que vous ne reconnaissez pas.",
        "Ajoutez une clé d'accès sur votre nouvel appareil."],
       Some("ScolIA ne vous demande jamais votre mot de passe, ni par courriel ni par téléphone.")),
    f!("accueil-perso", "Arranger sa page d'accueil", [], ["/web/mon-accueil"],
       "tuile ordre masquer personnaliser tableau de bord mode discret poste partagé",
       ["Ouvrez « Mon accueil ».", "Montez, descendez ou masquez les tuiles.", "Enregistrez : votre choix vous suit sur tous vos appareils."],
       Some("Certaines tuiles restent toujours visibles, comme les absences à justifier.")),
    f!("notifications", "Choisir ses notifications", [], ["/web/mes-notifications", "/web/notifications"],
       "alerte sms push courriel silence nuit trop de messages fréquence",
       ["Ouvrez « Notifications », puis vos préférences.", "Choisissez, par sujet, comment vous voulez être prévenu.", "Réglez vos heures calmes : rien ne sonne la nuit."],
       Some("Une alerte de sécurité ou une absence non annoncée passe toujours.")),
    f!("messagerie", "Écrire et répondre à un message", [], ["/web/messages"],
       "message contacter professeur envoyer pièce jointe destinataire brouillon boîte",
       ["Ouvrez « Messages », puis « Nouveau message ».", "Choisissez la personne ou le service : seuls ceux que vous pouvez contacter apparaissent.", "Écrivez, joignez un fichier si besoin, envoyez."],
       None),
    f!("signaler", "Signaler un problème ou une idée", [], ["/web/signaler"],
       "bug panne erreur suggestion accessibilité",
       ["Ouvrez « Signaler un problème ou une idée » en bas de page.", "Dites ce que vous vouliez faire et ce qui s'est passé.", "Suivez la réponse au même endroit."],
       Some("Seuls l'écran et la version partent avec votre message, jamais ce qui était affiché.")),
    f!("donnees", "Vos données et vos droits", [], ["/web/rgpd"],
       "rgpd accès effacer rectifier qui a vu consultation confidentialité vie privée",
       ["Ouvrez « Mes données ».", "Voyez qui a consulté le dossier, demandez une copie ou une correction.", "Vous avez une réponse sous un mois."],
       None),
    f!("etat-service", "L'ENT est lent ou en panne", [], ["/web/etat-service"],
       "panne marche pas lent coupure maintenance indisponible",
       ["Ouvrez « État du service » : les incidents et les maintenances y sont annoncés.", "Rien d'annoncé ? Signalez le problème."],
       None),

    // ── Familles et élèves ──
    f!("justifier", "Justifier une absence", [FAM], ["/web/absences", "/web/vie-scolaire"],
       "excuse mot certificat malade absent motif",
       ["Ouvrez « Absences ».", "Choisissez l'absence, indiquez le motif, ajoutez un justificatif si on vous le demande.", "Envoyez : la vie scolaire répond, vous êtes prévenu."],
       Some("Absence prévue ? Annoncez-la à l'avance au même endroit, personne ne s'inquiétera.")),
    f!("absences-eleve", "Voir ses absences et retards", [ELV], ["/web/absences", "/web/vie-scolaire"],
       "absent retard justifier majeur",
       ["Ouvre « Absences » : tout y est, avec ce qui reste à justifier.", "Tu es majeur ? Tu justifies toi-même. Sinon, préviens tes parents."],
       None),
    f!("notes-famille", "Lire les notes et les bulletins", [FAM, ELV], ["/web/evaluations"],
       "moyenne note bulletin télécharger compétence trimestre semestre relevé",
       ["Ouvrez « Notes ».", "Les moyennes suivent la période choisie ; touchez une matière pour le détail.", "Les bulletins publiés se téléchargent au même endroit."],
       Some("Une note apparaît quand le professeur la publie, pas quand il la saisit.")),
    f!("travail", "Voir le travail à faire", [FAM, ELV], ["/web/cahier/agenda", "/web/cahier"],
       "devoir agenda cahier de textes rendre leçon",
       ["Ouvrez « Agenda » : le travail est rangé par jour.", "Cochez ce qui est fait : cela ne change rien pour le professeur, c'est votre repère.", "Un devoir à rendre en ligne se dépose depuis sa ligne."],
       None),
    f!("edt-famille", "Lire l'emploi du temps", [FAM, ELV], ["/web/edt/semaine", "/web/edt/abonnements"],
       "cours salle changement remplacé annulé agenda téléphone calendrier",
       ["Ouvrez « Emploi du temps » : les changements sont marqués.", "« Abonnements » l'ajoute à l'agenda de votre téléphone, tenu à jour tout seul."],
       None),
    f!("payer", "Payer une facture", [FAM], ["/web/mes-factures", "/web/mes-prelevements", "/web/mes-mandats", "/web/porte-monnaie"],
       "régler carte prélèvement cantine échéance reçu iban remboursement",
       ["Ouvrez « Mes factures ».", "Payez en ligne, ou mettez en place le prélèvement.", "Le reçu arrive au même endroit dès que le paiement est enregistré."],
       Some("Une difficulté ? Demandez un étalement depuis la facture, ou écrivez au service comptable : c'est confidentiel.")),
    f!("coordonnees", "Changer d'adresse ou de téléphone", [FAM, ELV, PRO, PER], ["/web/mes-coordonnees", "/web/mes-informations", "/web/signaler-changement"],
       "déménagement numéro mail adresse corriger",
       ["Ouvrez « Mes coordonnées ».", "Corrigez, puis envoyez : le secrétariat valide ce qui touche au dossier."],
       None),
    f!("autorisations", "Répondre à une autorisation", [FAM], ["/web/autorisations"],
       "sortie photo droit image signer accord voyage",
       ["Ouvrez « Autorisations ».", "Lisez, puis acceptez ou refusez.", "Vous pouvez changer d'avis tant que la date n'est pas passée."],
       None),
    f!("reinscription", "Réinscrire son enfant", [FAM], ["/web/reinscription", "/web/preinscription", "/web/inscriptions"],
       "inscription rentrée dossier pièce place",
       ["Ouvrez le dossier quand la campagne commence.", "Vérifiez les informations déjà remplies et ajoutez les pièces manquantes.", "Envoyez : vous suivez l'avancement étape par étape."],
       None),
    f!("rendez-vous", "Prendre rendez-vous", [FAM, ELV], ["/web/rendez-vous", "/web/rencontres"],
       "réunion parents professeurs créneau rencontre",
       ["Choisissez la personne ou la rencontre.", "Prenez un créneau libre.", "Un rappel vous est envoyé la veille."],
       None),
    f!("parler", "Parler à quelqu'un", [ELV, FAM], ["/web/suivi/parler", "/web/discipline/signaler"],
       "harcèlement aide mal violence infirmière psychologue confident 3018",
       ["Ouvrez « Parler à quelqu'un » et choisissez à qui.", "Dites ce que vous voulez : seule cette personne le lit.", "En danger tout de suite ? Le 17 ou le 112. Harcèlement : le 3018, gratuit."],
       None),

    // ── Professeurs ──
    f!("appel", "Faire l'appel", [PRO, VS], ["/web/appel"],
       "absent présent retard classe début cours corriger",
       ["Ouvrez le cours : la classe est déjà là, tout le monde est présent.", "Touchez les absents et les retards, puis validez.", "Une erreur ? Rouvrez l'appel et corrigez, la famille reçoit un rectificatif si elle avait été prévenue."],
       Some("Sans réseau, l'application garde l'appel et l'envoie dès le retour du réseau.")),
    f!("noter", "Créer une évaluation et saisir les notes", [PRO], ["/web/evaluations"],
       "note devoir coefficient barème compétence publier moyenne",
       ["Dans « Évaluations », créez le devoir : titre, date, barème.", "Saisissez les notes au clavier, la touche Entrée passe à l'élève suivant.", "Publiez quand vous êtes prêt : les familles ne voient rien avant."],
       None),
    f!("appreciations", "Écrire les appréciations", [PRO], ["/web/evaluations/appreciations", "/web/conseils-classe"],
       "bulletin conseil commentaire trimestre professeur principal",
       ["Ouvrez « Appréciations » pour la classe et la période.", "Écrivez élève par élève ; tout est gardé au fur et à mesure.", "La direction voit ce qui manque avant le conseil."],
       None),
    f!("cahier", "Remplir le cahier de textes", [PRO], ["/web/cahier"],
       "séance contenu travail à faire devoir progression modèle",
       ["Choisissez la séance dans « Cahier de textes ».", "Écrivez le contenu et le travail à faire, avec sa date.", "Reprenez une séance d'une autre classe pour gagner du temps."],
       None),
    f!("absence-prof", "Déclarer son absence", [PRO, PER, VS, SEC], ["/web/personnel/signaler-absence", "/web/personnel/absences"],
       "malade arrêt formation remplacer congé",
       ["Ouvrez « Signaler mon absence ».", "Donnez les dates et le motif, joignez l'arrêt si vous l'avez.", "La direction est prévenue et organise les remplacements."],
       None),
    f!("salles", "Réserver une salle ou du matériel", [PRO, PER, VS, SEC, DIR], ["/web/salles", "/web/materiel"],
       "réservation ordinateur chariot labo planning",
       ["Ouvrez le planning, choisissez un créneau libre.", "Envoyez : la réservation est immédiate, ou validée par un responsable selon la salle."],
       None),
    f!("sortie", "Organiser une sortie", [PRO, DIR, SEC], ["/web/voyages"],
       "voyage séjour projet accompagnateur autorisation budget",
       ["Créez le projet : dates, classes, programme.", "ScolIA prépare les autorisations, le budget et les listes.", "Suivez les réponses des familles et relancez en un geste."],
       None),

    // ── Vie scolaire, accueil ──
    f!("absences-vs", "Traiter les absences", [VS, SEC, DIR], ["/web/assiduite", "/web/absences"],
       "justificatif valider relance avis famille appel manquant décrochage",
       ["Commencez par les appels non faits et les absents du jour.", "Validez ou refusez les justificatifs reçus.", "Relancez les familles sans réponse depuis la même liste."],
       Some("Un avis qui n'est pas parti s'affiche en haut de l'écran, avec la famille à appeler.")),
    f!("discipline", "Donner et suivre une punition", [PRO, VS, DIR], ["/web/discipline"],
       "retenue sanction incident rapport exclusion",
       ["Déclarez l'incident ou donnez la punition depuis « Discipline ».", "Proposez une date de retenue : les conflits d'emploi du temps sont signalés.", "La famille est prévenue selon les règles de l'établissement."],
       None),
    f!("accueil-visiteurs", "Accueillir visiteurs et élèves", [ACC, VS, SEC], ["/web/visiteurs", "/web/accueil-remise", "/web/assiduite/accueil"],
       "entrée sortie badge remise départ retard visite",
       ["Notez l'arrivée d'un visiteur et la personne à prévenir.", "Pour un départ d'élève, vérifiez qui peut venir le chercher : une interdiction s'affiche en rouge.", "Enregistrez l'heure : la vie scolaire est à jour."],
       None),

    // ── Secrétariat, direction ──
    f!("dossiers", "Traiter les dossiers d'inscription", [SEC, DIR], ["/web/inscriptions", "/web/demandes-familles"],
       "inscription pièce relance place admission",
       ["Triez les dossiers par ce qui manque.", "Vérifiez les pièces, demandez les absentes en un geste.", "Acceptez : la fiche élève et les accès se préparent seuls."],
       None),
    f!("import", "Importer élèves et personnels", [SEC, DIR], ["/web/imports"],
       "siecle sts onde base élèves fichier charger",
       ["Déposez l'export de SIECLE ou de STS.", "Relisez l'aperçu : rien n'est écrit avant votre accord.", "Tranchez les doublons proposés, puis validez."],
       Some("Rejouer le même fichier ne crée jamais de doublon.")),
    f!("activation", "Inviter et activer les comptes", [SEC, DIR], ["/web/direction/activation", "/web/direction/invitations"],
       "lien compte invitation relance guichet code famille",
       ["Invitez d'abord les personnels, puis les familles par niveau.", "ScolIA relance seul à trois et dix jours, jamais davantage.", "Au guichet, constatez l'identité et montrez le code à photographier."],
       Some("Sans adresse à jour ? Imprimez une lettre d'activation : il faut toujours un second code.")),
    f!("activer-classe", "Activer les comptes en classe", [PRO, SEC, DIR], ["/web/activation-classe"],
       "professeur principal élèves lettre séance code tableau activation",
       ["Demandez les lettres de vos élèves au secrétariat.", "Ouvrez une séance de vingt minutes et écrivez le code au tableau.", "Chaque élève photographie sa lettre, recopie le code du tableau et choisit son mot de passe."],
       Some("Le code du tableau ne sert qu'aux élèves de la classe, munis de leur lettre.")),
    f!("mise-en-service", "Ouvrir l'ENT par étapes", [DIR, SEC], ["/web/direction/mise-en-service"],
       "porte prérequis démarrer ouvrir familles personnels rentrée",
       ["Suivez les trois portes, dans l'ordre.", "ScolIA vérifie ce qu'elle peut ; attestez le reste avec la preuve.", "Ouvrez quand tous les points sont prêts : rien ne s'ouvre seul."],
       None),
    f!("modules", "Fermer un module inutile", [DIR], ["/web/direction/modules"],
       "désactiver internat cantine alléger menu doublon",
       ["Ouvrez « Modules ».", "Fermez ce que l'établissement n'utilise pas : le menu s'allège.", "Rien n'est effacé, le module se rouvre à tout moment."],
       None),
    f!("doublon", "Comparer avec l'ancien logiciel", [DIR, SEC], ["/web/direction/doublon"],
       "charlemagne écart concordance ancien logiciel vérifier bascule",
       ["Sortez un tableau de l'ancien logiciel : effectifs, absences ou moyennes.", "Déposez-le : ScolIA compare et montre ce qui diffère.", "Expliquez chaque écart ou signalez-le à l'équipe, sans aucun nom."],
       Some("Le tableau déposé n'est pas gardé.")),
    f!("roles", "Régler les rôles et les droits", [DIR], ["/web/direction/roles"],
       "droit permission accès rôle groupe délégation",
       ["Partez des rôles proposés, ils conviennent souvent.", "Cochez ou décochez une action pour un rôle.", "Regardez l'aperçu « ce que voit cette personne » avant d'enregistrer."],
       None),
    f!("support", "Demander de l'aide à l'équipe ScolIA", [DIR, SEC], ["/web/support"],
       "assistance dépannage autorisation accès hotline",
       ["Ouvrez une demande, dites ce qui bloque.", "L'équipe n'a accès à aucune donnée sans votre accord, donné pour quatre heures au plus.", "Vous voyez ce qui a été ouvert et vous pouvez couper à tout instant."],
       None),
    f!("facturer", "Facturer les familles", [CPT, DIR], ["/web/comptabilite", "/web/prelevements", "/web/reglements", "/web/recouvrement"],
       "facture prélèvement relance impayé remise grille tarif",
       ["Vérifiez les grilles tarifaires et les réductions.", "Préparez les factures, relisez l'aperçu, émettez.", "Suivez les paiements et relancez depuis la même liste."],
       None),
];

pub fn fiche(code: &str) -> Option<&'static Fiche> {
    FICHES.iter().find(|x| x.code == code)
}

fn pour(f: &Fiche, profil: &str) -> bool {
    f.profils.is_empty() || f.profils.contains(&profil)
}

/// Fiches d'un écran pour un profil : l'adresse la plus précise d'abord.
pub fn fiches_de_l_ecran(chemin: &str, profil: &str) -> Vec<&'static Fiche> {
    let score = |f: &Fiche| {
        f.ecrans
            .iter()
            .filter(|e| {
                chemin == **e || chemin.strip_prefix(**e).is_some_and(|r| r.starts_with('/'))
            })
            .map(|e| e.len())
            .max()
    };
    let mut v: Vec<(usize, &Fiche)> = FICHES
        .iter()
        .filter(|x| pour(x, profil))
        .filter_map(|x| score(x).map(|s| (s, x)))
        .collect();
    v.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
    v.into_iter().map(|(_, x)| x).collect()
}

const VIDES: [&str; 40] = [
    "a", "au", "aux", "avec", "ce", "ces", "comment", "dans", "de", "des", "du", "en", "est", "et",
    "faire", "il", "j", "je", "l", "la", "le", "les", "ma", "mes", "mon", "ne", "on", "ou", "par",
    "pas", "pour", "que", "quoi", "sa", "se", "son", "sur", "un", "une", "veux",
];

/// Radical grossier : « absences », « absent » et « absente » se rejoignent.
fn radical(m: &str) -> &str {
    let mut fin = m.len();
    for s in [
        "ements", "ement", "ations", "ation", "ences", "ence", "entes", "ente", "ents", "ent",
        "ees", "ee", "er", "es", "e", "s",
    ] {
        if m.len() > s.len() + 3 && m.ends_with(s) {
            fin = m.len() - s.len();
            break;
        }
    }
    &m[..fin]
}

fn mots(s: &str) -> Vec<String> {
    normaliser(s)
        .split_whitespace()
        .filter(|m| !VIDES.contains(m))
        .map(|m| radical(m).to_string())
        .collect()
}

/// Répond à une question en langage courant : les fiches du profil les plus proches. Le titre compte plus que le reste.
pub fn chercher(question: &str, profil: &str) -> Vec<&'static Fiche> {
    let q = mots(question);
    if q.is_empty() {
        return Vec::new();
    }
    let mut v: Vec<(usize, usize, &Fiche)> = FICHES
        .iter()
        .enumerate()
        .filter(|(_, x)| pour(x, profil))
        .filter_map(|(rang, x)| {
            let (t, m, e) = (mots(x.titre), mots(x.mots), mots(&x.etapes.join(" ")));
            let score: usize = q
                .iter()
                .map(|w| {
                    let dans = |l: &[String]| {
                        l.iter()
                            .any(|y| y == w || (w.len() >= 4 && y.starts_with(w.as_str())))
                    };
                    if dans(&t) {
                        5
                    } else if dans(&m) {
                        4
                    } else if dans(&e) {
                        1
                    } else {
                        0
                    }
                })
                .sum();
            (score >= 2).then_some((score, rang, x))
        })
        .collect();
    v.sort_by_key(|(s, r, _)| (std::cmp::Reverse(*s), *r));
    v.into_iter().take(6).map(|(_, _, x)| x).collect()
}

/// Parcours de prise en main d'un profil : des fiches à lire dans l'ordre, dix minutes en tout.
pub fn parcours(profil: &str) -> Vec<&'static Fiche> {
    let codes: &[&str] = match profil {
        "famille" => &[
            "premiere-connexion",
            "notifications",
            "justifier",
            "notes-famille",
            "travail",
            "messagerie",
            "payer",
            "donnees",
        ],
        "eleve" => &[
            "premiere-connexion",
            "edt-famille",
            "travail",
            "notes-famille",
            "absences-eleve",
            "parler",
        ],
        "professeur" => &[
            "premiere-connexion",
            "appel",
            "noter",
            "cahier",
            "appreciations",
            "messagerie",
            "salles",
        ],
        "vie_scolaire" => &[
            "premiere-connexion",
            "appel",
            "absences-vs",
            "discipline",
            "accueil-visiteurs",
            "messagerie",
        ],
        "accueil" => &[
            "premiere-connexion",
            "accueil-visiteurs",
            "messagerie",
            "notifications",
        ],
        "secretariat" => &[
            "premiere-connexion",
            "dossiers",
            "import",
            "activation",
            "absences-vs",
            "messagerie",
            "support",
        ],
        "direction" => &[
            "premiere-connexion",
            "mise-en-service",
            "roles",
            "modules",
            "activation",
            "support",
            "doublon",
        ],
        "comptabilite" => &["premiere-connexion", "facturer", "messagerie"],
        _ => &["premiere-connexion", "messagerie", "absence-prof", "salles"],
    };
    codes.iter().filter_map(|c| fiche(c)).collect()
}

// ── Nouveautés ────────────────────────────────────────────────────────────────────────────────────────────────────────

pub struct Nouveaute {
    pub version: &'static str,
    pub le: (i32, u32, u32),
    /// `(profils, texte)` : vide, tout le monde.
    pub notes: &'static [(&'static [&'static str], &'static str)],
}

/// De la plus récente à la plus ancienne. On écrit ici, en une phrase par ligne, ce qui change pour la personne.
pub const NOUVEAUTES: &[Nouveaute] = &[Nouveaute {
    version: "2026.12",
    le: (2026, 12, 26),
    notes: &[
        (&[], "Rangez votre page d'accueil comme vous voulez : ordre des tuiles, taille du texte, mode discret."),
        (&[], "Une aide courte sur chaque écran, avec le bouton « ? »."),
        (&["famille"], "L'ENT parle votre langue pour l'essentiel : choisissez-la dans « Mon accueil »."),
        (&["direction", "secretariat"], "La mise en service vous dit ce qui manque avant d'ouvrir aux personnels, puis aux familles."),
        (&["direction"], "Fermez les modules que vous n'utilisez pas : le menu s'allège, rien n'est effacé."),
    ],
}];

pub fn code_nouveaute(version: &str) -> String {
    format!("nouveautes.{version}")
}

// ── Échanges ──────────────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FicheVue {
    pub code: String,
    pub titre: String,
    pub etapes: Vec<String>,
    pub astuce: Option<String>,
    /// Premier écran concerné, pour y aller.
    pub lien: Option<String>,
    /// Lue par la personne (parcours de prise en main).
    pub lue: bool,
}

impl FicheVue {
    pub fn de(f: &Fiche, lues: &[String]) -> Self {
        Self {
            code: f.code.into(),
            titre: f.titre.into(),
            etapes: f.etapes.iter().map(|e| (*e).into()).collect(),
            astuce: f.astuce.map(Into::into),
            lien: f.ecrans.first().map(|e| (*e).into()),
            lue: lues.iter().any(|l| l == f.code),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NouveauteVue {
    pub version: String,
    pub le: NaiveDate,
    pub notes: Vec<String>,
    pub vue: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AideVue {
    pub profil: String,
    pub parcours: Vec<FicheVue>,
    pub fiches: Vec<FicheVue>,
    pub nouveautes: Vec<NouveauteVue>,
    /// Taux de prise en main par profil, pour la direction : jamais un nom, jamais un groupe de moins de cinq (R-MSE18).
    pub taux: Vec<TauxAide>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TauxAide {
    pub profil: String,
    pub personnes: i64,
    /// Part des personnes qui ont lu au moins la moitié de leur parcours.
    pub pour_cent: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MarquerAide {
    pub code: String,
    pub fait: bool,
}

/// Codes que l'on peut marquer : une fiche ou une version connue, rien d'autre.
pub fn code_marquable(code: &str) -> bool {
    fiche(code).is_some() || NOUVEAUTES.iter().any(|n| code_nouveaute(n.version) == code)
}

pub fn nouveautes_de(profil: &str, lues: &[String]) -> Vec<NouveauteVue> {
    NOUVEAUTES
        .iter()
        .filter_map(|n| {
            let notes: Vec<String> = n
                .notes
                .iter()
                .filter(|(p, _)| p.is_empty() || p.contains(&profil))
                .map(|(_, t)| (*t).into())
                .collect();
            Some(NouveauteVue {
                version: n.version.into(),
                le: NaiveDate::from_ymd_opt(n.le.0, n.le.1, n.le.2)?,
                vue: lues.contains(&code_nouveaute(n.version)),
                notes,
            })
            .filter(|n| !n.notes.is_empty())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portail_perso::PROFILS;

    #[test]
    fn fiches_bien_formees() {
        let mut codes: Vec<_> = FICHES.iter().map(|x| x.code).collect();
        codes.sort_unstable();
        let n = codes.len();
        codes.dedup();
        assert_eq!(codes.len(), n, "code en double");
        for x in FICHES {
            assert!(
                !x.etapes.is_empty() && x.etapes.len() <= 4,
                "{} : quatre étapes au plus",
                x.code
            );
            assert!(
                x.ecrans.iter().all(|e| e.starts_with("/web/")),
                "{}",
                x.code
            );
            assert!(
                x.profils
                    .iter()
                    .all(|p| PROFILS.iter().any(|(_, c, _)| c == p)),
                "{} : profil inconnu",
                x.code
            );
            assert!(
                x.code.chars().all(|c| c.is_ascii_lowercase() || c == '-'),
                "{}",
                x.code
            );
        }
    }

    #[test]
    fn chaque_profil_a_un_parcours_qui_le_concerne() {
        for (_, p, _) in PROFILS {
            let l = parcours(p);
            assert!(l.len() >= 3, "{p}");
            assert!(
                l.iter().all(|x| pour(x, p)),
                "{p} : une fiche ne le concerne pas"
            );
        }
    }

    #[test]
    fn questions_courantes() {
        let premier = |q: &str, p: &str| chercher(q, p).first().map(|x| x.code);
        assert_eq!(
            premier("Comment justifier l'absence de mon fils ?", "famille"),
            Some("justifier")
        );
        assert_eq!(premier("payer la cantine", "famille"), Some("payer"));
        assert_eq!(
            premier("j'ai oublié mon mot de passe", "eleve"),
            Some("mot-de-passe")
        );
        assert_eq!(premier("FAIRE L'APPEL", "professeur"), Some("appel"));
        assert_eq!(
            premier("mon fils se fait harceler", "famille"),
            Some("parler")
        );
        assert_eq!(premier("importer siecle", "secretariat"), Some("import"));
        assert!(
            chercher("importer siecle", "famille")
                .iter()
                .all(|x| x.code != "import"),
            "hors de son profil"
        );
        assert!(
            chercher("??", "famille").is_empty() && chercher("comment faire", "famille").is_empty()
        );
    }

    #[test]
    fn aide_de_l_ecran_la_plus_precise_d_abord() {
        let l = fiches_de_l_ecran("/web/evaluations/appreciations", "professeur");
        assert_eq!(l.first().map(|x| x.code), Some("appreciations"));
        assert!(l.iter().any(|x| x.code == "noter"));
        assert!(fiches_de_l_ecran("/web/direction/roles", "famille").is_empty());
        assert!(fiches_de_l_ecran("/web/cahierjournal", "professeur").is_empty());
    }

    #[test]
    fn nouveautes_par_profil() {
        let f = nouveautes_de("famille", &[]);
        assert!(
            f[0].notes.iter().any(|n| n.contains("langue"))
                && !f[0].notes.iter().any(|n| n.contains("modules"))
        );
        assert!(nouveautes_de("famille", &[code_nouveaute("2026.12")])[0].vue);
        assert!(
            code_marquable("appel")
                && code_marquable("nouveautes.2026.12")
                && !code_marquable("autre")
        );
    }
}
