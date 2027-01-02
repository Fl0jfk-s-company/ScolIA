//! Logique pure de l'écran de l'assistant (testée sans navigateur).

use ent_web_api::ia_types::{ConversationCompleteIaDto, MetierIaDto, TEXTE_IA_MAX};

pub const TACHE_REFORMULER: &str = "texte.reformuler";

/// Fonctions proposées dans le filtre du journal.
pub const TACHES_FILTRABLES: [&str; 13] = [
    "texte.reformuler",
    "message.preparer",
    "assistant.etat",
    "classes.lister",
    "a_faire.expliquer",
    "notifications.bilan_du_matin",
    "matin.resumer",
    "question.frequente",
    "conversation.repondre",
    "messagerie.fil_resumer",
    "document.repondre",
    "document.rechercher",
    "annonces.traduire",
];

/// Suite d'adresse des filtres du journal ; « au » inclus devient la borne exclusive du lendemain.
pub fn composer_filtres(
    personne: Option<uuid::Uuid>,
    tache: &str,
    du: &str,
    au: &str,
    refus: bool,
    alertes: bool,
) -> String {
    let jour = |t: &str| chrono::NaiveDate::parse_from_str(t, "%Y-%m-%d").ok();
    // Minuit à l'heure affichée par le journal (Paris), pas à l'heure UTC.
    let minuit = |d: chrono::NaiveDate| {
        crate::noyau::temps::paris_vers_utc(d.and_time(chrono::NaiveTime::MIN))
            .format("%Y-%m-%dT%H:%M:%SZ")
    };
    let mut f = String::new();
    if let Some(p) = personne {
        f.push_str(&format!("&user_id={p}"));
    }
    if !tache.is_empty() {
        f.push_str(&format!("&tache={tache}"));
    }
    if let Some(d) = jour(du) {
        f.push_str(&format!("&du={}", minuit(d)));
    }
    if let Some(a) = jour(au).and_then(|d| d.succ_opt()) {
        f.push_str(&format!("&au={}", minuit(a)));
    }
    if refus {
        f.push_str("&refus=true");
    }
    if alertes {
        f.push_str("&alertes=true");
    }
    f
}

/// Libellé lisible d'une tâche ; un code inconnu s'affiche tel quel (jamais d'erreur d'écran).
pub fn libelle_tache(code: &str) -> String {
    match code {
        "texte.reformuler" => "Reformuler un texte".to_string(),
        "message.preparer" => "Préparer un message".to_string(),
        "assistant.etat" => "État de l'assistant".to_string(),
        "assistant.journal" => "Résumé du journal de l'assistant".to_string(),
        "classes.lister" => "Classes et effectifs".to_string(),
        "a_faire.expliquer" => "Ce que j'ai à faire".to_string(),
        "notifications.bilan_du_matin" => "Familles prévenues aujourd'hui".to_string(),
        "matin.resumer" => "Résumé de ma journée".to_string(),
        "question.frequente" => "Question fréquente".to_string(),
        "conversation.repondre" => "Conversation".to_string(),
        "messagerie.fil_resumer" => "Résumer un fil de messages".to_string(),
        "document.repondre" => "Question sur un document".to_string(),
        "document.rechercher" => "Recherche dans les documents".to_string(),
        "examens.plan_proposer" => "Examens : proposer un plan d'aménagement".to_string(),
        "examens.plan_controler" => "Examens : contrôler un plan".to_string(),
        "examens.information_brouillon" => {
            "Examens : préparer l'information aux familles".to_string()
        }
        "examens.mesure_expliquer" => "Examens : expliquer une mesure".to_string(),
        autre => LIBELLES_METIERS
            .iter()
            .find(|(c, _)| *c == autre)
            .map_or_else(|| autre.to_string(), |(_, l)| l.to_string()),
    }
}

