//! Logique d'écran pure de la discipline (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : qui peut déclarer ou traiter, les suites admises, les transitions d'état et la
//! protection des témoins sont décidés par le serveur (`ent-discipline`). L'écran dit les faits en clair, prépare les
//! corps à envoyer et refuse seulement ce que le serveur refuserait de toute façon (champ vide, texte trop long), pour
//! éviter un aller-retour. Les listes ci-dessous reprennent les codes fermés du serveur (`ent-discipline::vocab`) :
//! un code inconnu y est un 422, jamais une valeur par défaut.

use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
use ent_web_api::discipline_types::{
    DeclarationIncidentBody, LigneFileDto, PersonneDeclareeBody, SuiteBody,
};
use uuid::Uuid;

use crate::noyau::temps::paris_vers_utc;

/// Bornes du serveur (`ent-discipline::regles::limites`), reprises pour prévenir avant l'envoi.
pub const FAITS_MAX: usize = 8000;
pub const MESURES_MAX: usize = 2000;
pub const LIEU_TEXTE_MAX: usize = 120;
pub const EXTERNE_MAX: usize = 80;
pub const MOTIF_MAX: usize = 1000;
pub const TEXTE_FAMILLE_MAX: usize = 4000;
pub const RAPPORT_MAX: usize = 8000;
pub const PERSONNES_MAX: usize = 40;
pub const CATEGORIES_MAX: usize = 6;

pub const LIEUX: [(&str, &str); 11] = [
    ("salle", "Salle de cours"),
    ("cour", "Cour"),
    ("couloir", "Couloir"),
    ("cantine", "Restauration"),
    ("internat", "Internat"),
    ("sortie", "Sortie ou voyage"),
    ("transport", "Transport"),
    ("abords", "Abords de l'établissement"),
    ("en_ligne", "En ligne"),
    ("stage", "Stage"),
    ("autre", "Autre lieu"),
];

pub const PRECISIONS: [(&str, &str); 4] = [
    ("minute", "À la minute"),
    ("heure", "À l'heure près"),
    ("demi_journee", "Dans la demi-journée"),
    ("jour", "Dans la journée"),
];

pub const GRAVITES: [(&str, &str); 3] = [
    ("ordinaire", "Ordinaire"),
    ("importante", "Importante"),
    (
        "immediate",
        "Immédiate (la direction est prévenue tout de suite)",
    ),
];

pub const ROLES: [(&str, &str); 5] = [
    ("auteur_presume", "Auteur présumé"),
    ("victime", "Victime"),
    ("temoin", "Témoin"),
    ("signalant", "Signalant"),
    ("implique", "Impliqué (pas encore qualifié)"),
];

pub const NATURES_SUITE: [(&str, &str); 10] = [
    ("aucune", "Aucune suite"),
    ("observation", "Observation"),
    ("entretien", "Entretien"),
    ("mesure", "Mesure éducative"),
    ("punition", "Punition"),
    ("commission", "Commission éducative"),
    ("demande_procedure", "Demande de procédure à la direction"),
    ("procedure", "Procédure disciplinaire"),
    ("protection", "Mesure de protection"),
    ("transmission", "Transmission"),
];

pub const NATURES_PIECE_LIBELLES: [(&str, &str); 5] = [
    ("rapport", "Rapport"),
    ("temoignage", "Témoignage"),
    ("capture", "Capture d'écran"),
    ("photo", "Photo"),
    ("autre", "Autre pièce"),
];

fn libelle_de(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_lieu(code: &str) -> String {
    libelle_de(&LIEUX, code)
}

pub fn libelle_precision(code: &str) -> String {
    libelle_de(&PRECISIONS, code)
}

pub fn libelle_role(code: &str) -> String {
    libelle_de(&ROLES, code)
}

pub fn libelle_suite(code: &str) -> String {
    libelle_de(&NATURES_SUITE, code)
}

pub fn libelle_piece(code: &str) -> String {
    libelle_de(&NATURES_PIECE_LIBELLES, code)
}

pub fn libelle_gravite(code: &str) -> &'static str {
    match code {
        "ordinaire" => "Ordinaire",
        "importante" => "Importante",
        "immediate" => "Immédiate",
        _ => "Gravité inconnue",
    }
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "declare" => "À prendre en charge",
        "pris_en_charge" => "Pris en charge",
        "clos" => "Clos",
        "classe_sans_suite" => "Classé sans suite",
        "fusionne" => "Rattaché à un autre incident",
        _ => "État inconnu",
    }
}

