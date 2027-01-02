//! Socle 8, lot N1 — catalogue des natures d'avis déclarées et de leurs émissions par événement.
//!
//! En N1 : les trois situations de la vie scolaire que l'ancien chemin (`reactions.rs`) servait déjà, déclarées
//! avec leur gabarit français. La vie scolaire passe par la brique **par défaut** (réglable par la direction) : quand
//! `ent_ntf_nature_etab.via_brique` est faux pour un établissement, l'ancien chemin prévient seul ; quand il devient vrai, la brique prévient et
//! l'ancien chemin se tait (bascule progressive, jamais les deux). Les autres briques ajoutent leurs natures
//! ici au fil des lots N11 (bascule des émetteurs).

use super::contrat::*;
use ent_events::types;

const PRENOM: Variable = Variable { nom: "prenom", sensibilite: Sensibilite::C1 };
const JOUR: Variable = Variable { nom: "jour", sensibilite: Sensibilite::C0 };
/// Demi-journée de l'avis d'assiduité (socle 12, AS5) : « (matin) », « (après-midi) » ou vide.
const PERIODE: Variable = Variable { nom: "periode", sensibilite: Sensibilite::C0 };
/// Sens de la décision d'assiduité (socle 12, AS5) : « justifiée » ou « non retenue ».
const DECISION: Variable = Variable { nom: "decision", sensibilite: Sensibilite::C0 };

/// L'élève est noté absent à l'appel (CN-01 : 20 minutes pour corriger avant de prévenir).
pub const ABSENCE_CONSTATEE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.absence_constatee",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U2,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: Some(Escalade { si_non_lu_apres_min: 30, vers: Canal::Sms, sms_consenti: true }),
    delai_confirmation_min: Some(20),
    regroupement: Regroupement::FoyerDemiJournee,
    gabarit: Gabarit {
        id: "vie_scolaire.absence_constatee",
        titre: "Absence de {prenom}",
        corps: "{prenom} a été noté(e) absent(e) à l'appel le {jour}{periode}. \
                Vous pouvez justifier cette absence depuis le portail famille.",
        sms: "Vie scolaire : une information concernant {prenom} vous attend sur ScolIA.",
        variables: &[PRENOM, JOUR, PERIODE],
    },
    // Un retard enregistré dans le délai de confirmation remplace l'absence (CN-01).
    annulee_par: &[types::RETARD_DECLARE],
    correction_si_remis: true,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// L'élève est noté en retard : information à lire, regroupable au résumé.