/// Noms des fonctions par domaine dans les réglages, le journal et les coûts (un essai les compare au catalogue du serveur).
const LIBELLES_METIERS: &[(&str, &str)] = &[
    ("annonces.traduire", "Annonces : traduire une annonce"),
    (
        "annonces.texte_alternatif",
        "Annonces : proposer le texte d'une image",
    ),
    (
        "annonces.lettre_brouillon",
        "Annonces : assembler une lettre d'information",
    ),
    ("annonces.preparer_relance", "Annonces : qui relancer"),
    (
        "agenda.mon_agenda",
        "Agenda : mon agenda des sept prochains jours",
    ),
    ("agenda.ma_soiree", "Agenda : ma soirée de rendez-vous"),
    (
        "automatisations.regles",
        "Automatisations : expliquer les règles de l'établissement",
    ),
    (
        "finances.questions_familles",
        "Finances : questions des familles en attente",
    ),
    (
        "finances.brouillons_a_emettre",
        "Finances : pièces prêtes à émettre",
    ),
    (
        "finances.depots_organismes",
        "Finances : factures d'organismes à déposer",
    ),
    (
        "finances.expliquer_ligne",
        "Finances : expliquer les lignes d'une facture",
    ),
    ("finances.solde", "Finances : reste dû pour un élève"),
    (
        "finances.simuler_grille",
        "Finances : coût d'une grille pour les familles types",
    ),
    (
        "finances.etat_contributions",
        "Finances : état des contributions de l'année",
    ),
    (
        "finances.avoirs_lot",
        "Finances : préparer des avoirs en lot",
    ),
    (
        "finances.reponse_contestation",
        "Finances : préparer la réponse à une famille",
    ),
    (
        "visio.continuite_suivi",
        "Visioconférence : suivi de la continuité pédagogique",
    ),
    (
        "accueil.qui_peut_chercher",
        "Accueil et sûreté : qui peut venir chercher un élève",
    ),
    (
        "absences.mes_absences",
        "Absences des personnels : mes absences",
    ),
    (
        "absences.lire_convocation",
        "Absences des personnels : lire les dates d'une convocation",
    ),
    (
        "messagerie.tri_boite",
        "Messagerie : trier les nouveaux messages d'une boîte",
    ),
    (
        "documents.pieces_manquantes",
        "Documents : pièces manquantes d'un élève",
    ),
    (
        "documents.courrier_brouillon",
        "Documents : préparer le corps d'un courrier",
    ),
    (
        "assiduite.ce_matin",
        "Assiduité : ce qui reste à traiter aujourd'hui",
    ),
    (
        "assiduite.courrier_brouillon",
        "Assiduité : préparer un courrier d'assiduité",
    ),
    (
        "assiduite.expliquer_decompte",
        "Assiduité : pourquoi ces demi-journées comptent",
    ),
    (
        "assiduite.preparer_signalement",
        "Assiduité : préparer la synthèse d'un signalement",
    ),
    (
        "assiduite.statistiques",
        "Assiduité : absences par classe et par jour",
    ),
    (
        "discipline.file",
        "Vie scolaire : incidents en attente de suite",
    ),
    (
        "discipline.eleve_synthese",
        "Vie scolaire : synthèse vie scolaire d'un élève",
    ),
    (
        "discipline.rapport_mettre_au_propre",
        "Vie scolaire : mettre au propre un rapport",
    ),
    (
        "discipline.texte_famille",
        "Vie scolaire : proposer le texte pour la famille",
    ),
    (
        "surete.point_situation",
        "Accueil et sûreté : préparer un point de situation",
    ),
    (
        "surete.compte_rendu_exercice",
        "Accueil et sûreté : rédiger un compte rendu d'exercice",
    ),
    (
        "absences.impact_du_jour",
        "Absences des personnels : séances à couvrir aujourd'hui",
    ),
    (
        "absences.message_familles",
        "Absences des personnels : préparer le message aux familles",
    ),
    (
        "messagerie.boite_a_traiter",
        "Messagerie : messages à traiter d'une boîte",
    ),
    ("annonces.suivi", "Annonces : où en sont mes publications"),
    ("annonces.brouillon", "Annonces : préparer une annonce"),
    ("annonces.facile_a_lire", "Annonces : version facile à lire"),
    (
        "annonces.relire",
        "Annonces : vérifier un texte avant publication",
    ),
    (
        "autorisations.suivi_campagne",
        "Formulaires et autorisations : renouvellement des autorisations",
    ),
    (
        "formulaires.proposer",
        "Formulaires et autorisations : proposer les questions d'un formulaire",
    ),
    (
        "formulaires.expliquer",
        "Formulaires et autorisations : expliquer un texte d'accord simplement",
    ),
    (
        "cahier.reports_a_decider",
        "Cahier de textes : reports de travail à décider",
    ),
    (
        "cahier.consigne_claire",
        "Cahier de textes : rendre une consigne plus claire",
    ),
    (
        "evaluations.remarques",
        "Évaluations : remarques sur les appréciations",
    ),
    (
        "evaluations.consigne_sujet",
        "Évaluations : clarifier un sujet d'évaluation",
    ),
    (
        "competences.attestations_a_renouveler",
        "Compétences : attestations à renouveler",
    ),
    (
        "competences.element_simple",
        "Compétences : expliquer une compétence aux familles",
    ),
    (
        "bulletins.appreciation_mettre_au_propre",
        "Bulletins : mettre au propre une appréciation",
    ),
    (
        "bulletins.appreciation_relire",
        "Bulletins : vérifier une appréciation",
    ),
    (
        "automatisations.etat",
        "Automatisations : état des automatisations",
    ),
    ("orientation.a_relancer", "Orientation : élèves à relancer"),
    (
        "orientation.suivis_ouverts",
        "Orientation : suivis en cours",
    ),
    (
        "orientation.message_familles",
        "Orientation : préparer un message d'orientation",
    ),
    (
        "orientation.compte_rendu",
        "Orientation : compte rendu d'entretien",
    ),
    (
        "orientation.formation_expliquer",
        "Orientation : expliquer une formation",
    ),
    ("cdi.mes_listes", "CDI : mes listes de lecture"),
    (
        "cdi.presentation_selection",
        "CDI : présenter une sélection",
    ),
    (
        "instances.elections",
        "Instances : élections en préparation",
    ),
    (
        "instances.compte_rendu",
        "Instances : mettre en forme un compte rendu",
    ),
    (
        "finances.impayes_tranches",
        "Finances : impayés par ancienneté",
    ),
    (
        "finances.prescription",
        "Finances : factures proches de la prescription",
    ),
    (
        "finances.relance_brouillon",
        "Finances : préparer une relance",
    ),
    (
        "paiements.message_echeancier",
        "Paiements : proposer un échéancier par écrit",
    ),
    (
        "conformite.demandes_droits",
        "Conformité : demandes d'accès aux données",
    ),
    (
        "conformite.conservation",
        "Conformité : durées de conservation",
    ),
    (
        "conformite.reponse_brouillon",
        "Conformité : préparer une réponse à une demande",
    ),
    (
        "restauration.passages_jour",
        "Restauration : passages au self aujourd'hui",
    ),
    (
        "restauration.message_familles",
        "Restauration : préparer un message cantine",
    ),
    (
        "internat.effectif_soir",
        "Internat : repas de l'internat ce soir",
    ),
    (
        "internat.message_familles",
        "Internat : préparer un message d'internat",
    ),
    ("voyages.a_venir", "Voyages et sorties : sorties à venir"),
    (
        "voyages.presentation_familles",
        "Voyages et sorties : présenter un voyage aux familles",
    ),
    (
        "periscolaire.services",
        "Périscolaire : activités et transports",
    ),
    (
        "periscolaire.presentation_activite",
        "Périscolaire : présenter une activité",
    ),
    (
        "materiel.a_traiter",
        "Matériel et locaux : matériel et interventions",
    ),
    (
        "materiel.securite",
        "Matériel et locaux : contrôles de sécurité",
    ),
    (
        "materiel.demande_intervention",
        "Matériel et locaux : rédiger une demande d'intervention",
    ),
    (
        "espaces.place_occupee",
        "Espaces de travail : place occupée par mes espaces",
    ),
    (
        "espaces.message_groupe",
        "Espaces de travail : préparer une consigne au groupe",
    ),
    (
        "visio.continuite_mes_seances",
        "Visioconférence : mes séances à distance à proposer",
    ),
    (
        "visio.consignes_connexion",
        "Visioconférence : préparer les consignes de connexion",
    ),
    ("pilotage.enquetes", "Pilotage : enquêtes à rendre"),
    (
        "pilotage.commentaire",
        "Pilotage : mettre au propre un commentaire",
    ),
    (
        "stages.visites_a_faire",
        "Stages : visites de stage à faire",
    ),
    (
        "stages.eleves_introuvables",
        "Stages : signalements d'élèves introuvables",
    ),
    (
        "stages.message_organisme",
        "Stages : préparer un message à l'organisme",
    ),
    (
        "stages.compte_rendu_visite",
        "Stages : mettre au propre un compte rendu de visite",
    ),
];

