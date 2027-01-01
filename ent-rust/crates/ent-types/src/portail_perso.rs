//! Socle 29, lots P9 à P13 : ce que la personne et l'établissement règlent sur l'accueil (`docs/socles/29_PORTAILS.md`
//! §11.3, §13, §14). La composition est **pure** (testée sans base) et n'ouvre jamais un droit : elle ne fait que ranger
//! les tuiles que le serveur a déjà accordées.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::portail::{EtatTuile, PortailAujourdhui, ProfilPortail, TuilePortail};

/// Une tuile que l'on peut ranger, avec les profils qui peuvent la recevoir.
pub struct TuileConnue {
    pub code: &'static str,
    pub titre: &'static str,
    pub profils: &'static [ProfilPortail],
}

use ProfilPortail::*;
const PERSONNELS: &[ProfilPortail] = &[
    Professeur,
    VieScolaire,
    Accueil,
    Secretariat,
    Direction,
    Comptabilite,
    Personnel,
];
const PILOTAGE: &[ProfilPortail] = &[Direction, Comptabilite, Secretariat];
const FAMILLES: &[ProfilPortail] = &[Famille, Eleve];
const TOUS: &[ProfilPortail] = &[
    Famille,
    Eleve,
    Professeur,
    VieScolaire,
    Accueil,
    Secretariat,
    Direction,
    Comptabilite,
    Personnel,
];

const fn tc(
    code: &'static str,
    titre: &'static str,
    profils: &'static [ProfilPortail],
) -> TuileConnue {
    TuileConnue {
        code,
        titre,
        profils,
    }
}

/// Catalogue des tuiles rangeables, dans l'ordre d'origine. Les tuiles posées par un mode (journée modifiée, rentrée,
/// vacances, examens…) n'y sont pas : elles restent toujours en tête.
pub const TUILES: &[TuileConnue] = &[
    tc("afaire.famille", "À faire", &[Famille]),
    tc("edt.enfants", "Aujourd'hui", &[Famille]),
    tc("cdi.mes_prets", "Prêts à rendre", &[Eleve]),
    tc("cdi.documentaliste", "CDI", PERSONNELS),
    tc("vs.jour", "Vie scolaire du jour", PERSONNELS),
    tc(
        "edt.journee",
        "Ma journée",
        &[
            Eleve,
            Professeur,
            VieScolaire,
            Accueil,
            Secretariat,
            Direction,
            Comptabilite,
            Personnel,
        ],
    ),
    tc("accueil.absence", "Accueil", PERSONNELS),
    tc(
        "inscriptions.instruire",
        "Inscriptions à instruire",
        PERSONNELS,
    ),
    tc("eleves.propositions", "Coordonnées à valider", PERSONNELS),
    tc(
        "direction.protections",
        "Protections à confirmer",
        PERSONNELS,
    ),
    tc("personnels.absences", "Personnels absents", PERSONNELS),
    tc("compta.achats", "Achats à valider", PILOTAGE),
    tc("compta.factures", "Factures fournisseurs", PILOTAGE),
    tc("paiements.lots", "Paiements fournisseurs", PILOTAGE),
    tc("paiements.recouvrement", "Paiements des familles", PILOTAGE),
    tc("paie.suivi", "Paie et RH", PILOTAGE),
    tc("bourses.instruction", "Bourses", PILOTAGE),
    tc("examens.suivi", "Examens", PILOTAGE),
    tc("postbac.alertes", "Apprentissage et post-bac", PILOTAGE),
    tc("rappels.miens", "Mes rappels", TOUS),
    tc("messagerie.non_lus", "Messages", TOUS),
    tc("annonces.une", "À la une", TOUS),
    tc("sorties.famille", "Sortie à venir", FAMILLES),
    tc("notes.geste", "Notes", FAMILLES),
];

/// Tuiles que personne ne peut masquer (R-PO15) : la base le refuse aussi.
pub const ESSENTIELLES: [&str; 2] = ["afaire.famille", "journee.modifiee"];

