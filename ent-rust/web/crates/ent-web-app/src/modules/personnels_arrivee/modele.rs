//! Logique d'écran pure de l'arrivée guidée d'un agent (socle 6, lot P11b, PRS-28) : listes fermées, validation des
//! étapes, corps des requêtes, plan d'exécution reprenable et récapitulatif. Aucune règle métier : le serveur juge
//! chaque écriture (nature, dates, chevauchement, hiérarchie des profils, correspondances de personnes).

use chrono::NaiveDate;
use ent_types::personnels::{
    AgentFonctionBody, CorrespondanceAgentDto, CreerAgentBody, EngagementBody,
    FonctionCatalogueDto, PersonneAgentBody,
};
use uuid::Uuid;

use crate::modules::personnels_annuaire::modele::{libelle_nature, libelle_profil};

/// Natures d'engagement proposées (codes fermés du serveur, `a_preciser` exclu : on choisit à l'arrivée).
pub const NATURES: [&str; 18] = [
    "titulaire",
    "stagiaire",
    "contractuel",
    "vacataire",
    "maitre_contractuel",
    "maitre_agree",
    "delegue_auxiliaire",
    "aed",
    "aesh",
    "assistant_langue",
    "salarie_organisme",
    "agent_collectivite",
    "mis_a_disposition",
    "intervenant",
    "benevole",
    "service_civique",
    "apprenti",
    "stagiaire_ecole",
];

/// Natures à durée limitée : date de fin et référent exigés par le serveur (rappel affiché, pas une règle).
pub const NATURES_LIMITEES: [&str; 4] = [
    "intervenant",
    "benevole",
    "stagiaire_ecole",
    "service_civique",
];

pub const EMPLOYEURS: [(&str, &str); 7] = [
    ("etat", "État"),
    ("collectivite", "Collectivité"),
    ("organisme_gestion", "Organisme de gestion"),
    ("association", "Association"),
    ("autre_etablissement", "Autre établissement"),
    ("aucun", "Aucun employeur"),
    ("inconnu", "Employeur inconnu"),
];

pub const MOTIFS_ARRIVEE: [(&str, &str); 7] = [
    ("rentree", "Rentrée"),
    ("nomination", "Nomination"),
    ("mutation", "Mutation"),
    ("remplacement", "Remplacement"),
    ("creation_poste", "Création de poste"),
    ("renouvellement", "Renouvellement"),
    ("autre", "Autre motif"),
];

pub fn options_natures() -> Vec<(String, String)> {
    NATURES
        .iter()
        .map(|c| (c.to_string(), libelle_nature(c).to_string()))
        .collect()
}

pub fn options_employeurs() -> Vec<(String, String)> {
    EMPLOYEURS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn options_motifs_arrivee() -> Vec<(String, String)> {
    MOTIFS_ARRIVEE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

pub fn libelle_employeur(code: &str) -> &'static str {
    EMPLOYEURS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Employeur inconnu")
}

pub fn libelle_motif_arrivee(code: &str) -> &'static str {
    MOTIFS_ARRIVEE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Motif inconnu")
}

pub fn nature_limitee(code: &str) -> bool {
    NATURES_LIMITEES.contains(&code)
}

/// Étapes de l'assistant, dans l'ordre.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Etape {
    Personne,
    Engagement,
    Fonction,
    Acces,
    Recapitulatif,
}

pub const ETAPES: [Etape; 5] = [
    Etape::Personne,
    Etape::Engagement,
    Etape::Fonction,
    Etape::Acces,
    Etape::Recapitulatif,
];

impl Etape {
    pub fn titre(self) -> &'static str {
        match self {
            Etape::Personne => "La personne",
            Etape::Engagement => "L'engagement",
            Etape::Fonction => "La fonction",
            Etape::Acces => "L'accès au compte",
            Etape::Recapitulatif => "Récapitulatif",
        }
    }

    pub fn numero(self) -> usize {
        ETAPES.iter().position(|e| *e == self).unwrap_or(0) + 1
    }

    pub fn suivante(self) -> Option<Etape> {
        ETAPES.get(self.numero()).copied()
    }

    pub fn precedente(self) -> Option<Etape> {
        self.numero()
            .checked_sub(2)
            .and_then(|i| ETAPES.get(i).copied())
    }
}