/// Texte recevable avant envoi : non vide, pas plus de [`TEXTE_IA_MAX`] caractères (le serveur recontrôle).
pub fn reformulation_recevable(texte: &str) -> Result<(), &'static str> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Saisissez le texte à reformuler.");
    }
    if t.chars().count() > TEXTE_IA_MAX {
        return Err("Le texte est trop long : 4 000 caractères au plus.");
    }
    Ok(())
}

/// Longueur maximale d'un message de conversation (le serveur recontrôle).
pub const MESSAGE_IA_MAX: usize = 4000;

/// Tons de réponse proposés (liste fermée, identique à la base).
pub const TONS: [&str; 3] = ["neutre", "court", "detaille"];

pub fn libelle_ton(code: &str) -> String {
    match code {
        "neutre" => "Neutre".to_string(),
        "court" => "Court".to_string(),
        "detaille" => "Détaillé".to_string(),
        autre => autre.to_string(),
    }
}

/// Auteur lisible d'un message de conversation.
pub fn auteur_lisible(code: &str) -> &'static str {
    if code == "assistant" {
        "Assistant (généré automatiquement)"
    } else {
        "Vous"
    }
}

/// Titre d'une conversation, avec un titre par défaut quand il est vide.
pub fn titre_affiche(titre: &str) -> String {
    let t = titre.trim();
    if t.is_empty() {
        "Conversation sans titre".to_string()
    } else {
        t.to_string()
    }
}

/// Message recevable avant envoi : non vide, borné.
pub fn message_recevable(texte: &str) -> Result<(), &'static str> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Saisissez votre message.");
    }
    if t.chars().count() > MESSAGE_IA_MAX {
        return Err("Le message est trop long : 4 000 caractères au plus.");
    }
    Ok(())
}

/// Libellé d'un état de brouillon.
pub fn etat_brouillon_lisible(etat: &str) -> String {
    match etat {
        "propose" => "À confirmer",
        "confirme" => "En cours",
        "execute" => "Effectué",
        "abandonne" => "Abandonné",
        "expire" => "Expiré",
        "refuse_reverification" => "Refusé : l'état a changé",
        "echec" => "Échec",
        autre => autre,
    }
    .to_string()
}

/// Seul un brouillon « à confirmer » peut être confirmé, modifié ou abandonné.
pub fn peut_confirmer(etat: &str) -> bool {
    etat == "propose"
}

/// Montant en euros, virgule décimale (« 50,00 € »).
pub fn euros(centimes: u32) -> String {
    format!("{},{:02} €", centimes / 100, centimes % 100)
}