/// Tuiles dont les lignes peuvent dire un nom ou un sujet : le mode discret n'en garde que le nombre.
const NOMINATIVES: [&str; 6] = [
    "afaire.famille",
    "edt.enfants",
    "sorties.famille",
    "rappels.miens",
    "direction.protections",
    "personnels.absences",
];

pub const PROFILS: [(ProfilPortail, &str, &str); 9] = [
    (Famille, "famille", "Parents et responsables"),
    (Eleve, "eleve", "Élèves"),
    (Professeur, "professeur", "Professeurs"),
    (VieScolaire, "vie_scolaire", "Vie scolaire"),
    (Accueil, "accueil", "Accueil"),
    (Secretariat, "secretariat", "Secrétariat"),
    (Direction, "direction", "Direction"),
    (Comptabilite, "comptabilite", "Comptabilité"),
    (Personnel, "personnel", "Autres personnels"),
];

pub fn code_profil(p: ProfilPortail) -> &'static str {
    PROFILS
        .iter()
        .find(|(x, _, _)| *x == p)
        .map_or("personnel", |(_, c, _)| c)
}

pub fn profil_de_code(c: &str) -> Option<ProfilPortail> {
    PROFILS.iter().find(|(_, x, _)| *x == c).map(|(p, _, _)| *p)
}

pub fn libelle_profil(p: ProfilPortail) -> &'static str {
    PROFILS
        .iter()
        .find(|(x, _, _)| *x == p)
        .map_or("Autres personnels", |(_, _, l)| l)
}

/// Tuiles rangeables d'un profil.
pub fn tuiles_du_profil(p: ProfilPortail) -> impl Iterator<Item = &'static TuileConnue> {
    TUILES.iter().filter(move |t| t.profils.contains(&p))
}

pub fn masquable(code: &str) -> bool {
    !ESSENTIELLES.contains(&code)
}

/// Mention d'accessibilité (R-PO32) : « non conforme » tant qu'aucun audit extérieur n'a eu lieu.
pub const MENTION_ACCESSIBILITE: &str = "Accessibilité : non conforme";

// ── Préférences de la personne ───────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TuilePreference {
    pub code: String,
    #[serde(default)]
    pub titre: String,
    #[serde(default)]
    pub epinglee: bool,
    #[serde(default)]
    pub masquee: bool,
    /// Faux : l'écran ne propose pas de la masquer.
    #[serde(default = "vrai")]
    pub masquable: bool,
}