/// L'incident attend encore un traitement (affichage des actions ; le serveur revérifie chaque transition).
pub fn est_ouvert(etat: &str) -> bool {
    matches!(etat, "declare" | "pris_en_charge")
}

/// Suites proposées pour un rôle. **Aide à la saisie** : reflet de `NatureSuite::admise_pour` (victime : jamais de
/// punition ; témoin et signalant : aucune, entretien ou protection) ; le serveur reste juge et refuse le reste.
pub fn suites_proposees(role: &str) -> Vec<(&'static str, &'static str)> {
    let admises: &[&str] = match role {
        "victime" => &[
            "aucune",
            "entretien",
            "mesure",
            "protection",
            "transmission",
        ],
        "temoin" | "signalant" => &["aucune", "entretien", "protection"],
        // Auteur présumé ou impliqué : tout sauf la protection.
        _ => &[
            "aucune",
            "observation",
            "entretien",
            "mesure",
            "punition",
            "commission",
            "demande_procedure",
            "procedure",
            "transmission",
        ],
    };
    NATURES_SUITE
        .iter()
        .filter(|(c, _)| admises.contains(c))
        .copied()
        .collect()
}

/// Un rôle attend une décision de suite (le témoin et le signalant n'en ont pas par défaut).
pub fn attend_une_suite(role: &str) -> bool {
    matches!(role, "auteur_presume" | "victime" | "implique")
}

pub fn ton_gravite(code: &str) -> &'static str {
    match code {
        "immediate" => "mal",
        "importante" => "avertissement",
        _ => "neutre",
    }
}

// ── Déclaration ─────────────────────────────────────────────────────────────────────────────────────────────────

/// Cible d'une personne citée dans le formulaire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CiblePersonne {
    Eleve(Uuid, String),
    Externe(String),
}

/// Une ligne de la liste « Personnes concernées ».
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonneSaisie {
    pub cle: u32,
    pub cible: CiblePersonne,
    pub role: String,
    /// Témoin que sa famille ne doit pas voir citer (le motif est obligatoire côté serveur).
    pub anonymat_motif: String,
}

impl PersonneSaisie {
    pub fn designation(&self) -> String {
        match &self.cible {
            CiblePersonne::Eleve(_, l) => l.clone(),
            CiblePersonne::Externe(t) => format!("{t} (personne extérieure)"),
        }
    }
}

/// Ajoute une personne ; refuse un élève déjà cité avec le même rôle (le serveur refuse aussi le doublon).
pub fn ajouter_personne(
    liste: &mut Vec<PersonneSaisie>,
    cle: u32,
    cible: CiblePersonne,
    role: &str,
) -> Result<(), &'static str> {
    if liste.len() >= PERSONNES_MAX {
        return Err(
            "Une déclaration cite 40 personnes au plus ; faites-en une seconde pour les autres.",
        );
    }
    if let CiblePersonne::Externe(t) = &cible {
        let n = t.trim().chars().count();
        if n == 0 {
            return Err("Décrivez la personne extérieure (par exemple « un parent d'élève »).");
        }
        if n > EXTERNE_MAX {
            return Err(
                "La description de la personne extérieure est trop longue (80 caractères).",
            );
        }
    }
    if liste.iter().any(|p| p.cible == cible && p.role == role) {
        return Err("Cette personne est déjà citée avec ce rôle.");
    }
    liste.push(PersonneSaisie {
        cle,
        cible,
        role: role.to_string(),
        anonymat_motif: String::new(),
    });
    Ok(())
}

/// Date et heure locales (heure de Paris) → instant UTC ; la date est obligatoire, l'heure par défaut est midi
/// (un fait rapporté le lendemain n'a souvent qu'une demi-journée). Le jour même avant midi, le fait est placé à
/// l'heure courante : midi serait dans le futur et le serveur refuserait la déclaration.
pub fn instant_du_fait(date: &str, heure: &str) -> Result<DateTime<Utc>, &'static str> {
    instant_du_fait_a(date, heure, Utc::now())
}