/// Motifs d'incident (liste fermée du serveur) : (code, libellé).
pub const MOTIFS_INCIDENT: &[(&str, &str)] = &[
    ("fuite_donnees", "Fuite de données"),
    ("contenu_illicite", "Contenu illicite"),
    ("signalement_personne", "Signalement d'une personne"),
    ("enquete_interne", "Enquête interne"),
    ("autre", "Autre motif"),
];

pub fn motif_incident_lisible(code: &str) -> String {
    MOTIFS_INCIDENT
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| l.to_string())
}

pub fn etat_incident_lisible(etat: &str) -> String {
    match etat {
        "ouvert" => "En attente de validation".to_string(),
        "valide" => "Validé : accès ouvert".to_string(),
        "refuse" => "Refusé".to_string(),
        "clos" => "Clos".to_string(),
        autre => autre.to_string(),
    }
}

/// Une autre personne peut valider ou refuser tant que l'incident est ouvert (le serveur refuse l'ouvreur et l'auteur).
pub fn peut_decider_incident(etat: &str) -> bool {
    etat == "ouvert"
}

pub fn peut_lire_incident(etat: &str) -> bool {
    etat == "valide"
}

pub fn peut_clore_incident(etat: &str) -> bool {
    matches!(etat, "ouvert" | "valide")
}

/// Consigne recevable avant envoi : non vide, pas plus de [`TEXTE_IA_MAX`] caractères (le serveur recontrôle).
pub fn consigne_recevable(consigne: &str) -> Result<(), &'static str> {
    let t = consigne.trim();
    if t.is_empty() {
        return Err("Dites à l'assistant ce que le message doit contenir.");
    }
    if t.chars().count() > TEXTE_IA_MAX {
        return Err("La consigne est trop longue : 4 000 caractères au plus.");
    }
    Ok(())
}

/// Publics visés d'une entrée de documentation (liste fermée).
pub const PUBLICS_DOCUMENT: &[(&str, &str)] = &[
    ("personnels", "Personnels"),
    ("familles", "Familles"),
    ("eleves", "Élèves"),
    ("tous", "Tout le monde"),
];

pub fn public_document_lisible(code: &str) -> &'static str {
    PUBLICS_DOCUMENT
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Public inconnu")
}

pub fn etat_document_lisible(etat: &str) -> &'static str {
    match etat {
        "a_valider" => "À valider",
        "validee" => "Publiée",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

/// Une entrée à valider peut l'être ; le serveur refuse l'auteur lui-même (validation par une autre personne).
pub fn peut_valider_document(etat: &str) -> bool {
    etat == "a_valider"
}

pub fn peut_retirer_document(etat: &str) -> bool {
    etat != "retiree"
}

/// Question recevable avant envoi : non vide, 500 caractères au plus (le serveur recontrôle).
pub fn question_documents_recevable(q: &str) -> Result<(), &'static str> {
    let t = q.trim();
    if t.is_empty() {
        return Err("Posez votre question en quelques mots.");
    }
    if t.chars().count() > 500 {
        return Err("La question est trop longue : 500 caractères au plus.");
    }
    Ok(())
}

/// Entrée recevable avant envoi : titre (200) et texte (20 000) non vides et bornés ; le serveur recontrôle.
pub fn entree_document_recevable(titre: &str, texte: &str) -> Result<(), &'static str> {
    if titre.trim().is_empty() || titre.trim().chars().count() > 200 {
        return Err("Le titre est obligatoire (200 caractères au plus).");
    }
    if texte.trim().is_empty() || texte.trim().chars().count() > 20_000 {
        return Err("Le texte est obligatoire (20 000 caractères au plus).");
    }
    Ok(())
}

// ── Journal de l'assistant (ia.journal.lire) et panneau latéral ────────────────────────────────────────────────

/// Nombre de lignes du journal demandées à chaque page (le serveur borne à 200).
/// Qui a demandé la marque « hors IA ».
/// Marques que ce compte ne peut pas nommer (fiches protégées) : leur nombre, pour qu'elles ne semblent pas perdues.
pub fn phrase_proteges(n: u32) -> Option<String> {
    match n {
        0 => None,
        1 => Some("1 élève à la fiche protégée est aussi hors IA.".to_string()),
        n => Some(format!(
            "{n} élèves à la fiche protégée sont aussi hors IA."
        )),
    }
}

/// Portée qu'exige le serveur pour répondre : certaines questions se limitent au périmètre de la personne (ses classes),
/// les autres demandent le droit sur tout l'établissement.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Portee {
    Perimetre,
    Etablissement,
}

