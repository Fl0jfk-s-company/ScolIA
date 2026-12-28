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

    // ───── Socle 15 : absences des personnels ─────
    "absences.impact_du_jour" => { socle: 15, domaine: "Absences des personnels", libelle: "Séances à couvrir aujourd'hui",
        description: "Nombre de séances à couvrir aujourd'hui et état des remplacements. Jamais la nature d'une absence.",
        cible: Aucune, sensibilite: C1, droits: [PersonnelsAbsencesLireOrganisation], saisie: None, consigne: None, filtree: false },
    "absences.message_familles" => { socle: 15, domaine: "Absences des personnels", libelle: "Préparer le message aux familles",
        description: "Brouillon annonçant des cours non assurés ou modifiés, sans jamais dire pourquoi.",
        cible: Aucune, sensibilite: C0, droits: [PersonnelsAbsencesLireOrganisation], saisie: Some("Classes, cours et horaires concernés"),
        consigne: Some("Rédige un message aux familles annonçant les cours modifiés ou non assurés, à partir des informations fournies. N'indique jamais la raison d'une absence, ne nomme aucun motif (maladie, congé, décès, grève ou autre)."), filtree: false },

    // ───── Socle 16 : messagerie ─────
    "messagerie.boite_a_traiter" => { socle: 16, domaine: "Messagerie", libelle: "Messages à traiter d'une boîte",
        description: "Fils d'une boîte dont vous êtes membre : nouveaux, urgents, à échéance. Sujets seulement.",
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