fn vrai() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LangueDto {
    pub code: String,
    pub nom: String,
    /// Écriture de droite à gauche.
    #[serde(default)]
    pub droite_a_gauche: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreferencesPortail {
    pub profil: ProfilPortail,
    /// Toutes les tuiles du profil, dans l'ordre où la personne les verra.
    pub tuiles: Vec<TuilePreference>,
    /// Faux : la personne suit l'ordre de l'établissement.
    pub personnalise: bool,
    pub mode_discret: bool,
    pub langue: String,
    #[serde(default)]
    pub langues: Vec<LangueDto>,
    pub ia_exclue: bool,
    pub mesure_refusee: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnregistrerPreferences {
    /// `None` : ne change pas la disposition. Liste vide : revient à l'ordre de l'établissement.
    #[serde(default)]
    pub tuiles: Option<Vec<TuilePreference>>,
    #[serde(default)]
    pub mode_discret: Option<bool>,
    #[serde(default)]
    pub langue: Option<String>,
    #[serde(default)]
    pub ia_exclue: Option<bool>,
    #[serde(default)]
    pub mesure_refusee: Option<bool>,
}

// ── Réglages de l'établissement ──────────────────────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaccourciPortail {
    pub libelle: String,
    pub chemin: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelePortail {
    pub profil: ProfilPortail,
    /// Tuiles du profil dans l'ordre choisi (codes et titres).
    pub tuiles: Vec<TuilePreference>,
    pub raccourcis: Vec<RaccourciPortail>,
    /// Faux : ordre fourni par ScolIA.
    pub personnalise: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnregistrerModele {
    /// Codes dans l'ordre voulu ; vide : ordre fourni par ScolIA.
    pub ordre: Vec<String>,
    #[serde(default)]
    pub raccourcis: Vec<RaccourciPortail>,
}

pub const MAX_RACCOURCIS: usize = 6;
pub const MAX_LIENS: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LienEtablissement {
    pub libelle: String,
    pub url: String,
    /// Profils qui le voient ; vide : tout le monde.
    #[serde(default)]
    pub profils: Vec<ProfilPortail>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiensEtablissement {
    pub liens: Vec<LienEtablissement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostePartage {
    pub id: Uuid,
    pub libelle: String,
    pub inactivite_minutes: i16,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreerPostePartage {
    pub libelle: String,
    #[serde(default = "dix")]
    pub inactivite_minutes: i16,
}

fn dix() -> i16 {
    10
}

/// Ce que l'accueil dit d'un poste partagé reconnu.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PosteReconnu {
    pub libelle: String,
    pub inactivite_minutes: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalPortail {
    pub le: DateTime<Utc>,
    pub par: String,
    pub resume: String,
}

// ── Plusieurs établissements (P9) ────────────────────────────────────────────────────────────────────────────────────

/// Un établissement où la personne a un compte : aucune donnée métier, aucun compteur (R-PO34).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtablissementDeLaPersonne {
    pub nom: String,
    pub actuel: bool,
    /// Adresse de son espace ; absente si l'établissement n'en a pas encore.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub adresse: Option<String>,
}

// ── Rappels personnels (P11) ─────────────────────────────────────────────────────────────────────────────────────────

pub const RAPPEL_MAX: usize = 140;
pub const RAPPELS_MAX: i64 = 200;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RappelPersonnel {
    pub id: Uuid,
    pub texte: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echeance_le: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eleve_id: Option<Uuid>,
    /// Nom de l'élève lié, tant qu'il est dans la portée de l'auteur.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eleve: Option<String>,
    pub fait: bool,
    pub en_retard: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EcrireRappel {
    pub texte: String,
    #[serde(default)]
    pub echeance_le: Option<NaiveDate>,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    #[serde(default)]
    pub fait: bool,
}

// ── Signalements (P12) ───────────────────────────────────────────────────────────────────────────────────────────────

pub const NATURES_RETOUR: [(&str, &str); 3] = [
    ("probleme", "Un problème"),
    ("idee", "Une idée"),
    ("accessibilite", "Un défaut d'accessibilité"),
];

pub const ETATS_RETOUR: [(&str, &str); 4] = [
    ("recu", "Reçu"),
    ("en_cours", "En cours"),
    ("resolu", "Résolu"),
    ("ecarte", "Sans suite"),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvoyerRetour {
    pub nature: String,
    #[serde(default)]
    pub ecran: String,
    pub texte: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetourDto {
    pub id: Uuid,
    pub nature: String,
    pub ecran: String,
    pub texte: String,
    pub etat: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reponse: Option<String>,
    pub cree_le: DateTime<Utc>,
    /// Rempli seulement pour qui traite les signalements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auteur: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TraiterRetour {
    pub etat: String,
    #[serde(default)]
    pub reponse: Option<String>,
}

/// Écran sans identifiant : segments en lettres et tirets seulement (« edt/semaine »). Rien d'autre n'est gardé.
pub fn ecran_sans_identifiant(chemin: &str) -> String {
    let sans = chemin.split(['?', '#']).next().unwrap_or_default();
    let mut v: Vec<&str> = Vec::new();
    for s in sans
        .trim_start_matches('/')
        .split('/')
        .filter(|s| !s.is_empty())
    {
        if v.is_empty() && s == "web" {
            continue;
        }
        let propre = s.len() <= 30
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.chars().all(|c| c.is_ascii_lowercase() || c == '-');
        if !propre || v.len() == 3 {
            break;
        }
        v.push(s);
    }
    if v.is_empty() {
        "accueil".into()
    } else {
        v.join("/")
    }
}

// ── Mesure d'audience (P13) ──────────────────────────────────────────────────────────────────────────────────────────

/// En dessous, le nombre exact n'est pas affiché : il pourrait désigner quelqu'un.
pub const AUDIENCE_SEUIL: i64 = 5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompterEcran {
    pub ecran: String,
    /// `web` ou `mobile`.
    pub support: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LigneAudience {
    pub libelle: String,
    /// `None` : moins de cinq ouvertures.
    pub nombre: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Audience {
    pub active: bool,
    pub jours: i64,
    pub par_profil: Vec<LigneAudience>,
    pub par_ecran: Vec<LigneAudience>,
    pub par_support: Vec<LigneAudience>,
}

pub fn ligne_audience(libelle: String, n: i64) -> LigneAudience {
    LigneAudience {
        libelle,
        nombre: (n >= AUDIENCE_SEUIL).then_some(n),
    }
}

// ── Résumé du jour (P16) ─────────────────────────────────────────────────────────────────────────────────────────────

/// Une chose à faire et la raison de sa place. Calculé, jamais inventé : chaque étape mène à son écran.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtapeResume {
    pub titre: String,
    pub pourquoi: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lien: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResumePortail {
    pub jour: NaiveDate,
    /// « 3 appels à faire, 2 conversations non lues ».
    pub phrases: Vec<String>,
    pub etapes: Vec<EtapeResume>,
}

/// Texte simple du résumé (assistant, lecture vocale).
pub fn texte_resume(r: &ResumePortail) -> String {
    if r.phrases.is_empty() && r.etapes.is_empty() {
        return "Rien ne vous attend pour le moment.".into();
    }
    let mut s = String::new();
    if !r.phrases.is_empty() {
        s.push_str("Aujourd'hui : ");
        s.push_str(&r.phrases.join(", "));
        s.push('.');
    }
    for (i, e) in r.etapes.iter().enumerate() {
        s.push_str(&format!("\n{}. {} ({}).", i + 1, e.titre, e.pourquoi));
    }
    s.trim_start().to_string()
}

/// Ce que l'écran doit savoir de la session, quelle que soit la page ouverte.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPortail {
    pub langue: String,
    pub droite_a_gauche: bool,
    /// Poste partagé reconnu : l'écran se ferme après quelques minutes sans geste.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poste: Option<PosteReconnu>,
    /// Faux : l'établissement ou la personne a refusé la mesure, rien n'est envoyé.
    pub mesure: bool,
    /// Modules fermés, régimes à afficher, contrat suspendu (socle 28).
    #[serde(default)]
    pub modules: crate::mise_en_service::EtatModules,
    /// L'ENT n'est pas encore ouvert à cette personne : seule cette information s'affiche.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub porte_fermee: Option<PorteFermee>,
    /// Incident en cours ou maintenance proche.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<crate::etat_service::BandeauService>,
    /// Alerte en cours dans l'établissement : la consigne, montrée sur tous les écrans.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alerte: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PorteFermee {
    pub message: String,
    pub prevue_le: Option<chrono::NaiveDate>,
}

/// Ce que l'établissement règle pour tous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagePortailEtab {
    /// Compter les ouvertures d'écran, sans reconnaître personne.
    pub mesure_active: bool,
    /// Montrer la consigne officielle aux familles pendant une alerte réelle.
    pub alerte_familles: bool,
}

impl Default for ReglagePortailEtab {
    fn default() -> Self {
        Self {
            mesure_active: true,
            alerte_familles: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnSecurite {
    /// Élèves de ma séance qui ne sont pas avec moi.
    #[serde(default)]
    pub manquants: Vec<Uuid>,
    /// Élèves signalés manquants que j'ai retrouvés. Sans cette confirmation, ils restent cherchés.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retrouves: Vec<uuid::Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnSecuriteFait {
    pub en_securite: i64,
    pub manquants: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhraseTraduite {
    pub fr: String,
    pub traduction: String,
}

/// Dictionnaire de l'interface, pour l'appli.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionnaireLangue {
    pub langue: String,
    pub droite_a_gauche: bool,
    pub phrases: Vec<PhraseTraduite>,
}

// ── Composition (pure) ───────────────────────────────────────────────────────────────────────────────────────────────

/// Range les tuiles : celles du mode du moment d'abord, puis les épinglées, puis l'ordre de la personne, puis celui de
/// l'établissement, puis l'ordre d'origine. Une tuile essentielle n'est jamais retirée.
pub fn composer(
    tuiles: Vec<TuilePortail>,
    modele: &[String],
    choix: &[TuilePreference],
) -> Vec<TuilePortail> {
    let connue = |c: &str| TUILES.iter().any(|t| t.code == c);
    let rang = |c: &str| -> (u8, usize) {
        if !connue(c) {
            return (0, 0);
        }
        if let Some(i) = choix.iter().position(|p| p.code == c) {
            return (if choix[i].epinglee { 1 } else { 2 }, i);
        }
        // Une tuile apparue depuis le réglage de la personne se range après, selon l'établissement.
        match modele.iter().position(|m| m == c) {
            Some(i) => (3, i),
            None => (4, 0),
        }
    };
    let mut v: Vec<TuilePortail> = tuiles
        .into_iter()
        .filter(|t| !masquable(&t.code) || !choix.iter().any(|p| p.code == t.code && p.masquee))
        .collect();
    v.sort_by_key(|t| rang(&t.code));
    v
}

/// Liste de réglage d'un profil : ce que la personne a choisi, puis l'ordre de l'établissement, puis le reste.
pub fn liste_reglable(
    profil: ProfilPortail,
    modele: &[String],
    choix: &[TuilePreference],
) -> Vec<TuilePreference> {
    let mut v: Vec<TuilePreference> = tuiles_du_profil(profil)
        .map(|t| {
            let c = choix.iter().find(|p| p.code == t.code);
            TuilePreference {
                code: t.code.into(),
                titre: t.titre.into(),
                epinglee: c.is_some_and(|c| c.epinglee),
                masquee: masquable(t.code) && c.is_some_and(|c| c.masquee),
                masquable: masquable(t.code),
            }
        })
        .collect();
    v.sort_by_key(|t| {
        if let Some(i) = choix.iter().position(|p| p.code == t.code) {
            (u8::from(!t.epinglee), i)
        } else if let Some(i) = modele.iter().position(|m| *m == t.code) {
            (2, i)
        } else {
            (3, 0)
        }
    });
    v
}

/// Mode discret (§14.5) : garde les nombres, l'heure et la salle ; retire les lignes qui peuvent nommer quelqu'un.
pub fn rendre_discret(page: &mut PortailAujourdhui) {
    page.prenom = None;
    for t in &mut page.tuiles {
        if NOMINATIVES.contains(&t.code.as_str()) && t.etat == EtatTuile::Ok {
            t.lignes.clear();
            if t.nombre.is_none() {
                t.principal = Some("Détail masqué.".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::portail::LignePortail;

    fn t(code: &str) -> TuilePortail {
        TuilePortail::nouvelle(code, code, 4)
    }
    fn p(code: &str, epinglee: bool, masquee: bool) -> TuilePreference {
        TuilePreference {
            code: code.into(),
            titre: String::new(),
            epinglee,
            masquee,
            masquable: true,
        }
    }
    fn codes(v: &[TuilePortail]) -> Vec<&str> {
        v.iter().map(|t| t.code.as_str()).collect()
    }

    #[test]
    fn sans_reglage_l_ordre_d_origine_ne_bouge_pas() {
        let v = vec![t("afaire.famille"), t("edt.enfants"), t("annonces.une")];
        assert_eq!(codes(&composer(v.clone(), &[], &[])), codes(&v));
    }

    #[test]
    fn le_mode_reste_en_tete_puis_l_epinglee_puis_l_ordre() {
        let v = vec![
            t("journee.modifiee"),
            t("afaire.famille"),
            t("edt.enfants"),
            t("messagerie.non_lus"),
            t("annonces.une"),
        ];
        let modele = vec!["annonces.une".to_string(), "edt.enfants".to_string()];
        let choix = [
            p("edt.enfants", false, false),
            p("messagerie.non_lus", true, false),
        ];
        assert_eq!(
            codes(&composer(v, &modele, &choix)),
            [
                "journee.modifiee",
                "messagerie.non_lus",
                "edt.enfants",
                "annonces.une",
                "afaire.famille"
            ]
        );
    }

    #[test]
    fn une_tuile_essentielle_ne_se_masque_jamais() {
        let v = vec![t("afaire.famille"), t("annonces.une")];
        let choix = [
            p("afaire.famille", false, true),
            p("annonces.une", false, true),
        ];
        assert_eq!(codes(&composer(v, &[], &choix)), ["afaire.famille"]);
        let l = liste_reglable(Famille, &[], &choix);
        assert!(
            !l.iter()
                .find(|x| x.code == "afaire.famille")
                .unwrap()
                .masquee
        );
        assert!(l.iter().find(|x| x.code == "annonces.une").unwrap().masquee);
    }

    #[test]
    fn chaque_profil_a_des_tuiles_et_les_codes_sont_uniques() {
        for (p, c, _) in PROFILS {
            assert!(tuiles_du_profil(p).count() >= 3, "{c}");
            assert_eq!(profil_de_code(c), Some(p));
            assert_eq!(code_profil(p), c);
        }
        let mut v: Vec<_> = TUILES.iter().map(|t| t.code).collect();
        v.sort_unstable();
        v.dedup();
        assert_eq!(v.len(), TUILES.len());
    }

    #[test]
    fn le_mode_discret_garde_le_nombre_et_retire_les_noms() {
        let mut a = t("edt.enfants");
        a.etat = EtatTuile::Ok;
        a.lignes.push(LignePortail::simple("08:00 Maths (Léa)"));
        let mut b = t("afaire.famille");
        b.etat = EtatTuile::Ok;
        b.nombre = Some(2);
        b.principal = Some("2 choses à faire".into());
        b.lignes.push(LignePortail::simple("Léa"));
        let mut page = PortailAujourdhui::vide(
            Famille,
            NaiveDate::from_ymd_opt(2026, 11, 12).unwrap(),
            vec![a, b],
        );
        rendre_discret(&mut page);
        assert!(!serde_json::to_string(&page).unwrap().contains("Léa"));
        assert_eq!(
            page.tuiles[1].principal.as_deref(),
            Some("2 choses à faire")
        );
    }

    #[test]
    fn un_ecran_ne_garde_jamais_un_identifiant() {
        assert_eq!(
            ecran_sans_identifiant("/web/edt/semaine?jour=2026-11-12"),
            "edt/semaine"
        );
        assert_eq!(
            ecran_sans_identifiant("/web/eleves/3f0c5a52-0000-4000-8000-000000000001/notes"),
            "eleves"
        );
        assert_eq!(ecran_sans_identifiant("/web"), "accueil");
        assert_eq!(ecran_sans_identifiant("/web/Léa"), "accueil");
    }

    #[test]
    fn les_petits_nombres_ne_sont_pas_montres() {
        assert_eq!(ligne_audience("x".into(), 4).nombre, None);
        assert_eq!(ligne_audience("x".into(), 5).nombre, Some(5));
    }
}