/// Exemples de questions, chacun avec les droits dont **un seul** suffit à le proposer. Affichage seulement : le serveur décide.
const SUGGESTIONS: &[(Portee, &[&str], &str)] = {
    use Portee::{Etablissement as E, Perimetre as P};
    &[
        (
            P,
            &["eleves.annuaire", "eleves.lire"],
            "Combien d'élèves par niveau ?",
        ),
        (
            E,
            &["appel.verifier"],
            "Quels appels manquent aujourd'hui ?",
        ),
        (
            P,
            &["absences.lire"],
            "Absences non justifiées depuis 7 jours ?",
        ),
        (
            P,
            &["absences.lire"],
            "Quels élèves ont le plus de retards ?",
        ),
        (E, &["notes.lire"], "Quelle est la moyenne par niveau ?"),
        (E, &["notes.lire"], "Quels élèves sont en difficulté ?"),
        (E, &["facturation.lire"], "Factures impayées ?"),
        (E, &["absences.lire"], "Qui est absent aujourd'hui ?"),
        (E, &["eleves.annuaire"], "Liste des élèves de la 4B"),
        (
            E,
            &["personnels.services.lire"],
            "Qui sont les professeurs de la 4B ?",
        ),
        (E, &["eleves.gerer"], "Combien d'élèves sans compte ?"),
        (E, &["discipline.alertes.lire"], "Alertes CPE ouvertes ?"),
        (E, &["ia.utiliser"], "Mes cours aujourd'hui ?"),
        (
            E,
            &["agenda.lieux.lire"],
            "Quelles salles sont libres à 14h ?",
        ),
        (
            E,
            &["ia.utiliser"],
            "Qu'est-ce qu'on mange à la cantine demain ?",
        ),
        (E, &["ia.utiliser"], "Quel est le programme de la semaine ?"),
    ]
};

pub fn suggestions(a: impl Fn(&str, Portee) -> bool) -> Vec<&'static str> {
    SUGGESTIONS
        .iter()
        .filter(|(portee, droits, _)| droits.iter().any(|d| a(d, *portee)))
        .map(|(_, _, q)| *q)
        .collect()
}