pub const RETARD_CONSTATE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.retard_constate",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Resume,
    gabarit: Gabarit {
        id: "vie_scolaire.retard_constate",
        titre: "Retard de {prenom}",
        corps: "{prenom} a été noté(e) en retard le {jour}.",
        sms: "Vie scolaire : une information concernant {prenom} vous attend sur ScolIA.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Passage à l'infirmerie : la famille doit savoir, sans détail médical (SAN-03). Le droit exigé ne dépend pas de
/// `peut_voir_vs` (socle 8 N0b, E6) ; depuis le socle 34 S0 (contre-revue M1), c'est la règle de santé des familles
/// (autorité parentale, interdiction, majorité : `DroitRequis::Sante`), la même que l'ancien chemin et la lecture.
pub const PASSAGE_INFIRMERIE: NatureAvisDecl = NatureAvisDecl {
    code: "sante.passage_infirmerie",
    version: 1,
    brique: "sante",
    categorie: Categorie::Sante,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Sante,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "sante.passage_infirmerie",
        // Socle 34 S0 (SD-07) : enveloppe neutre. Le texte part chez le prestataire (e-mail, push) et s'affiche sur un
        // écran verrouillé : il ne dit ni « infirmerie » ni « santé ».
        titre: "Information concernant {prenom}",
        corps: "L'établissement souhaite vous transmettre une information concernant {prenom} ({jour}). \
                Contactez la vie scolaire.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: true,
};

/// Socle 34, lot S2b (SAN-141) : « merci de rappeler l'infirmerie ». U3 (on attend la famille pour un enfant à
/// l'infirmerie), enveloppe neutre : ni « infirmerie », ni « santé », ni motif (écran verrouillé, prestataire). Même
/// règle de destinataires que les avis de santé (`DroitRequis::Sante` : autorité parentale, aucune interdiction, élève
/// mineur ; un majeur n'est concerné que par les accès qu'il a rouverts). Jamais à l'élève.
pub const RAPPELER_INFIRMERIE: NatureAvisDecl = NatureAvisDecl {
    code: "sante.rappeler_infirmerie",
    version: 1,
    brique: "sante",
    categorie: Categorie::Sante,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::Sante,
    urgence: Urgence::U3,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::Tous,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: Some(0),
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "sante.rappeler_infirmerie",
        titre: "Merci de rappeler l'établissement",
        corps: "L'établissement cherche à vous joindre au sujet de {prenom}. Merci de le rappeler dès que possible.",
        sms: "ScolIA : merci de rappeler l'établissement au sujet de {prenom}.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: true,
};

/// Socle 34, lot S2c (SAN-215) : trousse d'élève périmée ou à J-30. Information (U0), neutre : ni contenu ni cause ;
/// un avis par date de péremption. L'élève majeur la reçoit lui-même. Dans l'application seulement (contre-revue S2c,
/// constat 12) : l'existence d'une trousse ne part ni par courriel ni en aperçu de notification.
pub const TROUSSE_A_RENOUVELER: NatureAvisDecl = NatureAvisDecl {
    code: "sante.trousse_a_renouveler",
    version: 1,
    brique: "sante",
    categorie: Categorie::Sante,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Sante,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "sante.trousse_a_renouveler",
        titre: "Trousse de {prenom} à renouveler",
        corps: "La trousse de {prenom} déposée à l'établissement arrive à échéance le {jour}. Merci de la renouveler \
                auprès de l'infirmerie.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Socle 34, lot S3a (SAN-175) : une version du PAI attend la signature des titulaires (CS-02 : chacun est avisé).
pub const PAI_A_SIGNER: NatureAvisDecl = NatureAvisDecl {
    code: "sante.pai_a_signer",
    version: 1,
    brique: "sante",
    categorie: Categorie::Sante,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Sante,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "sante.pai_a_signer",
        titre: "PAI de {prenom} à signer",
        corps: "Une version du PAI de {prenom}, signée par le médecin le {jour}, attend votre lecture et votre \
                signature. Tant qu'elle n'est pas en vigueur, la version précédente, s'il y en a une, reste appliquée.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Socle 34, lot S3b (SAN-185) : PAI ou ordonnance à renouveler (J-30), une fois par date.
pub const PAI_A_RENOUVELER: NatureAvisDecl = NatureAvisDecl {
    code: "sante.pai_a_renouveler",
    version: 1,
    brique: "sante",
    categorie: Categorie::Sante,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Sante,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "sante.pai_a_renouveler",
        titre: "PAI de {prenom} à renouveler",
        corps: "Le PAI de {prenom} arrive à échéance le {jour}. Merci de contacter l'infirmerie pour le renouveler et, \
                s'il y en a une, de lui remettre l'ordonnance à jour.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Socle 34, lot S3a (SAN-187, CS-22, R-S22) : ordonnance du PAI échue, volet soins suspendu.
pub const PAI_ORDONNANCE_ECHUE: NatureAvisDecl = NatureAvisDecl {
    code: "sante.pai_ordonnance_echue",
    version: 1,
    brique: "sante",
    categorie: Categorie::Sante,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Sante,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "sante.pai_ordonnance_echue",
        titre: "Ordonnance du PAI de {prenom} à renouveler",
        corps: "L'ordonnance du PAI de {prenom} n'est plus valide depuis le {jour} : les soins prévus sont suspendus et, en \
                cas de besoin, l'établissement appellera le 15. Merci d'en déposer une nouvelle auprès de l'infirmerie.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Le justificatif d'absence est accepté : information (U0), la première à passer au résumé (budget de bruit).
pub const ABSENCE_JUSTIFIEE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.absence_justifiee",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Resume,
    gabarit: Gabarit {
        id: "vie_scolaire.absence_justifiee",
        titre: "Absence de {prenom} justifiée",
        corps: "Le justificatif d'absence de {prenom} a été accepté.",
        sms: "Vie scolaire : une information concernant {prenom} vous attend sur ScolIA.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};


// ───────────────────────── Socle 12, lot AS5 : natures de l'assiduité (§14.5) ─────────────────────────

/// Une absence déjà annoncée à la famille est corrigée (élève présent, localisé, séance annulée) : le démenti
/// suit l'avis (R-AS14). Il ne part que si l'avis est effectivement parti ; avant la remise, l'avis est annulé.
pub const ABSENCE_DEMENTI: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.absence_dementi",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U2,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: Some(0),
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.absence_dementi",
        titre: "Correction concernant {prenom}",
        corps: "L'avis d'absence de {prenom} du {jour}{periode} était inexact : {prenom} n'est pas absent(e). \
                Merci de ne pas en tenir compte, et toutes nos excuses pour ce message.",
        sms: "Vie scolaire : une correction concernant {prenom} vous attend sur ScolIA.",
        variables: &[PRENOM, JOUR, PERIODE],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// La décision sur une absence change de sens après une requalification (justifiée ↔ non retenue) : information
/// (U0) à lire au résumé. Les premières décisions restent portées par `absence_justifiee` (ancien circuit).
pub const ABSENCE_DECISION: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.absence_decision",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Resume,
    gabarit: Gabarit {
        id: "vie_scolaire.absence_decision",
        titre: "Décision modifiée pour {prenom}",
        corps: "La décision concernant l'absence de {prenom} du {jour} a changé : elle est désormais {decision}. \
                Le détail est dans le portail famille.",
        sms: "Vie scolaire : une information concernant {prenom} vous attend sur ScolIA.",
        variables: &[PRENOM, JOUR, DECISION],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Relance graduée d'une absence sans motif (§10.5) : U1 au rappel (ENT, push), montée à U2 au troisième jour
/// scolaire pour ouvrir le SMS ou le courriel (`urgence_plus`, bornée par la nature).
pub const RELANCE_JUSTIFICATIF: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.relance_justificatif",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.relance_justificatif",
        titre: "Motif d'absence attendu pour {prenom}",
        corps: "Nous n'avons pas reçu le motif de l'absence de {prenom} du {jour}. \
                Vous pouvez le donner depuis le portail famille ou joindre la vie scolaire.",
        sms: "Vie scolaire : une information concernant {prenom} vous attend sur ScolIA.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Absence ou retour d'un élève accompagné (AESH), sans motif (§14.3, AS-206). Destinataire : le personnel qui
/// l'accompagne. **Aucun destinataire n'est résolu tant que le moteur ne sait pas prévenir un personnel**
/// (socle 8, N12) : la nature est déclarée, jamais émise vers une famille.
pub const ABSENCE_ELEVE_ACCOMPAGNE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.absence_eleve_accompagne",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Personne,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.absence_eleve_accompagne",
        titre: "Élève accompagné(e) absent(e)",
        corps: "{prenom} est absent(e) le {jour}.",
        sms: "Vie scolaire : une information vous attend sur ScolIA.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Appel à faire (rappel au professeur ou à l'AED) — émetteur : lot AS6, destinataire personnel (N12).
pub const APPEL_A_FAIRE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.appel_a_faire",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Cours,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C0,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.appel_a_faire",
        titre: "Appel à faire",
        corps: "L'appel du {jour} n'est pas encore fait.",
        sms: "ScolIA : un appel est à faire.",
        variables: &[JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Appel non fait (à la vie scolaire) — émetteur : lot AS6, destinataire personnel (N12).
pub const APPEL_NON_FAIT: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.appel_non_fait",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Cours,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C0,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.appel_non_fait",
        titre: "Appel non fait",
        corps: "L'appel du {jour} n'a pas été fait à l'heure.",
        sms: "ScolIA : un appel n'a pas été fait.",
        variables: &[JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Conflit d'appel après une saisie hors ligne — émetteur : lot AS10, destinataire personnel (N12).
pub const CONFLIT_HORS_LIGNE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.conflit_hors_ligne",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Personne,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C0,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.conflit_hors_ligne",
        titre: "Conflit sur un appel hors ligne",
        corps: "Un appel saisi hors ligne le {jour} est en conflit avec une autre saisie : à trancher.",
        sms: "ScolIA : un appel est à trancher.",
        variables: &[JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Absence inquiétante : « prévenir maintenant » (socle 12, AS6, CA-50). Décision humaine de la CPE ou de la
/// direction ; **U3** (sûreté de l'élève), sans délai de confirmation, tous les canaux joignables. Le texte est
/// fixe (aucun texte libre) et ne dit rien de plus que : on n'a pas de nouvelles, merci de nous joindre.
pub const ABSENCE_INQUIETANTE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.absence_inquietante",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::Jamais,
    // Tout responsable au lien actif : un responsable sans le droit « voir la vie scolaire » doit savoir qu'on
    // cherche son enfant. Les interdictions (socle 4) restent relues à chaque remise.
    droit_requis: DroitRequis::Lien,
    urgence: Urgence::U3,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::Tous,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: Some(0),
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.absence_inquietante",
        titre: "Nous cherchons à vous joindre au sujet de {prenom}",
        corps: "{prenom} n'est pas présent(e) à l'établissement le {jour} et nous n'avons pas de nouvelles. \
                Merci de contacter la vie scolaire dès que possible.",
        sms: "Vie scolaire : urgent, merci de contacter l'établissement au sujet de {prenom}.",
        variables: &[PRENOM, JOUR],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: true,
};

// ───────────────────── Bascule des derniers émetteurs (lot N11) ─────────────────────
// Ces natures n'ont plus d'ancien chemin : la brique est seule à prévenir.

/// Un bulletin est publié : la famille qui a le droit de voir les notes en est informée.
pub const BULLETIN_PUBLIE: NatureAvisDecl = NatureAvisDecl {
    code: "evaluations.bulletin_publie",
    version: 1,
    brique: "evaluations",
    categorie: Categorie::Evaluations,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Notes,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "evaluations.bulletin_publie",
        titre: "Bulletin de {prenom} disponible",
        corps: "Le bulletin de {prenom} est disponible dans le portail famille.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Le livret de compétences est publié.
pub const LIVRET_PUBLIE: NatureAvisDecl = NatureAvisDecl {
    code: "evaluations.livret_publie",
    version: 1,
    brique: "evaluations",
    categorie: Categorie::Evaluations,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Notes,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "evaluations.livret_publie",
        titre: "Livret de compétences de {prenom} disponible",
        corps: "Le livret de compétences de {prenom} est disponible dans le portail famille.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Une décision du conseil de classe est publiée aux familles.
pub const CONSEIL_DECISION: NatureAvisDecl = NatureAvisDecl {
    code: "evaluations.conseil_decision",
    version: 1,
    brique: "evaluations",
    categorie: Categorie::Evaluations,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Notes,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "evaluations.conseil_decision",
        titre: "Conseil de classe de {prenom}",
        corps: "Une décision du conseil de classe concernant {prenom} est disponible dans le portail famille.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Accusé de réception d'une réinscription confirmée par la famille.
pub const REINSCRIPTION_CONFIRMEE: NatureAvisDecl = NatureAvisDecl {
    code: "inscriptions.reinscription_confirmee",
    version: 1,
    brique: "inscriptions",
    categorie: Categorie::Inscriptions,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Lien,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "inscriptions.reinscription_confirmee",
        titre: "Réinscription de {prenom} enregistrée",
        corps: "La confirmation de réinscription de {prenom} est enregistrée. Le passage administratif définitif sera traité par l'établissement.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Un document à signer est publié : seule l'enveloppe part, jamais son titre.
pub const DOCUMENT_A_SIGNER: NatureAvisDecl = NatureAvisDecl {
    code: "documents.a_signer",
    version: 1,
    brique: "documents",
    categorie: Categorie::Documents,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::Lien,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "documents.a_signer",
        titre: "Un document à signer pour {prenom}",
        corps: "Un document concernant {prenom} attend votre signature dans le portail famille.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Nouvelle entrée au carnet : ni catégorie ni titre hors de l'ENT (N0a).
pub const CARNET_ENTREE: NatureAvisDecl = NatureAvisDecl {
    code: "vie_scolaire.carnet_entree",
    version: 1,
    brique: "vie_scolaire",
    categorie: Categorie::VieScolaire,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::SiMajeur,
    droit_requis: DroitRequis::VieScolaire,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::UnExterne,
    // SMS seulement pour qui l'a choisi (préférence « vie scolaire »), comme partout dans la brique.
    canaux_defaut: &[Canal::InApp, Canal::Push, Canal::Email, Canal::Sms],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::Aucun,
    gabarit: Gabarit {
        id: "vie_scolaire.carnet_entree",
        titre: "Carnet de correspondance de {prenom}",
        corps: "Une nouvelle entrée a été ajoutée au carnet de correspondance de {prenom}. Connectez-vous à ScolIA pour la lire.",
        sms: "ScolIA : une information concernant {prenom} vous attend.",
        variables: &[PRENOM],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: true,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

// ───────────────────── Messagerie, lot M6 (`16_MESSAGERIE.md` §23, R-M15, R-M16) ─────────────────────
//
// Les natures de la messagerie sont déclarées ici, **avec des enveloppes neutres** : aucune variable, donc ni sujet, ni
// contenu, ni nom d'auteur, ni nom d'élève dans le titre, le corps, le SMS ou l'objet d'un courriel (R-M16 : « Nouveau
// message de l'établissement » au plus). Les destinataires sont les **participants** du fil (pas les liens de l'élève) :
// leur résolution est faite par la messagerie (`msg_m6.rs`) et chaîne la remise du socle 8 ; `aviser` n'est pas appelé
// pour ces natures (extension « destinataires explicites » du lot N11, voir `docs/socles/16_MESSAGERIE_M5_M6_LIVRAISON.md`).
// Restent à déclarer avec leur lot : `messagerie.mot_a_signer` (M7), `messagerie.signalement` et `messagerie.restriction`
// (M10), `publications.nouvelle` (M15).

/// Un nouveau message dans un fil dont le compte est participant nommé (regroupé par fil, une relance au plus).
pub const MESSAGERIE_NOUVEAU_MESSAGE: NatureAvisDecl = NatureAvisDecl {
    code: "messagerie.nouveau_message",
    version: 1,
    brique: "messagerie",
    categorie: Categorie::Messagerie,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::Messagerie,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C2,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::ParObjet,
    gabarit: Gabarit {
        id: "messagerie.nouveau_message",
        titre: "Nouveau message",
        corps: "Un nouveau message vous attend dans la messagerie ScolIA. Connectez-vous pour le lire.",
        sms: "ScolIA : un nouveau message vous attend. Connectez-vous pour le lire.",
        variables: &[],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Un nouveau message dans une boîte de service : aux membres (ENT), à l'astreinte si l'urgence est déterministe.
/// Personnel seulement ; une boîte C3 ne laisse **jamais** l'élève sujet dans l'avis.
pub const MESSAGERIE_NOUVEAU_MESSAGE_BOITE: NatureAvisDecl = NatureAvisDecl {
    code: "messagerie.nouveau_message_boite",
    version: 1,
    brique: "messagerie",
    categorie: Categorie::Messagerie,
    sujet: TypeSujet::Etablissement,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::Messagerie,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C2,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::ParObjet,
    gabarit: Gabarit {
        id: "messagerie.nouveau_message_boite",
        titre: "Nouveau message",
        corps: "Un message attend dans une boîte de service de la messagerie.",
        sms: "ScolIA : un message attend dans une boîte de service.",
        variables: &[],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// « L'établissement attend votre réponse » : à la famille, quand la boîte passe « en attente de la famille ».
pub const MESSAGERIE_REPONSE_ATTENDUE: NatureAvisDecl = NatureAvisDecl {
    code: "messagerie.reponse_attendue",
    version: 1,
    brique: "messagerie",
    categorie: Categorie::Messagerie,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::Messagerie,
    urgence: Urgence::U1,
    sensibilite: Sensibilite::C2,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp, Canal::Push],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::ParObjet,
    gabarit: Gabarit {
        id: "messagerie.reponse_attendue",
        titre: "Réponse attendue",
        corps: "L'établissement attend votre réponse dans la messagerie ScolIA.",
        sms: "ScolIA : l'établissement attend votre réponse. Connectez-vous pour la donner.",
        variables: &[],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Une personne a rejoint la conversation (information, U0) : aux participants famille, sans le nom de qui rejoint.
pub const MESSAGERIE_PARTICIPANT_AJOUTE: NatureAvisDecl = NatureAvisDecl {
    code: "messagerie.participant_ajoute",
    version: 1,
    brique: "messagerie",
    categorie: Categorie::Messagerie,
    sujet: TypeSujet::Eleve,
    eleve_destinataire: EleveDest::Jamais,
    droit_requis: DroitRequis::Messagerie,
    urgence: Urgence::U0,
    sensibilite: Sensibilite::C1,
    plancher: Plancher::InApp,
    canaux_defaut: &[Canal::InApp],
    escalade: None,
    delai_confirmation_min: None,
    regroupement: Regroupement::ParObjet,
    gabarit: Gabarit {
        id: "messagerie.participant_ajoute",
        titre: "Nouveau participant",
        corps: "Une personne de l'établissement a rejoint une de vos conversations.",
        sms: "ScolIA : une conversation a un nouveau participant.",
        variables: &[],
    },
    annulee_par: &[],
    correction_si_remis: false,
    conservation_preuve: false,
    confidentiel_famille: false,
    texte_libre: TexteLibre::Interdit,
    actions_emission: &[],
    brique_u3_autorisee: false,
};

/// Toutes les natures déclarées (l'assemblage les vérifie).
pub const NATURES: &[&NatureAvisDecl] = &[
    &ABSENCE_CONSTATEE,
    &RETARD_CONSTATE,
    &PASSAGE_INFIRMERIE,
    // Socle 34, lot S2b.
    &RAPPELER_INFIRMERIE,
    &TROUSSE_A_RENOUVELER,
    // Socle 34, lot S3a.
    &PAI_A_SIGNER,
    &PAI_ORDONNANCE_ECHUE,
    &PAI_A_RENOUVELER,
    &ABSENCE_JUSTIFIEE,
    // Socle 12, lot AS5 (§14.5).
    &ABSENCE_DEMENTI,
    &ABSENCE_DECISION,
    &RELANCE_JUSTIFICATIF,
    &ABSENCE_ELEVE_ACCOMPAGNE,
    &APPEL_A_FAIRE,
    &APPEL_NON_FAIT,
    &CONFLIT_HORS_LIGNE,
    // Socle 12, lot AS6 : « prévenir maintenant ».
    &ABSENCE_INQUIETANTE,
    // Socle 8, lot N11 : émetteurs sans ancien chemin.
    &BULLETIN_PUBLIE,
    &LIVRET_PUBLIE,
    &CONSEIL_DECISION,
    &REINSCRIPTION_CONFIRMEE,
    &DOCUMENT_A_SIGNER,
    &CARNET_ENTREE,
    // Messagerie, lot M6 (§23) : enveloppes neutres, destinataires = participants du fil.
    &MESSAGERIE_NOUVEAU_MESSAGE,
    &MESSAGERIE_NOUVEAU_MESSAGE_BOITE,
    &MESSAGERIE_REPONSE_ATTENDUE,
    &MESSAGERIE_PARTICIPANT_AJOUTE,
];

fn jour_de(evt: &EvenementVu<'_>, cle: &str) -> Vec<Param> {
    match evt.payload_jour(cle) {
        Some(j) => vec![("jour", ValeurParam::Jour(j))],
        None => Vec::new(),
    }
}

/// Émissions par événement. L'ordre est sans importance ; un événement peut avoir plusieurs natures.
pub const AVIS: &[AvisSurEvenement] = &[
    AvisSurEvenement {
        evenement: types::ELEVE_ABSENCE_DECLARED,
        nature: &ABSENCE_CONSTATEE,
        // Seule l'absence **constatée** à l'appel et pas déjà annoncée prévient la famille.
        // Socle 12 (AS5) : quand l'appel porte `avis_demi_journee`, l'avis est créé par demi-journée par le
        // consommateur `assiduite.familles` (registre `ent_asd_avis_demi_journee`) et non plus par événement.
        filtre: |e| {
            e.payload_str("source") == Some("appel")
                && e.payload_bool("prevenue") != Some(true)
                && e.payload_bool("avis_demi_journee") != Some(true)
        },
        cle: |e| cle_fait(e, "absence"),
        parametres: |e| jour_de(e, "debut"),
    },
    AvisSurEvenement {
        evenement: types::RETARD_DECLARE,
        nature: &RETARD_CONSTATE,
        filtre: |_| true,
        cle: |e| cle_fait(e, "retard"),
        parametres: |e| jour_de(e, "jour"),
    },
    AvisSurEvenement {
        evenement: types::ELEVE_ABSENCE_JUSTIFIED,
        nature: &ABSENCE_JUSTIFIEE,
        filtre: |_| true,
        cle: |e| cle_fait(e, "justifiee"),
        parametres: |_| Vec::new(),
    },
    AvisSurEvenement {
        evenement: "infirmerie.famille_informee",
        nature: &PASSAGE_INFIRMERIE,
        // Déjà avisée par le geste de l'infirmerie, qui nomme les destinataires : pas de second avis.
        filtre: |e| e.payload_bool("avise") != Some(true),
        cle: |e| cle_fait(e, "infirmerie"),
        parametres: |e| jour_de(e, "jour"),
    },
];

/// Nature (code) correspondant à un `kind` de l'ancien chemin, pour la bascule progressive.
pub fn nature_de_kind_ancien(kind: &str) -> Option<&'static str> {
    match kind {
        "absence_constatee" => Some(ABSENCE_CONSTATEE.code),
        "retard" => Some(RETARD_CONSTATE.code),
        "absence_justifiee" => Some(ABSENCE_JUSTIFIEE.code),
        "infirmerie_passage" => Some(PASSAGE_INFIRMERIE.code),
        _ => None,
    }
}

/// Natures sans ancien chemin : la brique est seule à prévenir, le réglage « ancien circuit » n'existe pas pour elles.
pub const SANS_ANCIEN_CHEMIN: &[&str] = &[
    BULLETIN_PUBLIE.code,
    LIVRET_PUBLIE.code,
    CONSEIL_DECISION.code,
    REINSCRIPTION_CONFIRMEE.code,
    DOCUMENT_A_SIGNER.code,
    CARNET_ENTREE.code,
];

/// Nature déclarée par son code.
pub fn nature(code: &str) -> Option<&'static NatureAvisDecl> {
    NATURES.iter().copied().find(|n| n.code == code)
}