fn instant_du_fait_a(
    date: &str,
    heure: &str,
    maintenant: DateTime<Utc>,
) -> Result<DateTime<Utc>, &'static str> {
    let date = date.trim();
    if date.is_empty() {
        return Err("Indiquez le jour où cela s'est passé.");
    }
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d").map_err(|_| "Date illisible.")?;
    let a = |h, m| {
        paris_vers_utc(NaiveDateTime::new(
            d,
            NaiveTime::from_hms_opt(h, m, 0).expect("heure"),
        ))
    };
    match heure.trim() {
        "" => {
            let midi = a(12, 0);
            // Une minute de marge pour une horloge d'appareil en avance.
            let avant = maintenant - chrono::Duration::minutes(1);
            Ok(if midi > avant && maintenant >= a(0, 0) {
                avant.max(a(0, 0))
            } else {
                midi
            })
        }
        t => {
            let h =
                NaiveTime::parse_from_str(t, "%H:%M").map_err(|_| "Heure illisible (HH:MM).")?;
            Ok(paris_vers_utc(NaiveDateTime::new(d, h)))
        }
    }
}

fn vide_si_blanc(s: &str) -> Option<String> {
    Some(s.trim().to_string()).filter(|t| !t.is_empty())
}

/// État du formulaire de déclaration, tel que l'écran le tient.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieDeclaration {
    pub date: String,
    pub heure: String,
    pub precision: String,
    pub lieu_type: String,
    pub lieu_texte: String,
    pub faits: String,
    pub mesures: String,
    pub gravite: String,
    pub categories: Vec<Uuid>,
    pub personnes: Vec<PersonneSaisie>,
}

/// Contrôle local puis corps de la déclaration. Les messages sont ceux que l'on dirait à voix haute.
pub fn corps_declaration(s: &SaisieDeclaration) -> Result<DeclarationIncidentBody, String> {
    let survenu_le = instant_du_fait(&s.date, &s.heure).map_err(String::from)?;
    if s.faits.trim().is_empty() {
        return Err(
            "Décrivez les faits : ce que vous avez vu ou entendu, sans interprétation.".into(),
        );
    }
    if s.faits.chars().count() > FAITS_MAX {
        return Err("Le récit des faits est trop long (8 000 caractères au plus).".into());
    }
    if s.mesures.chars().count() > MESURES_MAX {
        return Err("Les mesures immédiates sont trop longues (2 000 caractères au plus).".into());
    }
    if s.lieu_texte.chars().count() > LIEU_TEXTE_MAX {
        return Err("La précision du lieu est trop longue (120 caractères au plus).".into());
    }
    if s.categories.len() > CATEGORIES_MAX {
        return Err("Six catégories au plus.".into());
    }
    if !s
        .personnes
        .iter()
        .any(|p| matches!(p.cible, CiblePersonne::Eleve(..)))
    {
        return Err("Citez au moins un élève concerné.".into());
    }
    let mut personnes = Vec::with_capacity(s.personnes.len());
    for p in &s.personnes {
        let motif = vide_si_blanc(&p.anonymat_motif);
        if motif.is_some() && p.role != "temoin" {
            return Err("Seul un témoin peut rester anonyme pour les familles.".into());
        }
        personnes.push(PersonneDeclareeBody {
            eleve_id: match &p.cible {
                CiblePersonne::Eleve(id, _) => Some(*id),
                CiblePersonne::Externe(_) => None,
            },
            personne_id: None,
            externe: match &p.cible {
                CiblePersonne::Externe(t) => Some(t.trim().to_string()),
                CiblePersonne::Eleve(..) => None,
            },
            role: p.role.clone(),
            anonymat_motif: motif,
        });
    }
    Ok(DeclarationIncidentBody {
        survenu_le,
        precision: if s.precision.is_empty() {
            "heure".into()
        } else {
            s.precision.clone()
        },
        lieu_type: if s.lieu_type.is_empty() {
            "autre".into()
        } else {
            s.lieu_type.clone()
        },
        lieu_texte: vide_si_blanc(&s.lieu_texte),
        faits_internes: s.faits.trim().to_string(),
        mesures_immediates: vide_si_blanc(&s.mesures),
        gravite: if s.gravite.is_empty() {
            "ordinaire".into()
        } else {
            s.gravite.clone()
        },
        categories: s.categories.clone(),
        personnes,
    })
}

/// Reste de caractères avant la limite (négatif au-delà) : compteur sous un champ.
pub fn reste(texte: &str, max: usize) -> i64 {
    max as i64 - texte.chars().count() as i64
}