/// Exemples que le serveur joint à « je ne comprends pas » et à « aide ».
pub fn exemples_de_la_reponse(donnees: &serde_json::Value) -> Vec<String> {
    donnees["capacites"]
        .as_array()
        .map(|v| {
            v.iter()
                .filter_map(|x| x.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

/// Le serveur explique pourquoi l'assistant ne répond pas (503) : on garde son message au lieu de l'erreur générique.
pub fn erreur_assistant(e: ent_web_api::ApiError) -> ent_web_api::ApiError {
    match e {
        ent_web_api::ApiError::Serveur(503, message) if !message.trim().is_empty() => {
            ent_web_api::ApiError::Conflit(message)
        }
        autre => autre,
    }
}

/// Page que la réponse propose d'ouvrir, interne à l'ENT web seulement, avec son intitulé.
pub fn lien_de_la_reponse(donnees: &serde_json::Value) -> Option<(String, &'static str)> {
    let l = donnees
        .get("lien")
        .and_then(|v| v.as_str())
        .filter(|l| l.starts_with("/web/"))?;
    let libelle = match l {
        "/web/assistant/message" => "Préparer un message",
        "/web/eleves" => "Ouvrir la liste des élèves",
        "/web/absences" => "Ouvrir les absences",
        "/web/assiduite" => "Ouvrir l'assiduité",
        _ => "Ouvrir la page",
    };
    Some((l.to_string(), libelle))
}

/// Un message refusé avant d'être enregistré (session, saisie, réseau) ; après un refus de l'assistant, il est dans la conversation.
pub fn message_non_enregistre(e: &ent_web_api::ApiError) -> bool {
    use ent_web_api::ApiError as E;
    matches!(
        e,
        E::NonConnecte | E::Introuvable(_) | E::Invalide(_) | E::Reseau(_) | E::Indisponible
    )
}

/// Retour d'un message de conversation : sans réponse, on dit pourquoi au lieu d'un simple « enregistré ».
pub fn retour_message(v: &serde_json::Value, mention_habituelle: &str) -> String {
    if !v["reponse"].is_null() {
        return "Message enregistré.".to_string();
    }
    match v["mention"]
        .as_str()
        .filter(|m| !m.is_empty() && *m != mention_habituelle)
    {
        Some(pourquoi) => format!("Message enregistré, sans réponse. {pourquoi}"),
        None => {
            "Message enregistré, sans réponse : l'assistant ne peut pas répondre pour le moment."
                .to_string()
        }
    }
}

/// Élèves nommés par une réponse : (lien vers leur page, libellé). Seuls les liens internes à l'ENT web sont suivis.
pub fn eleves_de_la_reponse(donnees: &serde_json::Value) -> Vec<(Option<String>, String)> {
    let Some(l) = donnees.get("eleves").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    let texte =
        |e: &serde_json::Value, c: &str| e.get(c).and_then(|v| v.as_str()).map(str::to_string);
    l.iter()
        .filter_map(|e| {
            let nom = texte(e, "nom")?;
            let prenom = texte(e, "prenom").unwrap_or_default();
            let classe = texte(e, "classe")
                .map(|c| format!(" ({c})"))
                .unwrap_or_default();
            let lien = texte(e, "lien").filter(|l| l.starts_with("/web/"));
            Some((lien, format!("{prenom} {nom}{classe}")))
        })
        .collect()
}

pub fn demandeur_lisible(code: &str) -> &'static str {
    match code {
        "responsable" => "Demandée par un responsable",
        "eleve_majeur" => "Demandée par l'élève majeur",
        _ => "Décidée par l'établissement",
    }
}

pub const JOURNAL_PAGE: usize = 50;

pub fn decision_lisible(code: &str) -> &'static str {
    match code {
        "repondu" => "Répondu",
        "partiel" => "Réponse partielle",
        "refuse" => "Refusé",
        "indisponible" => "Indisponible",
        _ => "Décision inconnue",
    }
}

pub fn mode_lisible(code: &str) -> &'static str {
    match code {
        "avec_modele" => "Avec modèle de langage",
        "sans_modele" => "Sans modèle",
        _ => "Mode inconnu",
    }
}

/// Mesure d'une demande : « 120 → 80 jetons », ou un tiret quand aucun modèle n'a été appelé.
pub fn jetons_lisibles(entree: Option<i32>, sortie: Option<i32>) -> String {
    match (entree, sortie) {
        (Some(e), Some(s)) => format!("{e} → {s} jetons"),
        _ => "—".to_string(),
    }
}

/// Une page pleine laisse supposer qu'il y en a une autre : on propose « Charger la suite ».
pub fn page_suivante_possible(recues: usize) -> bool {
    recues >= JOURNAL_PAGE
}

/// Part de retours « utile » en pourcentage entier ; `None` sans aucun retour.
pub fn part_utile(utiles: i64, pas_utiles: i64) -> Option<i64> {
    let total = utiles + pas_utiles;
    (total > 0).then(|| (utiles * 100 + total / 2) / total)
}

/// Les liens du panneau latéral selon les droits (le serveur reste juge) : (libellé, adresse).
pub fn liens_panneau(
    peut_journal: bool,
    peut_parametrer: bool,
) -> Vec<(&'static str, &'static str)> {
    let mut v = vec![
        ("Toutes mes conversations", "/web/assistant/conversations"),
        ("Reformuler un texte en pleine page", "/web/assistant"),
        ("Documents de l'établissement", "/web/assistant/documents"),
        ("L'assistant par domaine", "/web/assistant/metiers"),
    ];
    if peut_journal {
        v.push(("Journal de l'assistant", "/web/assistant/journal"));
    }
    if peut_parametrer {
        v.push(("Réglages de l'assistant", "/web/assistant/reglages"));
    }
    v
}

/// Texte du fichier « mes conversations » : une section par conversation, les messages dans l'ordre.
pub fn export_conversations(conversations: &[ConversationCompleteIaDto]) -> String {
    let mut texte = String::from("Mes conversations avec l'assistant\n");
    for c in conversations {
        texte.push_str(&format!(
            "\n=== {} (effacée le {}) ===\n",
            titre_affiche(&c.conversation.titre),
            c.conversation.effacer_apres.format("%d/%m/%Y")
        ));
        for m in &c.messages {
            texte.push_str(&format!(
                "\n{} :\n{}\n",
                auteur_lisible(&m.auteur),
                m.contenu
            ));
        }
    }
    texte
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documents_libelles_et_garde_fous() {
        assert_eq!(public_document_lisible("familles"), "Familles");
        assert_eq!(public_document_lisible("x"), "Public inconnu");
        assert_eq!(etat_document_lisible("validee"), "Publiée");
        assert!(peut_valider_document("a_valider") && !peut_valider_document("validee"));
        assert!(peut_retirer_document("validee") && !peut_retirer_document("retiree"));
        assert!(question_documents_recevable("  ").is_err());
        assert!(question_documents_recevable(&"a".repeat(501)).is_err());
        assert!(question_documents_recevable("Horaires du CDI ?").is_ok());
        assert!(entree_document_recevable("", "x").is_err());
        assert!(entree_document_recevable("T", &"a".repeat(20_001)).is_err());
        assert!(entree_document_recevable("T", "x").is_ok());
    }

    #[test]
    fn texte_vide_ou_trop_long_refuse() {
        assert!(reformulation_recevable("   ").is_err());
        assert!(reformulation_recevable("Bonjour").is_ok());
        assert!(reformulation_recevable(&"a".repeat(TEXTE_IA_MAX)).is_ok());
        assert!(reformulation_recevable(&"a".repeat(TEXTE_IA_MAX + 1)).is_err());
    }

    #[test]
    fn incidents_libelles_et_actions() {
        assert_eq!(motif_incident_lisible("fuite_donnees"), "Fuite de données");
        assert_eq!(motif_incident_lisible("inconnu"), "inconnu");
        assert!(peut_decider_incident("ouvert") && !peut_decider_incident("valide"));
        assert!(
            peut_lire_incident("valide")
                && !peut_lire_incident("ouvert")
                && !peut_lire_incident("clos")
        );
        assert!(
            peut_clore_incident("ouvert")
                && peut_clore_incident("valide")
                && !peut_clore_incident("clos")
        );
        assert!(etat_incident_lisible("valide").contains("accès"));
    }

    #[test]
    fn consigne_vide_ou_trop_longue_refusee() {
        assert!(consigne_recevable("  ").is_err());
        assert!(consigne_recevable("Prévenir de la sortie de jeudi").is_ok());
        assert!(consigne_recevable(&"a".repeat(TEXTE_IA_MAX + 1)).is_err());
    }

    #[test]
    fn conversation_libelles_et_messages() {
        assert_eq!(titre_affiche("  "), "Conversation sans titre");
        assert_eq!(titre_affiche("Mon sujet"), "Mon sujet");
        assert_eq!(auteur_lisible("personne"), "Vous");
        assert!(auteur_lisible("assistant").contains("automatiquement"));
        assert!(message_recevable("").is_err());
        assert!(message_recevable("Bonjour").is_ok());
        assert!(message_recevable(&"a".repeat(MESSAGE_IA_MAX + 1)).is_err());
        assert_eq!(libelle_ton("detaille"), "Détaillé");
    }

    #[test]
    fn etats_de_brouillon() {
        assert!(peut_confirmer("propose"));
        for e in [
            "confirme",
            "execute",
            "abandonne",
            "expire",
            "refuse_reverification",
            "echec",
        ] {
            assert!(!peut_confirmer(e));
        }
        assert_eq!(etat_brouillon_lisible("propose"), "À confirmer");
        assert_eq!(etat_brouillon_lisible("autre_chose"), "autre_chose");
    }

    #[test]
    fn libelles_et_euros() {
        assert_eq!(libelle_tache("texte.reformuler"), "Reformuler un texte");
        assert_eq!(libelle_tache("inconnue.x"), "inconnue.x");
        assert_eq!(euros(5000), "50,00 €");
        assert_eq!(euros(1205), "12,05 €");
    }

    #[test]
    fn journal_et_panneau() {
        assert_eq!(decision_lisible("repondu"), "Répondu");
        assert_eq!(decision_lisible("zzz"), "Décision inconnue");
        assert_eq!(mode_lisible("sans_modele"), "Sans modèle");
        assert_eq!(jetons_lisibles(Some(120), Some(80)), "120 → 80 jetons");
        assert_eq!(jetons_lisibles(None, None), "—");
        assert!(page_suivante_possible(JOURNAL_PAGE) && !page_suivante_possible(JOURNAL_PAGE - 1));
        assert_eq!(part_utile(0, 0), None);
        assert_eq!(part_utile(3, 1), Some(75));
        assert_eq!(part_utile(0, 4), Some(0));
        let base = liens_panneau(false, false);
        assert_eq!(base.len(), 4);
        assert!(base.iter().any(|(_, a)| a.ends_with("/metiers")));
        let tous = liens_panneau(true, true);
        assert!(tous.iter().any(|(_, a)| a.ends_with("/journal")));
        assert!(tous.iter().any(|(_, a)| a.ends_with("/reglages")));
    }
}

#[cfg(test)]
mod tests_questions {
    use super::*;

    #[test]
    fn les_exemples_suivent_les_droits() {
        assert!(suggestions(|_, _| false).is_empty());
        let vs = suggestions(|d, p| {
            d == "absences.lire" || (d == "notes.lire" && p == Portee::Perimetre)
        });
        assert!(
            !vs.is_empty()
                && vs
                    .iter()
                    .all(|q| !q.contains("Factures") && !q.contains("moyenne"))
        );
    }

    #[test]
    fn les_eleves_nommes_ne_suivent_que_des_liens_de_lent() {
        let d = serde_json::json!({ "eleves": [
            { "nom": "Martin", "prenom": "Léa", "classe": "3B", "lien": "/web/eleves/1" },
            { "nom": "Durand", "lien": "https://exemple.invalid/x" },
        ]});
        let l = eleves_de_la_reponse(&d);
        assert_eq!(
            l[0],
            (
                Some("/web/eleves/1".to_string()),
                "Léa Martin (3B)".to_string()
            )
        );
        assert_eq!(l[1].0, None);
        assert!(eleves_de_la_reponse(&serde_json::Value::Null).is_empty());
    }
}

#[cfg(test)]
mod tests_export {
    use super::*;

    #[test]
    fn la_saisie_est_rendue_quand_rien_n_est_enregistre() {
        use ent_web_api::ApiError as E;
        assert!(message_non_enregistre(&E::Reseau("coupure".into())));
        assert!(message_non_enregistre(&E::Invalide("trop long".into())));
        assert!(!message_non_enregistre(&E::Interdit("quota".into())));
        assert!(!message_non_enregistre(&E::Conflit("refus".into())));
    }

    #[test]
    fn export_reprend_titre_auteurs_et_messages() {
        let c: ConversationCompleteIaDto = serde_json::from_value(serde_json::json!({
            "conversation": { "id": "00000000-0000-0000-0000-000000000001", "titre": "Essai",
                "eleve_id": null, "cree_le": "2026-12-01T10:00:00Z", "maj_le": "2026-12-01T10:00:00Z", "effacer_apres": "2027-01-01T10:00:00Z" },
            "messages": [{ "rang": 1, "auteur": "personne", "contenu": "Bonjour", "cree_le": "2026-12-01T10:00:00Z" }],
            "mention": "m"
        }))
        .expect("conversation");
        let t = export_conversations(&[c]);
        assert!(t.contains("=== Essai (effacée le 01/01/2027) ==="), "{t}");
        assert!(t.contains("Bonjour"), "{t}");
    }
}

/// Les fonctions regroupées par domaine, dans l'ordre reçu du serveur.
pub fn par_domaine(metiers: &[MetierIaDto]) -> Vec<(String, Vec<MetierIaDto>)> {
    let mut groupes: Vec<(String, Vec<MetierIaDto>)> = Vec::new();
    for m in metiers {
        match groupes.iter_mut().find(|(d, _)| *d == m.domaine) {
            Some((_, l)) => l.push(m.clone()),
            None => groupes.push((m.domaine.clone(), vec![m.clone()])),
        }
    }
    groupes
}

/// Ce qui empêche de lancer, ou rien.
pub fn metier_incomplet(m: &MetierIaDto, cible: &str, texte: &str) -> Option<&'static str> {
    match m.cible.as_str() {
        "eleve" if cible.is_empty() => return Some("Choisissez un élève."),
        "boite" if cible.is_empty() => return Some("Choisissez une boîte."),
        _ => {}
    }
    if m.saisie.is_some() && texte.trim().is_empty() {
        return Some("Saisissez le texte demandé.");
    }
    (texte.chars().count() > TEXTE_IA_MAX)
        .then_some("Le texte est trop long : 4 000 caractères au plus.")
}

