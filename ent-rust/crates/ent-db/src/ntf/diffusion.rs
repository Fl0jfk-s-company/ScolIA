//! Socle 8, lot N9 (diffusions) — règles **pures** : contrôles du texte (lint de minimisation), coût SMS, empreinte de
//! l'aperçu, seuil « quatre yeux », canaux effectifs. La base de données est dans `diffusion_db.rs`.
//! Conception : `08_NOTIFICATIONS.md` §13 (aperçu exigé, N3, quatre yeux, délai d'annulation) et §17.5 (NTF-45 à 58).
//!
//! Minimisation (R-N2) : un texte libre est classé **C2 par défaut** ; il ne part alors, sur les canaux externes, que sous
//! forme d'enveloppe (« nouveau message, à lire dans l'ENT »). L'auteur peut le déclarer **C0** (sans donnée sensible) :
//! il part alors en entier, après le lint. Sur SMS et push le lint est **bloquant** ; sur e-mail c'est un avertissement.

use super::sms::{analyser, Codage};
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub const TEXTE_MAX: usize = 2000;
pub const TITRE_MIN: usize = 3;
pub const TITRE_MAX: usize = 120;
/// Un aperçu se périme au bout de 30 minutes (ou au premier changement de destinataire).
pub const VALIDITE_APERCU_MINUTES: i64 = 30;
/// Délai pendant lequel l'auteur (ou le valideur) peut encore annuler, sans trace côté destinataire.
pub const DELAI_ANNULATION_MINUTES: i64 = 10;
/// Seuils « quatre yeux » : au-delà, un second responsable valide.
pub const SEUIL_PERSONNES: i64 = 500;
pub const SEUIL_SEGMENTS_SMS: i64 = 200;
/// Un SMS de plus de deux segments est refusé (NTF-45).
pub const SEGMENTS_SMS_MAX: usize = 2;
/// Estimation du tarif d'un segment, en millièmes d'euro (à régler par contrat ; indicatif tant que rien n'est facturé).
pub const COUT_SEGMENT_MILLIMES: i64 = 70;

/// Texte porté par les canaux externes d'un message classé C2 : aucune donnée, l'ENT donne le contenu.
pub const ENVELOPPE: &str = "Nouveau message de l'établissement : à lire dans l'ENT ScolIA.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudienceType {
    Etablissement,
    Classe,
    NonLecteurs,
}