/// Texte saisi : vide après rognage = absent.
pub fn optionnel(texte: &str) -> Option<String> {
    let t = texte.trim();
    (!t.is_empty()).then(|| t.to_string())
}

/// Adresse plausible (un `@` entouré de texte, un point dans le domaine) : le serveur reste juge.
pub fn email_plausible(texte: &str) -> bool {
    let t = texte.trim();
    match t.split_once('@') {
        Some((local, domaine)) => {
            !local.is_empty()
                && !domaine.starts_with('.')
                && !domaine.ends_with('.')
                && domaine.contains('.')
                && !t.contains(char::is_whitespace)
        }
        None => false,
    }
}

/// Saisie de l'étape « personne ».
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisiePersonne {
    pub nom: String,
    pub prenom: String,
    pub email: String,
}

/// Erreurs de l'étape « personne » : (nom, e-mail).
pub fn valider_personne(s: &SaisiePersonne) -> (Option<String>, Option<String>) {
    let nom = s
        .nom
        .trim()
        .is_empty()
        .then(|| "Indiquez le nom de famille.".to_string());
    let email = (!s.email.trim().is_empty() && !email_plausible(&s.email))
        .then(|| "Cette adresse e-mail ne semble pas valide.".to_string());
    (nom, email)
}

/// Une personne déjà connue est choisie, ou une nouvelle identité est confirmée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChoixPersonne {
    /// Pas encore tranché (ou aucune correspondance).
    Aucun,
    Existante(Uuid),
    NouvelleConfirmee,
}

pub fn corps_creation(s: &SaisiePersonne, choix: ChoixPersonne) -> CreerAgentBody {
    match choix {
        ChoixPersonne::Existante(id) => CreerAgentBody {
            personne_id: Some(id),
            ..CreerAgentBody::default()
        },
        _ => CreerAgentBody {
            personne: Some(PersonneAgentBody {
                nom: s.nom.trim().to_string(),
                prenom: optionnel(&s.prenom),
                email: optionnel(&s.email),
                ..PersonneAgentBody::default()
            }),
            confirmer_nouvelle: choix == ChoixPersonne::NouvelleConfirmee,
            ..CreerAgentBody::default()
        },
    }
}

/// Saisie de l'étape « engagement ».
#[derive(Clone, Debug, PartialEq)]
pub struct SaisieEngagement {
    pub nature: String,
    pub employeur: String,
    pub du: String,
    pub au: String,
    pub quotite: String,
    pub motif: String,
    /// Agent référent (identifiant), pour les seules natures limitées.
    pub referent: String,
}

impl Default for SaisieEngagement {
    fn default() -> Self {
        Self {
            nature: "contractuel".into(),
            employeur: "etat".into(),
            du: String::new(),
            au: String::new(),
            quotite: String::new(),
            motif: "nomination".into(),
            referent: String::new(),
        }
    }
}