#[cfg(test)]
mod tests_metiers {
    use super::*;

    fn m(domaine: &str, cible: &str, saisie: Option<&str>) -> MetierIaDto {
        MetierIaDto {
            code: format!("{domaine}.x"),
            domaine: domaine.into(),
            libelle: String::new(),
            description: String::new(),
            cible: cible.into(),
            saisie: saisie.map(Into::into),
            avec_modele: false,
        }
    }

    #[test]
    fn regroupe_sans_changer_l_ordre() {
        let g = par_domaine(&[
            m("A", "aucune", None),
            m("B", "aucune", None),
            m("A", "eleve", None),
        ]);
        assert_eq!(
            g.iter()
                .map(|(d, l)| (d.as_str(), l.len()))
                .collect::<Vec<_>>(),
            [("A", 2), ("B", 1)]
        );
    }

    #[test]
    fn chaque_fonction_du_catalogue_a_un_nom_lisible() {
        let catalogue = include_str!("../../../../../../crates/ent-ia/src/metiers.rs");
        let codes: Vec<&str> = catalogue
            .lines()
            .filter_map(|l| l.trim().strip_prefix('"')?.split_once("\" => { socle"))
            .map(|(c, _)| c)
            .collect();
        assert_eq!(codes.len(), LIBELLES_METIERS.len());
        for c in codes {
            assert_ne!(libelle_tache(c), c, "{c}");
        }
    }