impl AudienceType {
    pub fn code(self) -> &'static str {
        match self {
            Self::Etablissement => "etablissement",
            Self::Classe => "classe",
            Self::NonLecteurs => "non_lecteurs",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cible {
    Familles,
    Personnels,
    Tous,
}

impl Cible {
    pub fn depuis(code: &str) -> Option<Self> {
        match code {
            "familles" => Some(Self::Familles),
            "personnels" => Some(Self::Personnels),
            "tous" => Some(Self::Tous),
            _ => None,
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Self::Familles => "familles",
            Self::Personnels => "personnels",
            Self::Tous => "tous",
        }
    }
}

/// Résultat du lint : ce qui bloque l'envoi, et ce qui demande une confirmation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Controles {
    pub bloquants: Vec<&'static str>,
    pub avertissements: Vec<&'static str>,
}

const MOTS_SANTE: &[&str] = &[
    "maladie",
    "medecin",
    "hopital",
    "handicap",
    "psycholog",
    "psychiatr",
    "diagnostic",
    "traitement",
    "allergie",
    "dys",
    "tdah",
    "autisme",
    "ordonnance",
    "infirmerie",
];
const MOTS_DISCIPLINE: &[&str] = &[
    "exclusion",
    "exclu ",
    "renvoi",
    "sanction",
    "retenue",
    "punition",
    "conseil de discipline",
    "avertissement",
    "blame",
    "signalement",
    "harcel",
];

fn sans_accents(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Un numéro de téléphone : au moins huit chiffres, séparés au plus par des espaces, points ou tirets. Une année (« 2026 »,
/// « 2026-2027 », « 12.01.2027 ») coupe la suite : une date n'est pas un numéro.
fn contient_numero(texte: &str) -> bool {
    let texte = sans_annees(texte);
    let mut chiffres = 0;
    let mut trou = 0;
    for c in texte.chars() {
        if c.is_ascii_digit() {
            chiffres += 1;
            trou = 0;
        } else if matches!(c, ' ' | '.' | '-' | '+') && chiffres > 0 && trou < 1 {
            trou += 1;
        } else {
            if chiffres >= 8 {
                return true;
            }
            chiffres = 0;
            trou = 0;
        }
        if chiffres >= 8 {
            return true;
        }
    }
    chiffres >= 8
}

/// Remplace les années isolées (quatre chiffres, 19xx ou 20xx) par un mot, qui interrompt une suite de chiffres.
fn sans_annees(texte: &str) -> String {
    let mut sortie = String::with_capacity(texte.len());
    let mut groupe = String::new();
    for c in texte.chars().chain(std::iter::once('\n')) {
        if c.is_ascii_digit() {
            groupe.push(c);
            continue;
        }
        if groupe.len() == 4 && (groupe.starts_with("19") || groupe.starts_with("20")) {
            sortie.push_str("an");
        } else {
            sortie.push_str(&groupe);
        }
        groupe.clear();
        sortie.push(c);
    }
    sortie
}

fn contient_montant(texte: &str) -> bool {
    let t = sans_accents(texte);
    t.contains('€')
        || t.contains(" euro")
        || t.chars()
            .zip(t.chars().skip(1))
            .any(|(a, b)| a.is_ascii_digit() && b == '€')
}

/// Contrôle d'un texte libre avant diffusion. Un texte C2 (défaut) n'est pas contrôlé : il ne part qu'en enveloppe.
pub fn controler(texte: &str, c0: bool, push: bool, email: bool, sms: bool) -> Controles {
    let mut c = Controles::default();
    let n = texte.chars().count();
    if n > TEXTE_MAX {
        c.bloquants.push("texte_trop_long");
    }
    if texte.trim().chars().count() < 3 {
        c.bloquants.push("texte_vide");
    }
    if !c0 {
        return c;
    }
    let t = sans_accents(texte);
    let mut trouves: Vec<&'static str> = Vec::new();
    if contient_numero(texte) {
        trouves.push("numero_de_telephone");
    }
    if contient_montant(texte) {
        trouves.push("montant");
    }
    if MOTS_SANTE.iter().any(|m| t.contains(m)) {
        trouves.push("sante");
    }
    if MOTS_DISCIPLINE.iter().any(|m| t.contains(m)) {
        trouves.push("discipline");
    }
    let bloque = sms || push;
    for m in trouves {
        if bloque {
            c.bloquants.push(m);
        } else if email {
            c.avertissements.push(m);
        }
    }
    c
}

/// Texte réellement porté par les canaux externes.
pub fn texte_externe(texte: &str, c0: bool) -> String {
    if c0 {
        texte.trim().to_string()
    } else {
        ENVELOPPE.to_string()
    }
}

/// Décompte SMS du texte externe : (segments, UCS-2 ?).
pub fn segments(texte_ext: &str) -> (usize, bool) {
    let a = analyser(texte_ext);
    (a.segments, a.codage == Codage::Ucs2)
}

pub fn cout_millimes(segments_total: i64) -> i64 {
    segments_total.saturating_mul(COUT_SEGMENT_MILLIMES)
}

/// Faut-il une seconde personne pour valider ? Établissement entier, ou plus de 500 personnes, ou plus de 200 SMS.
pub fn quatre_yeux_requis(audience: AudienceType, personnes: i64, segments_sms: i64) -> bool {
    audience == AudienceType::Etablissement
        || personnes > SEUIL_PERSONNES
        || segments_sms > SEUIL_SEGMENTS_SMS
}

/// Canaux effectifs d'une personne : l'ENT toujours, puis ceux que l'auteur a choisis ET que la personne a.
pub fn canaux_effectifs(
    disponibles: &[&'static str],
    push: bool,
    email: bool,
    sms: bool,
) -> Vec<&'static str> {
    disponibles
        .iter()
        .copied()
        .filter(|c| match *c {
            "inapp" => true,
            "push" => push,
            "email" => email,
            "sms" => sms,
            _ => false,
        })
        .collect()
}

/// Empreinte de l'aperçu : la confirmation s'applique à cet état exact (texte, audience, canaux, classement, personnes).
pub fn empreinte(
    texte: &str,
    audience: AudienceType,
    audience_ref: Option<Uuid>,
    cible: Cible,
    canaux: (bool, bool, bool),
    c0: bool,
    destinataires: &[String],
) -> String {
    let mut cles: Vec<&String> = destinataires.iter().collect();
    cles.sort();
    let mut h = Sha256::new();
    h.update(texte.as_bytes());
    h.update([0]);
    h.update(audience.code().as_bytes());
    h.update(
        audience_ref
            .map(|u| u.to_string())
            .unwrap_or_default()
            .as_bytes(),
    );
    h.update(cible.code().as_bytes());
    h.update([
        u8::from(canaux.0),
        u8::from(canaux.1),
        u8::from(canaux.2),
        u8::from(c0),
    ]);
    for c in cles {
        h.update(c.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_texte_c2_n_est_pas_controle_et_part_en_enveloppe() {
        let c = controler(
            "Appelez le 06 12 34 56 78 pour la maladie",
            false,
            true,
            true,
            true,
        );
        assert!(c.bloquants.is_empty());
        assert_eq!(texte_externe("secret", false), ENVELOPPE);
    }

    #[test]
    fn un_texte_c0_est_controle_bloquant_sur_sms_et_push() {
        for t in [
            "Appelez le 06 12 34 56 78",
            "Coût : 45 € à régler",
            "Rendez-vous chez le médecin",
            "Une retenue jeudi",
        ] {
            assert!(
                !controler(t, true, false, false, true).bloquants.is_empty(),
                "{t}"
            );
            assert!(
                !controler(t, true, true, false, false).bloquants.is_empty(),
                "{t}"
            );
        }
        assert!(controler(
            "Réunion de rentrée mardi à 18 h en salle 12.",
            true,
            true,
            true,
            true
        )
        .bloquants
        .is_empty());
    }

    #[test]
    fn sur_email_le_lint_avertit_sans_bloquer() {
        let c = controler("Sortie à 12 €", true, false, true, false);
        assert!(c.bloquants.is_empty());
        assert_eq!(c.avertissements, vec!["montant"]);
    }

    #[test]
    fn texte_trop_long_ou_vide_bloque() {
        assert!(controler(&"a".repeat(2001), false, false, false, false)
            .bloquants
            .contains(&"texte_trop_long"));
        assert!(controler("  ", false, false, false, false)
            .bloquants
            .contains(&"texte_vide"));
    }

    #[test]
    fn deux_nombres_courts_ne_font_pas_un_numero() {
        assert!(!contient_numero("Salle 12, 18 h 30, le 5 mars"));
        assert!(!contient_numero("Rentrée de l'année 2026-2027"));
        assert!(!contient_numero(
            "Réunion le 12.01.2027 à 18 h, puis le 12-02-2027"
        ));
        assert!(contient_numero("Avant le 12.01.2027 06 12 34 56 78"));
        assert!(contient_numero("06.12.34.56.78"));
        assert!(contient_numero("+33612345678"));
    }

    #[test]
    fn quatre_yeux_pour_l_etablissement_entier_ou_les_gros_envois() {
        assert!(quatre_yeux_requis(AudienceType::Etablissement, 10, 0));
        assert!(quatre_yeux_requis(AudienceType::Classe, 501, 0));
        assert!(quatre_yeux_requis(AudienceType::Classe, 30, 201));
        assert!(!quatre_yeux_requis(AudienceType::Classe, 30, 40));
    }

    #[test]
    fn canaux_effectifs_respectent_le_choix_et_la_personne() {
        assert_eq!(
            canaux_effectifs(&["inapp", "push", "sms", "email"], true, false, false),
            vec!["inapp", "push"]
        );
        assert_eq!(
            canaux_effectifs(&["inapp", "email"], true, true, true),
            vec!["inapp", "email"]
        );
    }

    #[test]
    fn l_empreinte_change_avec_le_texte_ou_les_destinataires() {
        let d = vec!["a".to_string(), "b".to_string()];
        let base = empreinte(
            "x",
            AudienceType::Classe,
            None,
            Cible::Tous,
            (true, true, false),
            false,
            &d,
        );
        assert_eq!(base.len(), 64);
        assert_eq!(
            base,
            empreinte(
                "x",
                AudienceType::Classe,
                None,
                Cible::Tous,
                (true, true, false),
                false,
                &["b".into(), "a".into()]
            )
        );
        assert_ne!(
            base,
            empreinte(
                "y",
                AudienceType::Classe,
                None,
                Cible::Tous,
                (true, true, false),
                false,
                &d
            )
        );
        assert_ne!(
            base,
            empreinte(
                "x",
                AudienceType::Classe,
                None,
                Cible::Tous,
                (true, true, false),
                false,
                &["a".into()]
            )
        );
        assert_ne!(
            base,
            empreinte(
                "x",
                AudienceType::Classe,
                None,
                Cible::Tous,
                (true, true, false),
                true,
                &d
            )
        );
    }

    #[test]
    fn cout_et_segments() {
        let (s, ucs2) = segments("Bonjour");
        assert_eq!((s, ucs2), (1, false));
        assert_eq!(cout_millimes(10), 700);
    }
}