fn jour(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Quotité en pourcentage : vide = non précisée ; sinon un nombre de 1 à 100 (virgule acceptée).
pub fn lire_quotite(texte: &str) -> Result<Option<f64>, String> {
    let t = texte.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<f64>() {
        Ok(v) if v > 0.0 && v <= 100.0 => Ok(Some(v)),
        _ => Err("La quotité est un pourcentage entre 1 et 100.".to_string()),
    }
}

/// Erreurs de l'étape « engagement » : (date de début, date de fin, quotité).
pub fn valider_engagement(
    s: &SaisieEngagement,
) -> (Option<String>, Option<String>, Option<String>) {
    let du = jour(&s.du);
    let erreur_du = du
        .is_none()
        .then(|| "Indiquez le premier jour de l'engagement.".to_string());
    let limitee = nature_limitee(&s.nature);
    let erreur_au = if s.au.trim().is_empty() {
        limitee.then(|| "Cette nature d'engagement exige une date de fin.".to_string())
    } else {
        match (du, jour(&s.au)) {
            (_, None) => Some("Cette date de fin n'est pas valide.".to_string()),
            (Some(d), Some(a)) if a < d => {
                Some("La fin ne peut pas précéder le début.".to_string())
            }
            (Some(d), Some(a))
                if limitee
                    && d.checked_add_months(chrono::Months::new(12))
                        .is_some_and(|borne| a > borne) =>
            {
                Some("Cette nature d'engagement dure un an au plus (prolongeable).".to_string())
            }
            _ => None,
        }
    };
    (erreur_du, erreur_au, lire_quotite(&s.quotite).err())
}

/// Les natures limitées exigent un référent (le serveur refuse l'engagement sans lui).
pub fn valider_referent(s: &SaisieEngagement) -> Option<String> {
    (nature_limitee(&s.nature) && Uuid::parse_str(&s.referent).is_err())
        .then(|| "Cette nature d'engagement exige un référent.".to_string())
}

/// Ce qui est déjà écrit ne se modifie plus ; le reste se corrige, même après un refus du serveur.
pub fn etape_modifiable(e: Etape, a: &Avancement) -> bool {
    match e {
        Etape::Personne => a.agent.is_none(),
        Etape::Engagement => !a.engagement,
        Etape::Fonction => !a.fonction,
        Etape::Acces => !a.invitation,
        Etape::Recapitulatif => true,
    }
}

/// Corps de l'engagement ; `None` tant que la saisie est invalide.
pub fn corps_engagement(s: &SaisieEngagement) -> Option<EngagementBody> {
    let du = jour(&s.du)?;
    let quotite_pct = lire_quotite(&s.quotite).ok()?;
    let (_, erreur_au, _) = valider_engagement(s);
    if erreur_au.is_some() || valider_referent(s).is_some() {
        return None;
    }
    Some(EngagementBody {
        du: Some(du),
        au: jour(&s.au),
        nature: s.nature.clone(),
        employeur_type: s.employeur.clone(),
        quotite_pct,
        motif_arrivee: optionnel(&s.motif),
        referent_agent_id: nature_limitee(&s.nature)
            .then(|| Uuid::parse_str(&s.referent).ok())
            .flatten(),
        ..EngagementBody::default()
    })
}

/// La fonction est la principale de l'agent : début le jour de l'engagement, sans fin.
pub fn corps_fonction(code: &str, du: Option<NaiveDate>) -> AgentFonctionBody {
    AgentFonctionBody {
        fonction_code: code.to_string(),
        principale: true,
        du,
        au: None,
    }
}

/// Profil d'accès proposé par la fonction ; à défaut, enseignant. La direction peut le changer.
pub fn profil_propose(catalogue: &[FonctionCatalogueDto], code: &str) -> String {
    catalogue
        .iter()
        .find(|f| f.code == code)
        .and_then(|f| f.profil_propose.clone())
        .filter(|p| {
            crate::modules::personnels_annuaire::modele::PROFILS_INVITATION
                .iter()
                .any(|(c, _)| c == p)
        })
        .unwrap_or_else(|| "prof".to_string())
}

pub fn options_fonctions(catalogue: &[FonctionCatalogueDto]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = catalogue
        .iter()
        .map(|f| (f.code.clone(), f.libelle.clone()))
        .collect();
    v.sort_by_key(|a| a.1.to_lowercase());
    v.insert(0, (String::new(), "— Choisir une fonction —".to_string()));
    v
}

/// Ce qui est déjà écrit : l'exécution reprend après un échec sans rien recréer ni dupliquer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Avancement {
    pub agent: Option<Uuid>,
    pub engagement: bool,
    pub fonction: bool,
    pub invitation: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    CreerAgent,
    AjouterEngagement,
    AjouterFonction,
    Inviter,
}

/// Actions restantes, dans l'ordre. L'invitation n'est demandée que si l'e-mail est connu et l'envoi choisi.
pub fn actions_restantes(a: &Avancement, avec_fonction: bool, inviter: bool) -> Vec<Action> {
    let mut v = Vec::new();
    if a.agent.is_none() {
        v.push(Action::CreerAgent);
    }
    if !a.engagement {
        v.push(Action::AjouterEngagement);
    }
    if avec_fonction && !a.fonction {
        v.push(Action::AjouterFonction);
    }
    if inviter && !a.invitation {
        v.push(Action::Inviter);
    }
    v
}