    #[test]
    fn exige_la_cible_et_le_texte() {
        assert!(metier_incomplet(&m("A", "eleve", None), "", "").is_some());
        assert!(metier_incomplet(&m("A", "aucune", Some("Faits")), "", "  ").is_some());
        assert!(metier_incomplet(&m("A", "aucune", None), "", "").is_none());
    }
}

/// Écran d'une destination reconnue : (adresse, libellé du lien). Le serveur ne donne jamais d'adresse.
pub fn adresse_destination(code: &str) -> Option<(&'static str, &'static str)> {
    Some(match code {
        "absences" => ("/web/absences", "Ouvrir les absences"),
        "notes" => ("/web/evaluations", "Ouvrir les évaluations"),
        "messagerie" => ("/web/messages", "Ouvrir la messagerie"),
        "agenda" => ("/web/agenda", "Ouvrir l'agenda"),
        "emploi_du_temps" => ("/web/edt/semaine", "Ouvrir l'emploi du temps"),
        "facturation" => ("/web/mes-factures", "Ouvrir les factures"),
        "eleves" => ("/web/eleves", "Ouvrir les élèves"),
        "assistant_reglages" => (
            "/web/assistant/reglages",
            "Ouvrir les réglages de l'assistant",
        ),
        _ => return None,
    })
}

/// Ce qu'une demande de liste désigne.
pub fn libelle_liste(code: &str) -> &'static str {
    match code {
        "absents_aujourdhui" => "les élèves absents aujourd'hui",
        "absences_non_justifiees" => "les absences à justifier",
        "retards" => "les retards",
        "sans_compte" => "les élèves sans compte",
        "impayes_famille" => "les factures impayées",
        _ => "une liste d'élèves",
    }
}

#[cfg(test)]
mod tests_destinations {
    use super::*;

    #[test]
    fn chaque_destination_du_coeur_a_son_ecran() {
        for code in [
            "absences",
            "notes",
            "messagerie",
            "agenda",
            "emploi_du_temps",
            "facturation",
            "eleves",
            "assistant_reglages",
        ] {
            assert!(adresse_destination(code).is_some(), "{code}");
        }
        assert!(adresse_destination("inconnu").is_none());
    }
}

#[cfg(test)]
mod tests_filtres {
    use super::*;

    #[test]
    fn les_filtres_vides_ne_demandent_rien() {
        assert_eq!(
            composer_filtres(None, "", "", "pas une date", false, false),
            ""
        );
    }

    #[test]
    fn la_date_de_fin_est_comprise() {
        let f = composer_filtres(
            Some(uuid::Uuid::nil()),
            "resume",
            "2027-01-31",
            "2027-01-31",
            true,
            true,
        );
        assert_eq!(
            f,
            "&user_id=00000000-0000-0000-0000-000000000000&tache=resume\
             &du=2027-01-30T23:00:00Z&au=2027-01-31T23:00:00Z&refus=true&alertes=true"
        );
    }
}