// ── File de traitement ──────────────────────────────────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FiltreFile {
    /// Incidents encore ouverts.
    ATraiter,
    /// Au moins un élève sans suite décidée.
    SansSuite,
    /// Gravité importante ou immédiate.
    Graves,
    /// Un engagement de procédure est obligatoire (catégorie légale).
    EngagementObligatoire,
    Tous,
}

impl FiltreFile {
    pub const TOUS: [FiltreFile; 5] = [
        FiltreFile::ATraiter,
        FiltreFile::SansSuite,
        FiltreFile::Graves,
        FiltreFile::EngagementObligatoire,
        FiltreFile::Tous,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Self::ATraiter => "a_traiter",
            Self::SansSuite => "sans_suite",
            Self::Graves => "graves",
            Self::EngagementObligatoire => "engagement",
            Self::Tous => "tous",
        }
    }

    pub fn libelle(self) -> &'static str {
        match self {
            Self::ATraiter => "À traiter",
            Self::SansSuite => "Élèves sans suite",
            Self::Graves => "Graves",
            Self::EngagementObligatoire => "Procédure obligatoire",
            Self::Tous => "Tous",
        }
    }

    pub fn depuis_code(code: &str) -> Self {
        Self::TOUS
            .into_iter()
            .find(|f| f.code() == code)
            .unwrap_or(Self::ATraiter)
    }

    pub fn retient(self, l: &LigneFileDto) -> bool {
        match self {
            Self::ATraiter => est_ouvert(&l.etat),
            Self::SansSuite => est_ouvert(&l.etat) && l.eleves_sans_suite > 0,
            Self::Graves => {
                est_ouvert(&l.etat) && matches!(l.gravite.as_str(), "importante" | "immediate")
            }
            Self::EngagementObligatoire => est_ouvert(&l.etat) && l.engagement_obligatoire,
            Self::Tous => true,
        }
    }
}

fn rang_gravite(g: &str) -> u8 {
    match g {
        "immediate" => 0,
        "importante" => 1,
        _ => 2,
    }
}

/// Filtre puis trie : ouverts d'abord, les plus graves, puis le plus ancien (celui qui attend depuis le plus
/// longtemps) ; les incidents clos ensuite, le plus récent d'abord.
pub fn file_affichee(lignes: &[LigneFileDto], filtre: FiltreFile) -> Vec<LigneFileDto> {
    let mut v: Vec<LigneFileDto> = lignes
        .iter()
        .filter(|l| filtre.retient(l))
        .cloned()
        .collect();
    v.sort_by(|a, b| {
        let (oa, ob) = (est_ouvert(&a.etat), est_ouvert(&b.etat));
        ob.cmp(&oa).then_with(|| {
            if oa {
                rang_gravite(&a.gravite)
                    .cmp(&rang_gravite(&b.gravite))
                    .then(a.survenu_le.cmp(&b.survenu_le))
            } else {
                b.survenu_le.cmp(&a.survenu_le)
            }
        })
    });
    v
}

/// Nombres affichés en tête de file : (à prendre en charge, élèves sans suite, graves ouverts).
pub fn compteurs(lignes: &[LigneFileDto]) -> (usize, i64, usize) {
    let a_prendre = lignes.iter().filter(|l| l.etat == "declare").count();
    let sans_suite = lignes
        .iter()
        .filter(|l| est_ouvert(&l.etat))
        .map(|l| l.eleves_sans_suite)
        .sum();
    let graves = lignes
        .iter()
        .filter(|l| FiltreFile::Graves.retient(l))
        .count();
    (a_prendre, sans_suite, graves)
}

// ── Fiche ───────────────────────────────────────────────────────────────────────────────────────────────────────

/// Contrôle local d'une décision de suite ; le motif est facultatif mais borné.
pub fn corps_suite(nature: &str, motif: &str) -> Result<SuiteBody, &'static str> {
    if nature.is_empty() {
        return Err("Choisissez la suite.");
    }
    if motif.chars().count() > MOTIF_MAX {
        return Err("Le motif est trop long (1 000 caractères au plus).");
    }
    Ok(SuiteBody {
        nature: nature.to_string(),
        motif: vide_si_blanc(motif),
    })
}