/// L'envoi de l'invitation par e-mail exige une adresse sur la fiche.
pub fn peut_inviter(email: &str) -> bool {
    email_plausible(email)
}

pub fn libelle_avertissement(code: &str) -> &'static str {
    match code {
        "personne_est_eleve" => "Cette personne est aussi élève de l'établissement.",
        "personne_responsable" => {
            "Cette personne est aussi responsable d'élève : elle aura deux casquettes, sans cumul de droits."
        }
        _ => "Point d'attention signalé par le serveur.",
    }
}

pub fn libelle_raison(raison: &str) -> &'static str {
    match raison {
        "email" => "Même adresse e-mail",
        "nom" => "Même nom",
        _ => "Ressemblance",
    }
}

pub fn phrase_correspondance(c: &CorrespondanceAgentDto) -> String {
    let nom = match &c.prenom {
        Some(p) => format!("{p} {}", c.nom),
        None => c.nom.clone(),
    };
    let mut morceaux = vec![nom, libelle_raison(&c.raison).to_string()];
    if let Some(m) = &c.email_masque {
        morceaux.push(m.clone());
    }
    morceaux.join(" — ")
}

/// Lignes du récapitulatif, écrites avant toute écriture : ce qui sera créé, tel que saisi.
pub fn lignes_recapitulatif(
    personne: &SaisiePersonne,
    choix: ChoixPersonne,
    e: &SaisieEngagement,
    fonction: Option<&str>,
    profil: Option<&str>,
) -> Vec<(&'static str, String)> {
    let nom = match optionnel(&personne.prenom) {
        Some(p) => format!("{p} {}", personne.nom.trim()),
        None => personne.nom.trim().to_string(),
    };
    let mut v = vec![(
        "Personne",
        match choix {
            ChoixPersonne::Existante(_) => {
                format!("{nom} (personne déjà connue de l'établissement)")
            }
            _ => nom,
        },
    )];
    if let Some(m) = optionnel(&personne.email) {
        v.push(("Adresse e-mail", m));
    }
    let du = jour(&e.du)
        .map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_default();
    let fin = jour(&e.au)
        .map(|d| format!("au {}", d.format("%d/%m/%Y")))
        .unwrap_or_else(|| "sans date de fin".to_string());
    v.push((
        "Engagement",
        format!(
            "{} — {} — du {du} {fin}",
            libelle_nature(&e.nature),
            libelle_employeur(&e.employeur)
        ),
    ));
    if let Ok(Some(q)) = lire_quotite(&e.quotite) {
        v.push(("Quotité", format!("{q} %")));
    }
    v.push((
        "Motif d'arrivée",
        libelle_motif_arrivee(&e.motif).to_string(),
    ));
    if let Some(f) = fonction {
        v.push(("Fonction principale", f.to_string()));
    }
    v.push((
        "Accès au compte",
        match profil {
            Some(p) => format!(
                "Invitation par e-mail, profil {}",
                libelle_profil(p).to_lowercase()
            ),
            None => "Pas d'invitation pour le moment".to_string(),
        },
    ));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> SaisiePersonne {
        SaisiePersonne {
            nom: " Durand ".into(),
            prenom: "Léa".into(),
            email: "lea@exemple.fr".into(),
        }
    }

    #[test]
    fn les_codes_fermes_ont_un_libelle() {
        for n in NATURES {
            assert_ne!(libelle_nature(n), "Nature inconnue", "{n}");
        }
        assert_eq!(options_natures().len(), NATURES.len());
        assert_eq!(options_employeurs().len(), EMPLOYEURS.len());
        assert_eq!(options_motifs_arrivee().len(), MOTIFS_ARRIVEE.len());
        assert_eq!(libelle_employeur("x"), "Employeur inconnu");
        assert!(nature_limitee("benevole") && !nature_limitee("aed"));
    }

    #[test]
    fn les_etapes_s_enchainent_dans_l_ordre() {
        assert_eq!(Etape::Personne.precedente(), None);
        assert_eq!(Etape::Personne.suivante(), Some(Etape::Engagement));
        assert_eq!(Etape::Recapitulatif.suivante(), None);
        assert_eq!(Etape::Recapitulatif.precedente(), Some(Etape::Acces));
        assert_eq!(Etape::Fonction.numero(), 3);
    }

    #[test]
    fn la_personne_exige_un_nom_et_un_email_plausible() {
        assert_eq!(valider_personne(&saisie()), (None, None));
        let (nom, mail) = valider_personne(&SaisiePersonne {
            nom: "  ".into(),
            email: "pas une adresse".into(),
            ..SaisiePersonne::default()
        });
        assert!(nom.is_some() && mail.is_some());
        assert!(email_plausible("a@b.fr") && !email_plausible("a@b") && !email_plausible("@b.fr"));
        assert!(!email_plausible("a b@c.fr") && !email_plausible("a@.fr"));
        let (_, mail) = valider_personne(&SaisiePersonne {
            nom: "X".into(),
            ..SaisiePersonne::default()
        });
        assert!(mail.is_none(), "l'e-mail est facultatif");
    }

    #[test]
    fn le_corps_de_creation_suit_le_choix() {
        let nouvelle = corps_creation(&saisie(), ChoixPersonne::Aucun);
        assert!(!nouvelle.confirmer_nouvelle && nouvelle.personne_id.is_none());
        let p = nouvelle.personne.unwrap();
        assert_eq!(
            (p.nom.as_str(), p.prenom.as_deref()),
            ("Durand", Some("Léa"))
        );
        assert!(corps_creation(&saisie(), ChoixPersonne::NouvelleConfirmee).confirmer_nouvelle);
        let id = Uuid::from_u128(7);
        let c = corps_creation(&saisie(), ChoixPersonne::Existante(id));
        assert_eq!(c.personne_id, Some(id));
        assert!(
            c.personne.is_none(),
            "une personne connue n'est jamais recréée"
        );
    }

    #[test]
    fn l_engagement_valide_dates_et_quotite() {
        let mut e = SaisieEngagement::default();
        let (du, _, _) = valider_engagement(&e);
        assert!(du.is_some());
        assert!(corps_engagement(&e).is_none());
        e.du = "2026-12-14".into();
        e.au = "2026-12-01".into();
        assert!(valider_engagement(&e).1.is_some());
        e.au = "2027-07-07".into();
        e.quotite = "50,5".into();
        assert_eq!(valider_engagement(&e), (None, None, None));
        let c = corps_engagement(&e).unwrap();
        assert_eq!(c.quotite_pct, Some(50.5));
        assert_eq!(c.du, NaiveDate::from_ymd_opt(2026, 12, 14));
        assert_eq!(c.nature, "contractuel");
        e.quotite = "150".into();
        assert!(valider_engagement(&e).2.is_some() && corps_engagement(&e).is_none());
        e.quotite = "abc".into();
        assert!(lire_quotite(&e.quotite).is_err());
        assert_eq!(lire_quotite("  "), Ok(None));
    }

    #[test]
    fn le_profil_vient_de_la_fonction_sinon_enseignant() {
        let f = |code: &str, profil: Option<&str>| FonctionCatalogueDto {
            id: Uuid::nil(),
            code: code.into(),
            libelle: code.into(),
            famille: "x".into(),
            profil_propose: profil.map(str::to_string),
            propre_etablissement: false,
        };
        let cat = vec![f("aed", Some("cpe")), f("x", None), f("y", Some("inconnu"))];
        assert_eq!(profil_propose(&cat, "aed"), "cpe");
        assert_eq!(profil_propose(&cat, "x"), "prof");
        assert_eq!(profil_propose(&cat, "y"), "prof");
        assert_eq!(profil_propose(&cat, "absent"), "prof");
        assert_eq!(options_fonctions(&cat)[0].0, "");
        assert!(corps_fonction("aed", None).principale);
    }

    #[test]
    fn l_execution_reprend_ou_elle_s_est_arretee() {
        let mut a = Avancement::default();
        assert_eq!(
            actions_restantes(&a, true, true),
            vec![
                Action::CreerAgent,
                Action::AjouterEngagement,
                Action::AjouterFonction,
                Action::Inviter
            ]
        );
        assert_eq!(
            actions_restantes(&a, false, false),
            vec![Action::CreerAgent, Action::AjouterEngagement]
        );
        a.agent = Some(Uuid::from_u128(1));
        a.engagement = true;
        assert_eq!(
            actions_restantes(&a, true, true),
            vec![Action::AjouterFonction, Action::Inviter]
        );
        a.fonction = true;
        a.invitation = true;
        assert!(actions_restantes(&a, true, true).is_empty());
    }

    #[test]
    fn le_recapitulatif_dit_ce_qui_sera_fait() {
        let e = SaisieEngagement {
            du: "2026-12-14".into(),
            quotite: "80".into(),
            ..SaisieEngagement::default()
        };
        let l = lignes_recapitulatif(
            &saisie(),
            ChoixPersonne::Aucun,
            &e,
            Some("Professeur"),
            Some("prof"),
        );
        let texte: Vec<String> = l.iter().map(|(a, b)| format!("{a}: {b}")).collect();
        assert!(texte[0].contains("Léa Durand"));
        assert!(texte.iter().any(|t| t.contains("Contractuel")
            && t.contains("14/12/2026")
            && t.contains("sans date de fin")));
        assert!(texte.iter().any(|t| t.contains("80 %")));
        assert!(texte.iter().any(|t| t.contains("Invitation par e-mail")));
        let sans = lignes_recapitulatif(
            &saisie(),
            ChoixPersonne::Existante(Uuid::nil()),
            &e,
            None,
            None,
        );
        assert!(sans[0].1.contains("déjà connue"));
        assert!(sans.last().unwrap().1.contains("Pas d'invitation"));
    }

    #[test]
    fn les_correspondances_sont_lisibles() {
        let c = CorrespondanceAgentDto {
            personne_id: Uuid::nil(),
            nom: "Durand".into(),
            prenom: Some("Léa".into()),
            email_masque: Some("l***@exemple.fr".into()),
            raison: "email".into(),
            a_un_compte: false,
            est_agent: false,
        };
        assert_eq!(
            phrase_correspondance(&c),
            "Léa Durand — Même adresse e-mail — l***@exemple.fr"
        );
        assert_ne!(
            libelle_avertissement("personne_est_eleve"),
            libelle_avertissement("autre")
        );
    }

    #[test]
    fn une_nature_limitee_exige_fin_et_referent_avant_toute_creation() {
        let mut e = SaisieEngagement {
            nature: "benevole".into(),
            du: "2026-12-14".into(),
            ..SaisieEngagement::default()
        };
        assert!(valider_engagement(&e).1.is_some(), "fin obligatoire");
        e.au = "2027-12-15".into();
        assert!(valider_engagement(&e).1.is_some(), "un an au plus");
        e.au = "2027-12-14".into();
        assert_eq!(valider_engagement(&e), (None, None, None));
        assert!(valider_referent(&e).is_some() && corps_engagement(&e).is_none());
        e.referent = Uuid::from_u128(5).to_string();
        assert_eq!(valider_referent(&e), None);
        let c = corps_engagement(&e).unwrap();
        assert_eq!(c.referent_agent_id, Some(Uuid::from_u128(5)));
        e.nature = "contractuel".into();
        assert_eq!(corps_engagement(&e).unwrap().referent_agent_id, None);
    }

    #[test]
    fn apres_la_creation_ce_qui_n_est_pas_ecrit_reste_modifiable() {
        let mut a = Avancement {
            agent: Some(Uuid::from_u128(1)),
            ..Avancement::default()
        };
        assert!(!etape_modifiable(Etape::Personne, &a));
        assert!(etape_modifiable(Etape::Engagement, &a));
        a.engagement = true;
        assert!(!etape_modifiable(Etape::Engagement, &a));
        assert!(etape_modifiable(Etape::Fonction, &a));
    }
}
