//! L'IA des métiers : ce que l'assistant sait faire **dans chaque domaine** de l'ENT, déclaré une fois (serveur, web et mobile lisent cette
//! liste). Deux genres seulement :
//! - **lecture** : une vue calculée par le service du domaine, avec les droits de la personne ; aucun modèle, ouverte au personnel dès que
//!   l'IA est active ;
//! - **rédaction** : un brouillon de texte écrit par le modèle à partir de ce que la personne saisit ; **fermée** tant que l'établissement ne
//!   l'ouvre pas. Rien n'est écrit ni envoyé : la personne relit puis colle le texte dans l'écran habituel.
//!
//! Une entrée produit sa capacité et sa tâche (même code) : aucune tâche sans droit, aucune commande.

use crate::capacite::Capacite;
use crate::tache::Tache;
use crate::vocab::{ClasseTraitement, Genre, PorteeCible, Profil, Sensibilite};
use ent_auth::Action;

/// Ce que la personne choisit avant de lancer la tâche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CibleMetier {
    Aucune,
    /// Un élève de sa portée.
    Eleve,
    /// Une boîte de messagerie dont elle est membre.
    Boite,
}

impl CibleMetier {
    pub const fn code(self) -> &'static str {
        match self {
            Self::Aucune => "aucune",
            Self::Eleve => "eleve",
            Self::Boite => "boite",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Metier {
    pub code: &'static str,
    pub socle: u8,
    pub domaine: &'static str,
    pub libelle: &'static str,
    pub description: &'static str,
    pub cible: CibleMetier,
    /// Intitulé du champ de saisie ; `Some` : le texte est obligatoire.
    pub saisie: Option<&'static str>,
    /// Consigne du modèle ; `Some` : tâche de rédaction.
    pub consigne: Option<&'static str>,
    /// Un droit limité (« mes classes ») suffit : le service filtre.
    pub portee_filtree: bool,
}

const fn redige(consigne: Option<&str>) -> bool {
    consigne.is_some()
}

macro_rules! metiers {
    ($( $code:literal => { socle: $socle:literal, domaine: $domaine:literal, libelle: $libelle:literal,
        description: $desc:literal, cible: $cible:ident, sensibilite: $sens:ident, droits: [$($droit:ident),+],
        saisie: $saisie:expr, consigne: $consigne:expr, filtree: $filtree:literal } ),* $(,)?) => {
        pub const METIERS: &[Metier] = &[$(
            Metier {
                code: $code,
                socle: $socle,
                domaine: $domaine,
                libelle: $libelle,
                description: $desc,
                cible: CibleMetier::$cible,
                saisie: $saisie,
                consigne: $consigne,
                portee_filtree: $filtree,
            }
        ),*];

        pub const CAPACITES_METIERS: &[Capacite] = &[$(
            Capacite {
                id: $code,
                genre: Genre::Lecture,
                socle: $socle,
                droits: &[Action::IaUtiliser, $(Action::$droit),+],
                portee: match CibleMetier::$cible {
                    CibleMetier::Eleve => PorteeCible::Eleve,
                    CibleMetier::Boite => PorteeCible::Moi,
                    CibleMetier::Aucune => PorteeCible::Etablissement,
                },
                sensibilite: Sensibilite::$sens,
                donnees_non_fiables: true,
                volume_max: 100,
                confirmation: None,
                reversibilite: None,
                simulation: false,
                ouverte_ia: true,
                description_modele: $desc,
            }
        ),*];

        pub const TACHES_METIERS: &[Tache] = &[$(
            Tache {
                code: $code,
                capacites: &[$code],
                classe: if redige($consigne) { ClasseTraitement::Standard } else { ClasseTraitement::Local },
                avec_modele: redige($consigne),
                degradable: false,
                profils: &[Profil::Personnel],
                budget_appels_capacites: 1,
                budget_jetons: if redige($consigne) { 1500 } else { 0 },
                version_consignes: 1,
            }
        ),*];
    };
}

metiers! {
    // ───── Socle 7 : documents ─────
    "documents.pieces_manquantes" => { socle: 7, domaine: "Documents", libelle: "Pièces manquantes d'un élève",
        description: "Pièces attendues et non fournies pour un élève : libellé, état, échéance. Sans contenu de pièce.",
        cible: Eleve, sensibilite: C1, droits: [DocumentsPiecesDemander], saisie: None, consigne: None, filtree: true },
    "documents.courrier_brouillon" => { socle: 7, domaine: "Documents", libelle: "Préparer le corps d'un courrier",
        description: "Brouillon du corps d'un courrier à partir des faits saisis. Rien n'est émis ni envoyé.",
        cible: Aucune, sensibilite: C0, droits: [DocumentsEmettre], saisie: Some("Ce que le courrier doit dire"),
        consigne: Some("Rédige le corps d'un courrier administratif scolaire à partir des faits fournis, sans en-tête ni signature. N'invente ni référence juridique, ni date, ni montant. Recopie tels quels les repères comme ELEVE_1."), filtree: false },

    // ───── Socle 12 : assiduité ─────
    "assiduite.ce_matin" => { socle: 12, domaine: "Assiduité", libelle: "Ce qui reste à traiter aujourd'hui",
        description: "Appels manquants, absents sans nouvelle et retards du jour : nombres et noms, sans motif ni pièce.",
        cible: Aucune, sensibilite: C2, droits: [AppelVerifier, AbsencesLire], saisie: None, consigne: None, filtree: false },
    "assiduite.courrier_brouillon" => { socle: 12, domaine: "Assiduité", libelle: "Préparer un courrier d'assiduité",
        description: "Brouillon de relance ou de convocation à partir des faits saisis. La personne relit et envoie elle-même.",
        cible: Aucune, sensibilite: C0, droits: [AssiduiteSuivre], saisie: Some("Faits à mentionner (absences, dates, ce que vous attendez)"),
        consigne: Some("Rédige une lettre de relance ou de convocation au sujet de l'assiduité, ferme et bienveillante, sans qualifier l'élève ni proposer de sanction, à partir des seuls faits fournis. Recopie tels quels les repères comme ELEVE_1."), filtree: false },

    "assiduite.expliquer_decompte" => { socle: 12, domaine: "Assiduité", libelle: "Pourquoi ces demi-journées comptent",
        description: "Explication du décompte des 30 derniers jours d'un élève : jour, demi-journée et règle appliquée. Sans motif ni pièce.",
        cible: Eleve, sensibilite: C2, droits: [AbsencesLire], saisie: None, consigne: None, filtree: true },
    "assiduite.preparer_signalement" => { socle: 12, domaine: "Assiduité", libelle: "Préparer la synthèse d'un signalement",
        description: "Synthèse chronologique à partir des faits saisis. La CPE relit, la direction valide ; rien n'est transmis.",
        cible: Aucune, sensibilite: C0, droits: [AssiduiteSuivre], saisie: Some("Faits datés du dossier, sans motif de santé"),
        consigne: Some("Écris une synthèse chronologique de signalement d'absentéisme à partir des seuls faits fournis, dans l'ordre des dates, sans qualifier l'élève ni la famille, sans hypothèse et sans proposer de décision. N'invente aucune date. Recopie tels quels les repères comme ELEVE_1."), filtree: false },
    "assiduite.statistiques" => { socle: 12, domaine: "Assiduité", libelle: "Absences par classe et par jour",
        description: "Sur 30 jours : demi-journées d'absence par classe et le jour le plus touché. Aucun nom d'élève.",
        cible: Aucune, sensibilite: C1, droits: [AssiduiteSuivre], saisie: None, consigne: None, filtree: false },

    // ───── Socle 13 : discipline ─────
    "discipline.file" => { socle: 13, domaine: "Vie scolaire", libelle: "Incidents en attente de suite",
        description: "File des incidents à traiter : numéro, date, gravité, état, élèves sans suite. Aucun nom d'élève, aucun récit.",
        cible: Aucune, sensibilite: C1, droits: [DisciplineIncidentsTraiter], saisie: None, consigne: None, filtree: false },
    "discipline.eleve_synthese" => { socle: 13, domaine: "Vie scolaire", libelle: "Synthèse vie scolaire d'un élève",
        description: "Comptes de l'année pour un élève : punitions, retenues, observations, sanctions non effacées. Aucun texte libre.",
        cible: Eleve, sensibilite: C2, droits: [DisciplineIncidentsLire], saisie: None, consigne: None, filtree: true },
    "discipline.rapport_mettre_au_propre" => { socle: 13, domaine: "Vie scolaire", libelle: "Mettre au propre un rapport",
        description: "Reformule un rapport dicté ou tapé vite, sans rien ajouter. La personne le relit et le saisit elle-même.",
        cible: Aucune, sensibilite: C0, droits: [DisciplineObserver], saisie: Some("Votre rapport, tel que vous l'avez noté"),
        consigne: Some("Mets au propre ce rapport d'incident : phrases courtes, faits dans l'ordre. N'ajoute aucun fait et n'en retire aucun. Signale entre crochets toute phrase qui est une interprétation plutôt qu'un fait constaté. Ne propose aucune sanction et ne qualifie pas l'élève."), filtree: true },
    "discipline.texte_famille" => { socle: 13, domaine: "Vie scolaire", libelle: "Proposer le texte pour la famille",
        description: "À partir du texte interne, une version pour la famille, neutre, sans nom d'autre élève.",
        cible: Aucune, sensibilite: C0, droits: [DisciplineIncidentsTraiter], saisie: Some("Texte interne de l'incident"),
        consigne: Some("À partir de ce texte interne, écris le texte destiné à la famille de l'élève concerné : ton neutre, faits datés, aucun autre élève nommé ni reconnaissable (écris « un autre élève »), aucune sanction proposée."), filtree: false },

    // ───── Socle 14 : accueil et sûreté ─────
    "surete.point_situation" => { socle: 14, domaine: "Accueil et sûreté", libelle: "Préparer un point de situation",
        description: "Brouillon court pour les familles à partir de faits non nominatifs. L'envoi reste celui de la direction.",
        cible: Aucune, sensibilite: C0, droits: [AccueilAlerte], saisie: Some("Faits confirmés, sans aucun nom"),
        consigne: Some("Rédige un message de situation bref et calme destiné aux familles, à partir des seuls faits confirmés fournis. Aucun nom, aucune hypothèse, aucune consigne non fournie."), filtree: false },
    "surete.compte_rendu_exercice" => { socle: 14, domaine: "Accueil et sûreté", libelle: "Rédiger un compte rendu d'exercice",
        description: "Brouillon de compte rendu à partir des temps relevés et des constats saisis.",
        cible: Aucune, sensibilite: C0, droits: [AccueilAlerte], saisie: Some("Temps relevés et constats"),
        consigne: Some("Rédige un compte rendu d'exercice de sécurité (déroulement, points forts, points à corriger, actions proposées) à partir des seuls éléments fournis. Aucun nom de personne."), filtree: false },

    "accueil.qui_peut_chercher" => { socle: 14, domaine: "Accueil et sûreté", libelle: "Qui peut venir chercher un élève",
        description: "Personnes autorisées aujourd'hui et personnes à qui ne pas remettre l'élève, sans motif. La même liste que l'écran de remise.",
        cible: Eleve, sensibilite: C2, droits: [AccueilRemise], saisie: None, consigne: None, filtree: false },

    // ───── Socle 15 : absences des personnels ─────
    "absences.impact_du_jour" => { socle: 15, domaine: "Absences des personnels", libelle: "Séances à couvrir aujourd'hui",
        description: "Nombre de séances à couvrir aujourd'hui et état des remplacements. Jamais la nature d'une absence.",
        cible: Aucune, sensibilite: C1, droits: [PersonnelsAbsencesLireOrganisation], saisie: None, consigne: None, filtree: false },
    "absences.message_familles" => { socle: 15, domaine: "Absences des personnels", libelle: "Préparer le message aux familles",
        description: "Brouillon annonçant des cours non assurés ou modifiés, sans jamais dire pourquoi.",
        cible: Aucune, sensibilite: C0, droits: [PersonnelsAbsencesLireOrganisation], saisie: Some("Classes, cours et horaires concernés"),
        consigne: Some("Rédige un message aux familles annonçant les cours modifiés ou non assurés, à partir des informations fournies. N'indique jamais la raison d'une absence, ne nomme aucun motif (maladie, congé, décès, grève ou autre)."), filtree: false },

    "absences.mes_absences" => { socle: 15, domaine: "Absences des personnels", libelle: "Mes absences",
        description: "Vos propres absences à venir et récentes : dates et état. Jamais la nature.",
        cible: Aucune, sensibilite: C1, droits: [PersonnelsAbsencesDeclarer], saisie: None, consigne: None, filtree: true },
    "absences.lire_convocation" => { socle: 15, domaine: "Absences des personnels", libelle: "Lire les dates d'une convocation",
        description: "Repère les jours et les heures dans le texte recopié d'une convocation, pour les saisir ensuite. Sans modèle.",
        cible: Aucune, sensibilite: C1, droits: [PersonnelsAbsencesDeclarer], saisie: Some("Texte de la convocation"), consigne: None, filtree: true },

    // ───── Socle 16 : messagerie ─────
    "messagerie.boite_a_traiter" => { socle: 16, domaine: "Messagerie", libelle: "Messages à traiter d'une boîte",
        description: "Fils d'une boîte dont vous êtes membre : nouveaux, urgents, à échéance. Sujets seulement.",
        cible: Boite, sensibilite: C2, droits: [MessagerieBoiteTraiter], saisie: None, consigne: None, filtree: false },

    "messagerie.tri_boite" => { socle: 16, domaine: "Messagerie", libelle: "Trier les nouveaux messages d'une boîte",
        description: "Pour chaque nouveau fil d'une boîte dont vous êtes membre : ce que le message semble demander. Des repères seulement, rien n'est classé ni envoyé.",
        cible: Boite, sensibilite: C2, droits: [MessagerieBoiteTraiter], saisie: None, consigne: None, filtree: false },

    // ───── Socle 17 : annonces ─────
    "annonces.suivi" => { socle: 17, domaine: "Annonces", libelle: "Où en sont mes publications",
        description: "Vos publications en ligne : destinataires, lectures, relances. Aucun nom de lecteur.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: None, consigne: None, filtree: true },
    "annonces.brouillon" => { socle: 17, domaine: "Annonces", libelle: "Préparer une annonce",
        description: "Brouillon d'annonce à partir des faits saisis. Rien n'est publié.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: Some("Événement, date, lieu, public"),
        consigne: Some("Rédige une annonce scolaire (un titre puis le texte) à partir des seuls faits fournis. N'invente ni date, ni lieu, ni horaire."), filtree: true },
    "annonces.facile_a_lire" => { socle: 17, domaine: "Annonces", libelle: "Version facile à lire",
        description: "Réécrit un texte en facile à lire et à comprendre. À relire avant publication.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: Some("Texte à simplifier"),
        consigne: Some("Réécris ce texte en français facile à lire et à comprendre : phrases courtes, mots courants, une idée par ligne, mêmes faits, mêmes dates."), filtree: true },
    "annonces.relire" => { socle: 17, domaine: "Annonces", libelle: "Vérifier un texte avant publication",
        description: "Repère dans un brouillon les noms d'élèves, numéros, adresses électroniques et montants. Sans modèle.",
        cible: Aucune, sensibilite: C1, droits: [AnnoncesPublier], saisie: Some("Texte à vérifier"), consigne: None, filtree: true },

    "annonces.traduire" => { socle: 17, domaine: "Annonces", libelle: "Traduire une annonce",
        description: "Traduction proposée d'un texte. Une personne la relit avant que les familles la lisent.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: Some("Langue voulue, puis le texte (sans nom d'élève)"),
        consigne: Some("Traduis ce texte scolaire dans la langue demandée à la première ligne. Mêmes faits, mêmes dates, mêmes montants ; recopie tels quels les repères comme ELEVE_1. N'ajoute rien."), filtree: true },
    "annonces.texte_alternatif" => { socle: 17, domaine: "Annonces", libelle: "Proposer le texte d'une image",
        description: "Texte alternatif à partir de la description du décor et de l'action. Jamais de nom.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: Some("Ce que montre l'image (sans aucun nom)"),
        consigne: Some("Rédige en une phrase (150 caractères au plus) le texte alternatif d'une image à partir de cette description. Ne nomme ni n'identifie personne."), filtree: true },
    "annonces.lettre_brouillon" => { socle: 17, domaine: "Annonces", libelle: "Assembler une lettre d'information",
        description: "Brouillon de lettre à partir de vos éléments collés. Rien n'est publié.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: Some("Les informations à reprendre"),
        consigne: Some("Assemble une courte lettre d'information scolaire à partir des seuls éléments fournis : un titre, puis une rubrique par sujet, les dates à venir d'abord. N'invente rien."), filtree: true },
    "annonces.preparer_relance" => { socle: 17, domaine: "Annonces", libelle: "Qui relancer",
        description: "Vos publications non lues par tous : combien il en manque et le moyen conseillé. Aucun nom, rien n'est envoyé.",
        cible: Aucune, sensibilite: C0, droits: [AnnoncesPublier], saisie: None, consigne: None, filtree: true },

    // ───── Socle 18 : formulaires et autorisations ─────
    "autorisations.suivi_campagne" => { socle: 18, domaine: "Formulaires et autorisations", libelle: "Renouvellement des autorisations",
        description: "Campagne en cours : choix à renouveler et renouvelés par objet. Des comptes seulement.",
        cible: Aucune, sensibilite: C0, droits: [AutorisationsGerer], saisie: None, consigne: None, filtree: false },
    "formulaires.proposer" => { socle: 18, domaine: "Formulaires et autorisations", libelle: "Proposer les questions d'un formulaire",
        description: "Liste de questions et de types à partir d'une description. La personne les saisit elle-même.",
        cible: Aucune, sensibilite: C0, droits: [FormulairesCreer], saisie: Some("À quoi doit servir le formulaire"),
        consigne: Some("Propose les questions d'un formulaire scolaire : pour chacune, l'intitulé, le type (texte court, choix unique, choix multiples, date, oui ou non) et si elle est obligatoire. Ne demande aucune donnée de santé ni plus d'informations que nécessaire."), filtree: true },
    "formulaires.expliquer" => { socle: 18, domaine: "Formulaires et autorisations", libelle: "Expliquer un texte d'accord simplement",
        description: "Version en langage simple d'un texte d'autorisation. Le texte officiel reste la référence.",
        cible: Aucune, sensibilite: C0, droits: [AutorisationsLire], saisie: Some("Texte officiel"),
        consigne: Some("Explique ce texte d'autorisation en langage simple : ce que l'on accepte, pour quoi, jusqu'à quand, et comment le retirer. N'ajoute aucune obligation qui n'est pas écrite."), filtree: true },

    "agenda.mon_agenda" => { socle: 19, domaine: "Agenda", libelle: "Mon agenda des sept prochains jours",
        description: "Événements, rendez-vous et cours de la personne, jour par jour.",
        cible: Aucune, sensibilite: C0, droits: [AgendaEvenementsCreer], saisie: None, consigne: None, filtree: true },
    "agenda.ma_soiree" => { socle: 19, domaine: "Agenda", libelle: "Ma soirée de rendez-vous",
        description: "Rendez-vous de campagne à venir de la personne qui reçoit : heure, élève, salle.",
        cible: Aucune, sensibilite: C0, droits: [AgendaEvenementsCreer], saisie: None, consigne: None, filtree: true },

    // ───── Socles 20 à 23 : cahier de textes, évaluations, compétences, bulletins ─────
    "cahier.reports_a_decider" => { socle: 20, domaine: "Cahier de textes", libelle: "Reports de travail à décider",
        description: "Travaux ou séances à reporter après un changement d'emploi du temps : titre, séance d'origine, nouvelle séance proposée.",
        cible: Aucune, sensibilite: C0, droits: [CahierEcrire], saisie: None, consigne: None, filtree: true },
    "cahier.consigne_claire" => { socle: 20, domaine: "Cahier de textes", libelle: "Rendre une consigne plus claire",
        description: "Reformule une consigne de travail. Le professeur relit et la saisit lui-même.",
        cible: Aucune, sensibilite: C0, droits: [CahierEcrire], saisie: Some("Votre consigne"),
        consigne: Some("Reformule cette consigne de travail scolaire : claire, courte, étapes numérotées si utile. Ne change ni le travail demandé, ni les dates, ni les documents cités."), filtree: true },
    "evaluations.remarques" => { socle: 21, domaine: "Évaluations", libelle: "Remarques sur les appréciations",
        description: "Remarques entre collègues sur des appréciations, reçues ou envoyées, encore à traiter. Sans nom d'élève.",
        cible: Aucune, sensibilite: C1, droits: [NotesSaisir], saisie: None, consigne: None, filtree: true },
    "evaluations.consigne_sujet" => { socle: 21, domaine: "Évaluations", libelle: "Clarifier un sujet d'évaluation",
        description: "Reformule l'énoncé d'une évaluation sans en changer la difficulté.",
        cible: Aucune, sensibilite: C0, droits: [NotesSaisir], saisie: Some("Votre énoncé"),
        consigne: Some("Reformule cet énoncé d'évaluation : phrases sans ambiguïté, questions numérotées. Ne change pas la difficulté, ne donne aucune réponse, n'ajoute aucune question."), filtree: true },
    "competences.attestations_a_renouveler" => { socle: 22, domaine: "Compétences", libelle: "Attestations à renouveler",
        description: "Attestations qui expirent dans les 60 jours : élève, type, date.",
        cible: Aucune, sensibilite: C1, droits: [CompetencesAttestationsCorriger], saisie: None, consigne: None, filtree: false },
    "competences.element_simple" => { socle: 22, domaine: "Compétences", libelle: "Expliquer une compétence aux familles",
        description: "Version simple d'un intitulé de compétence.",
        cible: Aucune, sensibilite: C0, droits: [CompetencesEvaluer], saisie: Some("Intitulé officiel"),
        consigne: Some("Explique cet intitulé de compétence à un parent en deux phrases simples. N'ajoute aucune exigence."), filtree: true },
    "bulletins.appreciation_mettre_au_propre" => { socle: 23, domaine: "Bulletins", libelle: "Mettre au propre une appréciation",
        description: "Reformule les notes du professeur sans changer son jugement.",
        cible: Aucune, sensibilite: C0, droits: [NotesSaisir], saisie: Some("Vos notes sur l'élève (sans son nom)"),
        consigne: Some("Mets au propre cette appréciation de bulletin, en 250 caractères au plus. Ne change pas le jugement, n'ajoute ni note, ni comportement, ni conseil d'orientation absent du texte."), filtree: true },
    "bulletins.appreciation_relire" => { socle: 23, domaine: "Bulletins", libelle: "Vérifier une appréciation",
        description: "Repère dans une appréciation les noms d'élèves, numéros, montants et mentions de santé. Sans modèle.",
        cible: Aucune, sensibilite: C1, droits: [NotesSaisir], saisie: Some("Appréciation à vérifier"), consigne: None, filtree: true },

    // ───── Socle 31 : automatisations ─────
    "automatisations.etat" => { socle: 31, domaine: "Automatisations", libelle: "État des automatisations",
        description: "Automatisations actives, dernier passage et échecs sur 30 jours.",
        cible: Aucune, sensibilite: C0, droits: [AutomatismesLire], saisie: None, consigne: None, filtree: false },
    "automatisations.regles" => { socle: 31, domaine: "Automatisations", libelle: "Expliquer les règles de l'établissement",
        description: "Chaque règle dite en français, son état, et les tâches qu'elle a créées et fait traiter sur 30 jours.",
        cible: Aucune, sensibilite: C0, droits: [AutomatismesLire], saisie: None, consigne: None, filtree: false },

    // ───── Socle 37 : orientation ─────
    "orientation.a_relancer" => { socle: 37, domaine: "Orientation", libelle: "Élèves à relancer",
        description: "Élèves dont le dossier d'orientation appelle une relance : nom et ce qui manque.",
        cible: Aucune, sensibilite: C2, droits: [OrientationSuivre], saisie: None, consigne: None, filtree: true },
    "orientation.suivis_ouverts" => { socle: 37, domaine: "Orientation", libelle: "Suivis en cours",
        description: "Suivis de réorientation ouverts : élève et date d'ouverture. Sans motif.",
        cible: Aucune, sensibilite: C1, droits: [OrientationSuivre], saisie: None, consigne: None, filtree: true },
    "orientation.message_familles" => { socle: 37, domaine: "Orientation", libelle: "Préparer un message d'orientation",
        description: "Brouillon de message aux familles sur une échéance ou une rencontre.",
        cible: Aucune, sensibilite: C0, droits: [OrientationSuivre], saisie: Some("Échéance, démarche, lieu"),
        consigne: Some("Rédige un message aux familles sur une démarche d'orientation à partir des seuls faits fournis. Ne donne aucun conseil de filière et n'invente aucune date."), filtree: true },
    "orientation.compte_rendu" => { socle: 37, domaine: "Orientation", libelle: "Mettre au propre un compte rendu d'entretien",
        description: "Brouillon de compte rendu d'entretien d'orientation à partir de vos notes.",
        cible: Aucune, sensibilite: C2, droits: [OrientationSuivre], saisie: Some("Vos notes d'entretien"),
        consigne: Some("Mets au propre ces notes d'entretien d'orientation à partir des seuls faits fournis, avec les suites convenues. N'ajoute aucun jugement, aucun conseil de filière et aucune information de santé."), filtree: true },
    "orientation.formation_expliquer" => { socle: 37, domaine: "Orientation", libelle: "Expliquer une formation aux familles",
        description: "Explication simple d'une formation à partir des informations que vous fournissez.",
        cible: Aucune, sensibilite: C0, droits: [OrientationSuivre], saisie: Some("Informations sur la formation (source officielle)"),
        consigne: Some("Explique cette formation en mots simples à partir des seuls faits fournis. Ne recommande rien à un élève, ne prédis aucune admission et n'invente ni durée, ni condition, ni débouché."), filtree: true },

    // ───── Socle 45 : CDI ─────
    "cdi.mes_listes" => { socle: 45, domaine: "CDI", libelle: "Mes listes de lecture",
        description: "Vos listes de documents et le nombre de titres de chacune.",
        cible: Aucune, sensibilite: C0, droits: [CdiLire], saisie: None, consigne: None, filtree: false },
    "cdi.presentation_selection" => { socle: 45, domaine: "CDI", libelle: "Présenter une sélection",
        description: "Texte de présentation d'une sélection de documents.",
        cible: Aucune, sensibilite: C0, droits: [CdiLire], saisie: Some("Thème, public et titres"),
        consigne: Some("Rédige une courte présentation d'une sélection de documents pour le CDI, à partir des titres fournis. N'invente ni résumé ni auteur que tu ne connais pas par le texte fourni."), filtree: false },

    // ───── Socle 46 : instances ─────
    "instances.elections" => { socle: 46, domaine: "Instances", libelle: "Élections en préparation",
        description: "Élections et leurs dates : listes et scrutin.",
        cible: Aucune, sensibilite: C0, droits: [ElectionsBureau], saisie: None, consigne: None, filtree: false },
    "instances.compte_rendu" => { socle: 46, domaine: "Instances", libelle: "Mettre en forme un compte rendu",
        description: "Compte rendu de séance à partir de vos notes. À relire avant diffusion.",
        cible: Aucune, sensibilite: C0, droits: [InstancesGerer], saisie: Some("Vos notes de séance"),
        consigne: Some("Mets en forme ces notes en compte rendu de séance : points à l'ordre du jour, décisions, votes tels qu'écrits. N'invente aucun vote, aucune présence, aucune décision."), filtree: false },

    // ───── Socles 24, 25 : finances et paiements ─────
    "finances.impayes_tranches" => { socle: 24, domaine: "Finances", libelle: "Impayés par ancienneté",
        description: "Nombre de foyers et total par tranche de retard. Aucun nom.",
        cible: Aucune, sensibilite: C1, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.prescription" => { socle: 24, domaine: "Finances", libelle: "Factures proches de la prescription",
        description: "Factures anciennes à traiter avant prescription : numéro, reste dû, ancienneté. Sans nom de famille.",
        cible: Aucune, sensibilite: C1, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.relance_brouillon" => { socle: 24, domaine: "Finances", libelle: "Préparer une relance",
        description: "Brouillon de relance courtoise à partir des faits saisis. Rien n'est envoyé.",
        cible: Aucune, sensibilite: C0, droits: [FacturationLire], saisie: Some("Facture, montant, échéance, moyens de payer"),
        consigne: Some("Rédige une relance de paiement courtoise à partir des seuls faits fournis. Aucune menace, aucune conséquence sur la scolarité, aucune date ou somme inventée."), filtree: false },
    "finances.questions_familles" => { socle: 24, domaine: "Finances", libelle: "Questions des familles en attente",
        description: "Pièces et lignes sur lesquelles une famille attend une réponse. Sans nom de famille.",
        cible: Aucune, sensibilite: C1, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.brouillons_a_emettre" => { socle: 24, domaine: "Finances", libelle: "Pièces prêtes à émettre",
        description: "Nombre et total des brouillons, factures et avoirs, et ceux à zéro. Rien n'est émis.",
        cible: Aucune, sensibilite: C1, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.depots_organismes" => { socle: 24, domaine: "Finances", libelle: "Factures d'organismes à déposer",
        description: "Factures aux organismes sans dépôt ou rejetées : numéro, montant, état.",
        cible: Aucune, sensibilite: C1, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.expliquer_ligne" => { socle: 24, domaine: "Finances", libelle: "Expliquer les lignes d'une facture",
        description: "Chaque ligne d'une facture avec son montant et d'où elle vient.",
        cible: Aucune, sensibilite: C2, droits: [FacturationLire], saisie: Some("Numéro de la facture"), consigne: None, filtree: false },
    "finances.solde" => { socle: 24, domaine: "Finances", libelle: "Reste dû pour un élève",
        description: "Factures qui portent des frais de l'élève et ce qui reste à payer sur chacune.",
        cible: Eleve, sensibilite: C2, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.simuler_grille" => { socle: 24, domaine: "Finances", libelle: "Coût d'une grille pour les familles types",
        description: "Montant annuel de la grille la plus récente pour chaque famille type. Aucun nom.",
        cible: Aucune, sensibilite: C1, droits: [FacturationSimuler], saisie: None, consigne: None, filtree: false },
    "finances.etat_contributions" => { socle: 24, domaine: "Finances", libelle: "État des contributions de l'année",
        description: "Facturé, avoirs et net par nature, pour l'année en cours. Aucun nom.",
        cible: Aucune, sensibilite: C1, droits: [FacturationLire], saisie: None, consigne: None, filtree: false },
    "finances.avoirs_lot" => { socle: 24, domaine: "Finances", libelle: "Préparer des avoirs en lot",
        description: "Liste des avoirs possibles pour une catégorie de frais. Rien n'est créé sans confirmation à l'écran.",
        cible: Aucune, sensibilite: C2, droits: [FacturationAvoirs], saisie: Some("Année et catégorie, par exemple : 2030-2031 restauration"), consigne: None, filtree: false },
    "finances.reponse_contestation" => { socle: 24, domaine: "Finances", libelle: "Préparer la réponse à une famille",
        description: "Brouillon de réponse à la question d'une famille sur une facture. Rien n'est envoyé.",
        cible: Aucune, sensibilite: C0, droits: [FacturationGerer], saisie: Some("La question posée, et les faits : ligne, montant, période, origine"),
        consigne: Some("Rédige une réponse courtoise et claire à la question d'une famille sur sa facture, à partir des seuls faits fournis. N'invente aucune somme, date ou règle, et ne promets aucun avoir ni remise."), filtree: false },
    "paiements.message_echeancier" => { socle: 25, domaine: "Paiements", libelle: "Proposer un échéancier par écrit",
        description: "Brouillon de courrier présentant l'échéancier décidé par la personne.",
        cible: Aucune, sensibilite: C0, droits: [FacturationLire], saisie: Some("Montants et dates de l'échéancier"),
        consigne: Some("Rédige un courrier présentant cet échéancier de paiement tel qu'il est donné. Ne recalcule ni n'ajoute aucune somme ni date."), filtree: false },

    // ───── Socle 27 : conformité ─────
    "conformite.demandes_droits" => { socle: 27, domaine: "Conformité", libelle: "Demandes d'accès aux données",
        description: "Demandes ouvertes et échéances légales : référence et jours restants.",
        cible: Aucune, sensibilite: C1, droits: [DroitsTraiter], saisie: None, consigne: None, filtree: false },
    "conformite.conservation" => { socle: 27, domaine: "Conformité", libelle: "Durées de conservation",
        description: "Gels, catégories non validées et échéances à venir. Des comptes seulement.",
        cible: Aucune, sensibilite: C0, droits: [ConformiteLire], saisie: None, consigne: None, filtree: false },
    "conformite.reponse_brouillon" => { socle: 27, domaine: "Conformité", libelle: "Préparer une réponse à une demande",
        description: "Brouillon de réponse à une demande sur les données personnelles.",
        cible: Aucune, sensibilite: C0, droits: [DroitsTraiter], saisie: Some("Ce qui est demandé et ce qui est décidé"),
        consigne: Some("Rédige une réponse à une demande relative aux données personnelles à partir des seuls éléments fournis. N'invente ni base légale, ni délai, ni décision."), filtree: false },

    // ───── Socles 40, 41 : restauration et internat ─────
    "restauration.passages_jour" => { socle: 40, domaine: "Restauration", libelle: "Passages au self aujourd'hui",
        description: "Nombre de passages enregistrés aujourd'hui.",
        cible: Aucune, sensibilite: C0, droits: [RepasGerer], saisie: None, consigne: None, filtree: false },
    "restauration.message_familles" => { socle: 40, domaine: "Restauration", libelle: "Préparer un message cantine",
        description: "Brouillon d'information aux familles sur la restauration.",
        cible: Aucune, sensibilite: C0, droits: [RepasGerer], saisie: Some("Ce qui change et à partir de quand"),
        consigne: Some("Rédige un message aux familles sur la restauration scolaire à partir des seuls faits fournis. N'invente ni prix, ni date, ni menu."), filtree: false },
    "internat.effectif_soir" => { socle: 41, domaine: "Internat", libelle: "Repas de l'internat ce soir",
        description: "Dîners et petits-déjeuners attendus pour la nuit en cours.",
        cible: Aucune, sensibilite: C0, droits: [InternatLire], saisie: None, consigne: None, filtree: false },
    "internat.message_familles" => { socle: 41, domaine: "Internat", libelle: "Préparer un message d'internat",
        description: "Brouillon d'information aux familles des internes.",
        cible: Aucune, sensibilite: C0, droits: [InternatLire], saisie: Some("Ce que les familles doivent savoir"),
        consigne: Some("Rédige un message aux familles des élèves internes à partir des seuls faits fournis, sans citer aucun élève."), filtree: false },

    // ───── Socles 42, 43 : voyages et périscolaire ─────
    "voyages.a_venir" => { socle: 42, domaine: "Voyages et sorties", libelle: "Sorties à venir",
        description: "Sorties à venir : titre, dates, état, nombre d'inscrits.",
        cible: Aucune, sensibilite: C0, droits: [VoyagesAnnuaire], saisie: None, consigne: None, filtree: true },
    "voyages.presentation_familles" => { socle: 42, domaine: "Voyages et sorties", libelle: "Présenter un voyage aux familles",
        description: "Brouillon de présentation d'un projet de sortie.",
        cible: Aucune, sensibilite: C0, droits: [VoyagesAnnuaire], saisie: Some("Destination, dates, programme, prix"),
        consigne: Some("Rédige la présentation d'un voyage scolaire pour les familles à partir des seuls faits fournis. N'invente ni activité, ni prix, ni assurance."), filtree: true },
    "periscolaire.services" => { socle: 43, domaine: "Périscolaire", libelle: "Activités et transports",
        description: "Inscrits, attentes, séances tenues ou annulées, abonnés au transport. Des comptes seulement.",
        cible: Aucune, sensibilite: C0, droits: [PeriscolaireLire, TransportLire], saisie: None, consigne: None, filtree: false },
    "periscolaire.presentation_activite" => { socle: 43, domaine: "Périscolaire", libelle: "Présenter une activité",
        description: "Texte d'annonce d'une activité périscolaire.",
        cible: Aucune, sensibilite: C0, droits: [PeriscolaireLire], saisie: Some("Activité, jours, horaires, public, tarif"),
        consigne: Some("Rédige la présentation d'une activité périscolaire à partir des seuls faits fournis."), filtree: false },

    // ───── Socle 44 : matériel et locaux ─────
    "materiel.a_traiter" => { socle: 44, domaine: "Matériel et locaux", libelle: "Matériel et interventions",
        description: "Prêts en retard, interventions ouvertes et urgentes, restitutions à faire.",
        cible: Aucune, sensibilite: C0, droits: [AgendaLieuxGerer], saisie: None, consigne: None, filtree: false },
    "materiel.securite" => { socle: 44, domaine: "Matériel et locaux", libelle: "Contrôles de sécurité",
        description: "Contrôles en retard ou proches, prescriptions ouvertes, prochaine commission.",
        cible: Aucune, sensibilite: C0, droits: [AgendaLieuxGerer], saisie: None, consigne: None, filtree: false },
    "materiel.demande_intervention" => { socle: 44, domaine: "Matériel et locaux", libelle: "Rédiger une demande d'intervention",
        description: "Met au propre une demande de réparation.",
        cible: Aucune, sensibilite: C0, droits: [AgendaLieuxLire], saisie: Some("Ce qui ne va pas, où, depuis quand"),
        consigne: Some("Mets au propre cette demande d'intervention : lieu, problème, urgence. N'ajoute aucun fait."), filtree: false },

    // ───── Socles 32, 33 : espaces de travail et visioconférence ─────
    "espaces.place_occupee" => { socle: 32, domaine: "Espaces de travail", libelle: "Place occupée par mes espaces",
        description: "Vos espaces et la place utilisée sur la place disponible. Aucun nom de fichier.",
        cible: Aucune, sensibilite: C0, droits: [EspacesUtiliser], saisie: None, consigne: None, filtree: false },
    "espaces.message_groupe" => { socle: 32, domaine: "Espaces de travail", libelle: "Préparer une consigne au groupe",
        description: "Brouillon de message aux membres d'un espace de travail.",
        cible: Aucune, sensibilite: C0, droits: [EspacesUtiliser], saisie: Some("Ce que le groupe doit faire, et pour quand"),
        consigne: Some("Rédige un message court et clair à un groupe de travail scolaire à partir des seuls faits fournis. N'invente ni date ni tâche."), filtree: false },
    "visio.continuite_mes_seances" => { socle: 33, domaine: "Visioconférence", libelle: "Mes séances à distance à proposer",
        description: "Séances du jour pouvant se tenir à distance : horaire, classe, matière.",
        cible: Aucune, sensibilite: C0, droits: [VisioAnimer], saisie: None, consigne: None, filtree: true },
    "visio.continuite_suivi" => { socle: 33, domaine: "Visioconférence", libelle: "Suivi de la continuité pédagogique",
        description: "Pendant une continuité activée : par classe, les élèves joints et non joints de la semaine.",
        cible: Aucune, sensibilite: C0, droits: [VisioAnimer], saisie: None, consigne: None, filtree: true },
    "visio.consignes_connexion" => { socle: 33, domaine: "Visioconférence", libelle: "Préparer les consignes de connexion",
        description: "Brouillon de consignes pour une séance à distance.",
        cible: Aucune, sensibilite: C0, droits: [VisioAnimer], saisie: Some("Date, heure, matériel à préparer"),
        consigne: Some("Rédige des consignes de connexion à une classe virtuelle à partir des seuls faits fournis : simples, en liste. N'invente aucun lien ni mot de passe."), filtree: true },

    // ───── Socle 47 : pilotage ─────
    "pilotage.enquetes" => { socle: 47, domaine: "Pilotage", libelle: "Enquêtes à rendre",
        description: "Enquêtes pas encore transmises : échéance et état.",
        cible: Aucune, sensibilite: C0, droits: [PilotageEnquetesLire], saisie: None, consigne: None, filtree: false },
    "pilotage.commentaire" => { socle: 47, domaine: "Pilotage", libelle: "Mettre au propre un commentaire",
        description: "Reformule le commentaire d'un indicateur sans changer les chiffres.",
        cible: Aucune, sensibilite: C0, droits: [PilotageCommenter], saisie: Some("Votre commentaire"),
        consigne: Some("Mets au propre ce commentaire d'indicateur : phrases courtes et neutres. N'ajoute aucun chiffre, aucune cause et aucune recommandation absents du texte."), filtree: false },

    // ───── Socle 39 : stages ─────
    "stages.visites_a_faire" => { socle: 39, domaine: "Stages", libelle: "Visites de stage à faire",
        description: "Visites prévues, en retard ou encore à prévoir, pour les stages que vous suivez : élève, organisme, date.",
        cible: Aucune, sensibilite: C1, droits: [StagesLire], saisie: None, consigne: None, filtree: true },
    "stages.eleves_introuvables" => { socle: 39, domaine: "Stages", libelle: "Signalements d'élèves introuvables",
        description: "Élèves signalés introuvables sur leur lieu de stage : élève, organisme, date.",
        cible: Aucune, sensibilite: C2, droits: [StagesLire], saisie: None, consigne: None, filtree: true },
    "stages.message_organisme" => { socle: 39, domaine: "Stages", libelle: "Préparer un message à l'organisme",
        description: "Brouillon de message à l'organisme d'accueil.",
        cible: Aucune, sensibilite: C0, droits: [StagesPreparer], saisie: Some("Objet du message et faits utiles"),
        consigne: Some("Rédige un message courtois à un organisme d'accueil de stage à partir des seuls faits fournis. N'ajoute aucune information sur l'élève et n'invente ni date ni engagement."), filtree: true },
    "stages.compte_rendu_visite" => { socle: 39, domaine: "Stages", libelle: "Mettre au propre un compte rendu de visite",
        description: "Reformule vos notes de visite sans rien ajouter.",
        cible: Aucune, sensibilite: C0, droits: [StagesLire], saisie: Some("Vos notes de visite (sans nom d'élève)"),
        consigne: Some("Mets au propre ces notes de visite de stage : faits, puis points à suivre. N'ajoute aucun fait ni jugement absent des notes."), filtree: true },
}

pub fn metier(code: &str) -> Option<&'static Metier> {
    METIERS.iter().find(|m| m.code == code)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capacite::valider;
    use crate::tache::valider_taches;

    #[test]
    fn les_capacites_et_les_taches_des_metiers_respectent_les_gardes() {
        assert_eq!(valider(CAPACITES_METIERS), Ok(()));
        assert_eq!(valider_taches(TACHES_METIERS), Ok(()));
    }

    #[test]
    fn un_code_metier_ne_double_aucun_code_existant() {
        for m in METIERS {
            assert!(
                !crate::registre::REGISTRE.iter().any(|c| c.id == m.code),
                "{}",
                m.code
            );
            assert!(
                !crate::tache::TACHES.iter().any(|t| t.code == m.code),
                "{}",
                m.code
            );
        }
    }

    #[test]
    fn une_redaction_part_toujours_d_une_saisie() {
        for m in METIERS.iter().filter(|m| m.consigne.is_some()) {
            assert!(m.saisie.is_some(), "{}", m.code);
        }
    }

    #[test]
    fn aucun_metier_n_ecrit_ni_ne_sert_de_donnee_sensible() {
        for c in CAPACITES_METIERS {
            assert_eq!(c.genre, Genre::Lecture, "{}", c.id);
            assert!(c.sensibilite <= Sensibilite::C2, "{}", c.id);
        }
    }
}