/// Texte destiné aux familles : non vide et borné ; le contrôle du contenu (nom d'élève, santé) est au serveur.
pub fn texte_famille_recevable(texte: &str) -> Result<(), &'static str> {
    let n = texte.trim().chars().count();
    if n == 0 {
        Err("Écrivez le texte que les familles verront.")
    } else if n > TEXTE_FAMILLE_MAX {
        Err("Le texte est trop long (4 000 caractères au plus).")
    } else {
        Ok(())
    }
}

pub fn rapport_recevable(texte: &str) -> Result<(), &'static str> {
    let n = texte.trim().chars().count();
    if n == 0 {
        Err("Écrivez votre rapport.")
    } else if n > RAPPORT_MAX {
        Err("Le rapport est trop long (8 000 caractères au plus).")
    } else {
        Ok(())
    }
}

pub fn motif_classement_recevable(motif: &str) -> Result<(), &'static str> {
    if motif.trim().is_empty() {
        Err("Dites pourquoi l'incident est classé sans suite.")
    } else if motif.chars().count() > MOTIF_MAX {
        Err("Le motif est trop long (1 000 caractères au plus).")
    } else {
        Ok(())
    }
}

/// Phrase lue pour un avertissement du contrôle de contenu (non bloquant à la déclaration).
pub fn libelle_alerte_contenu(code: &str) -> &'static str {
    match code {
        "nom_eleve" => "Le texte cite un nom d'élève : normal dans le récit interne, à éviter dans ce qui part aux familles.",
        "sante" => "Le texte semble évoquer la santé d'un élève : ne le dites que si c'est utile au traitement.",
        "insulte" => "Le texte contient des termes injurieux : rapportez-les entre guillemets plutôt que de les reprendre à votre compte.",
        _ => "Le texte appelle une relecture.",
    }
}

/// Phrase du retour au déclarant sur la suite donnée (en un mot, sans nom ni nombre d'élèves).
pub fn phrase_suites(suites: &[String]) -> String {
    if suites.is_empty() {
        "Aucune suite communiquée pour l'instant.".to_string()
    } else {
        format!("Suite donnée : {}.", suites.join(", "))
    }
}

pub fn lien_fiche(id: Uuid) -> String {
    format!("/web/discipline/incidents/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn ligne(etat: &str, gravite: &str, jour: u32, sans_suite: i64) -> LigneFileDto {
        LigneFileDto {
            id: Uuid::from_u128(jour as u128),
            numero: format!("INC-{jour}"),
            survenu_le: Utc.with_ymd_and_hms(2026, 11, jour, 10, 0, 0).unwrap(),
            lieu_type: "cour".into(),
            gravite: gravite.into(),
            etat: etat.into(),
            fait_constate: false,
            pris_en_charge_par: None,
            eleves: 2,
            eleves_sans_suite: sans_suite,
            rapports_attendus: 0,
            engagement_obligatoire: false,
        }
    }

    fn eleve(n: u128) -> CiblePersonne {
        CiblePersonne::Eleve(Uuid::from_u128(n), format!("Élève {n}"))
    }

    fn saisie_valide() -> SaisieDeclaration {
        let mut s = SaisieDeclaration {
            date: "2026-11-20".into(),
            heure: "10:15".into(),
            faits: "Bousculade dans le couloir du bâtiment B.".into(),
            ..Default::default()
        };
        ajouter_personne(&mut s.personnes, 1, eleve(1), "auteur_presume").unwrap();
        s
    }

    #[test]
    fn la_declaration_valide_prend_les_valeurs_par_defaut_du_serveur() {
        let b = corps_declaration(&saisie_valide()).unwrap();
        assert_eq!(b.precision, "heure");
        assert_eq!(b.lieu_type, "autre");
        assert_eq!(b.gravite, "ordinaire");
        assert_eq!(b.personnes.len(), 1);
        assert_eq!(b.personnes[0].eleve_id, Some(Uuid::from_u128(1)));
        assert_eq!(b.lieu_texte, None);
    }

    #[test]
    fn l_heure_de_paris_est_convertie_en_utc() {
        // 10 h 15 à Paris en novembre (UTC+1) : 9 h 15 UTC.
        let b = corps_declaration(&saisie_valide()).unwrap();
        assert_eq!(
            b.survenu_le,
            Utc.with_ymd_and_hms(2026, 11, 20, 9, 15, 0).unwrap()
        );
    }

    #[test]
    fn sans_heure_le_fait_est_place_a_midi() {
        let plus_tard = Utc.with_ymd_and_hms(2026, 11, 21, 8, 0, 0).unwrap();
        let t = instant_du_fait_a("2026-11-20", "", plus_tard).unwrap();
        assert_eq!(t, Utc.with_ymd_and_hms(2026, 11, 20, 11, 0, 0).unwrap());
    }

    #[test]
    fn sans_heure_le_matin_meme_le_fait_n_est_pas_dans_le_futur() {
        let matin = Utc.with_ymd_and_hms(2026, 11, 20, 7, 30, 0).unwrap();
        let t = instant_du_fait_a("2026-11-20", "", matin).unwrap();
        assert_eq!(t, Utc.with_ymd_and_hms(2026, 11, 20, 7, 29, 0).unwrap());
    }

    #[test]
    fn date_obligatoire_et_lisible() {
        assert!(instant_du_fait("", "10:00").is_err());
        assert_eq!(instant_du_fait("20/11/2026", ""), Err("Date illisible."));
        assert_eq!(
            instant_du_fait("2026-11-20", "25h"),
            Err("Heure illisible (HH:MM).")
        );
    }

    #[test]
    fn les_faits_et_un_eleve_sont_obligatoires() {
        let mut s = saisie_valide();
        s.faits = "   ".into();
        assert!(corps_declaration(&s).unwrap_err().contains("faits"));
        let mut s = saisie_valide();
        s.personnes.clear();
        assert!(corps_declaration(&s).unwrap_err().contains("élève"));
        // Une personne extérieure seule ne suffit pas.
        let mut s = saisie_valide();
        s.personnes.clear();
        ajouter_personne(
            &mut s.personnes,
            2,
            CiblePersonne::Externe("un parent".into()),
            "implique",
        )
        .unwrap();
        assert!(corps_declaration(&s).is_err());
    }

    #[test]
    fn les_bornes_du_serveur_sont_prevenues() {
        let mut s = saisie_valide();
        s.faits = "a".repeat(FAITS_MAX + 1);
        assert!(corps_declaration(&s).is_err());
        let mut s = saisie_valide();
        s.categories = (0..7).map(Uuid::from_u128).collect();
        assert!(corps_declaration(&s).is_err());
        assert_eq!(reste("abc", 10), 7);
        assert_eq!(reste("abcd", 3), -1);
    }

    #[test]
    fn le_doublon_et_le_trop_plein_sont_refuses() {
        let mut l = Vec::new();
        ajouter_personne(&mut l, 1, eleve(1), "victime").unwrap();
        assert!(ajouter_personne(&mut l, 2, eleve(1), "victime").is_err());
        // Même élève avec un autre rôle : permis (le serveur tranche).
        assert!(ajouter_personne(&mut l, 3, eleve(1), "temoin").is_ok());
        for i in 10..(10 + PERSONNES_MAX as u32) {
            let _ = ajouter_personne(&mut l, i, eleve(i as u128 + 100), "temoin");
        }
        assert_eq!(l.len(), PERSONNES_MAX);
        assert!(ajouter_personne(&mut l, 99, eleve(9999), "temoin").is_err());
    }

    #[test]
    fn la_personne_exterieure_doit_etre_decrite() {
        let mut l = Vec::new();
        assert!(
            ajouter_personne(&mut l, 1, CiblePersonne::Externe("  ".into()), "implique").is_err()
        );
        assert!(ajouter_personne(
            &mut l,
            1,
            CiblePersonne::Externe("x".repeat(81)),
            "implique"
        )
        .is_err());
        ajouter_personne(
            &mut l,
            1,
            CiblePersonne::Externe(" un parent ".into()),
            "implique",
        )
        .unwrap();
        assert_eq!(l[0].designation(), " un parent  (personne extérieure)");
    }

    #[test]
    fn l_anonymat_ne_concerne_que_le_temoin() {
        let mut s = saisie_valide();
        ajouter_personne(&mut s.personnes, 2, eleve(2), "temoin").unwrap();
        s.personnes[1].anonymat_motif = "  craint des représailles ".into();
        let b = corps_declaration(&s).unwrap();
        assert_eq!(
            b.personnes[1].anonymat_motif.as_deref(),
            Some("craint des représailles")
        );
        s.personnes[0].anonymat_motif = "motif".into();
        assert!(corps_declaration(&s).unwrap_err().contains("témoin"));
    }

    #[test]
    fn la_victime_ne_recoit_jamais_de_punition() {
        let v: Vec<&str> = suites_proposees("victime")
            .iter()
            .map(|(c, _)| *c)
            .collect();
        assert!(!v.contains(&"punition") && v.contains(&"protection"));
        let a: Vec<&str> = suites_proposees("auteur_presume")
            .iter()
            .map(|(c, _)| *c)
            .collect();
        assert!(a.contains(&"punition") && !a.contains(&"protection"));
        let t: Vec<&str> = suites_proposees("temoin").iter().map(|(c, _)| *c).collect();
        assert_eq!(t, vec!["aucune", "entretien", "protection"]);
        assert!(attend_une_suite("implique") && !attend_une_suite("temoin"));
    }

    #[test]
    fn les_listes_ont_des_codes_uniques_et_des_libelles() {
        for liste in [
            &LIEUX[..],
            &PRECISIONS[..],
            &GRAVITES[..],
            &ROLES[..],
            &NATURES_SUITE[..],
        ] {
            let mut codes: Vec<&str> = liste.iter().map(|(c, _)| *c).collect();
            codes.sort_unstable();
            codes.dedup();
            assert_eq!(codes.len(), liste.len());
            assert!(liste.iter().all(|(_, l)| !l.is_empty()));
        }
        assert_eq!(libelle_role("victime"), "Victime");
        assert_eq!(libelle_role("inconnu"), "inconnu");
    }

    #[test]
    fn la_file_met_les_graves_puis_les_plus_anciens_en_tete() {
        let l = vec![
            ligne("declare", "ordinaire", 3, 1),
            ligne("pris_en_charge", "immediate", 9, 0),
            ligne("declare", "ordinaire", 1, 0),
            ligne("clos", "immediate", 20, 0),
            ligne("declare", "importante", 7, 2),
            ligne("classe_sans_suite", "ordinaire", 25, 0),
        ];
        let v = file_affichee(&l, FiltreFile::Tous);
        let n: Vec<&str> = v.iter().map(|l| l.numero.as_str()).collect();
        assert_eq!(n, ["INC-9", "INC-7", "INC-1", "INC-3", "INC-25", "INC-20"]);
    }

    #[test]
    fn les_filtres_de_la_file() {
        let l = vec![
            ligne("declare", "ordinaire", 3, 1),
            ligne("pris_en_charge", "immediate", 9, 0),
            ligne("clos", "importante", 20, 3),
        ];
        assert_eq!(file_affichee(&l, FiltreFile::ATraiter).len(), 2);
        assert_eq!(file_affichee(&l, FiltreFile::SansSuite).len(), 1);
        assert_eq!(file_affichee(&l, FiltreFile::Graves).len(), 1);
        assert_eq!(
            file_affichee(&l, FiltreFile::EngagementObligatoire).len(),
            0
        );
        assert_eq!(file_affichee(&l, FiltreFile::Tous).len(), 3);
        assert_eq!(FiltreFile::depuis_code("graves"), FiltreFile::Graves);
        assert_eq!(
            FiltreFile::depuis_code("n'importe quoi"),
            FiltreFile::ATraiter
        );
        assert_eq!(compteurs(&l), (1, 1, 1));
    }

    #[test]
    fn les_controles_de_texte() {
        assert!(corps_suite("", "").is_err());
        assert_eq!(corps_suite("entretien", "  ").unwrap().motif, None);
        assert!(corps_suite("entretien", &"m".repeat(MOTIF_MAX + 1)).is_err());
        assert!(texte_famille_recevable("  ").is_err());
        assert!(texte_famille_recevable(&"t".repeat(TEXTE_FAMILLE_MAX + 1)).is_err());
        assert!(texte_famille_recevable("Une altercation a eu lieu.").is_ok());
        assert!(rapport_recevable("").is_err());
        assert!(motif_classement_recevable(" ").is_err());
        assert!(motif_classement_recevable("Doublon sans objet").is_ok());
    }

    #[test]
    fn phrases_du_retour_au_declarant() {
        assert_eq!(
            phrase_suites(&[]),
            "Aucune suite communiquée pour l'instant."
        );
        assert_eq!(
            phrase_suites(&["punition".into(), "entretien ou observation".into()]),
            "Suite donnée : punition, entretien ou observation."
        );
        assert_eq!(libelle_etat("pris_en_charge"), "Pris en charge");
        assert!(est_ouvert("declare") && !est_ouvert("clos"));
    }
}
