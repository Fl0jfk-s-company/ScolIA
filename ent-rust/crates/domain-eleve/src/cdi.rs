//! Socle 45 (CDI et ressources documentaires), lots BIB0–BIB1 — fonctions pures du catalogue et des exemplaires
//! (`docs/socles/45_CDI.md` §8, §9, §25).
//!
//! * identifiants : ISBN-10 / ISBN-13 et ISSN validés et ramenés à une forme unique (CCD-16 : un doublon se détecte
//!   sur l'ISBN-13, jamais sur une saisie avec tirets) ;
//! * titre normalisé : minuscules, sans accent, sans article initial, sans ponctuation, pour le contrôle de doublon
//!   (titre normalisé + auteur) et la recherche ;
//! * codes fermés : natures de notice, niveaux, états et statuts d'exemplaire, devenirs d'un retrait ;
//! * statuts : quelles transitions de statut sont permises à la main (un prêt ou une réservation passent par leurs
//!   propres faits, jamais par un changement de statut libre — R-CDI9) ;
//! * code-barres : compteur par établissement, forme fixe avec clé de contrôle (une douchette qui se trompe d'un
//!   chiffre est détectée avant d'écrire).
//!
//! Aucune lecture de base, aucun texte libre en sortie.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------------------------------------------
// Identifiants bibliographiques
// ---------------------------------------------------------------------------------------------------------------

/// Garde les chiffres (et le `X` final d'un ISBN-10 / ISSN) ; retire tirets, espaces et préfixe `ISBN`.
fn nettoyer_identifiant(brut: &str) -> String {
    let mut s: String = brut
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-' && *c != '\u{2010}' && *c != '\u{2011}')
        .collect::<String>()
        .to_ascii_uppercase();
    for p in [
        "ISBN-13:", "ISBN-10:", "ISBN13:", "ISBN10:", "ISBN:", "ISBN", "ISSN:", "ISSN",
    ] {
        if let Some(r) = s.strip_prefix(p) {
            s = r.to_string();
            break;
        }
    }
    s
}

fn cle_isbn13(douze: &[u32]) -> u32 {
    let somme: u32 = douze
        .iter()
        .enumerate()
        .map(|(i, d)| if i.is_multiple_of(2) { *d } else { 3 * *d })
        .sum();
    (10 - somme % 10) % 10
}

/// ISBN-10 ou ISBN-13 valide → ISBN-13 sans tirets. `None` si la forme ou la clé est fausse.
pub fn isbn13_depuis(brut: &str) -> Option<String> {
    let s = nettoyer_identifiant(brut);
    match s.len() {
        13 => {
            if !s.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let ch: Vec<u32> = s.chars().map(|c| c.to_digit(10).unwrap()).collect();
            // Un ISBN-13 commence par 978 ou 979.
            if !(s.starts_with("978") || s.starts_with("979")) {
                return None;
            }
            (cle_isbn13(&ch[..12]) == ch[12]).then_some(s)
        }
        10 => {
            let (corps, cle) = s.split_at(9);
            if !corps.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let cle_v = match cle {
                "X" => 10,
                c if c.len() == 1 && c.as_bytes()[0].is_ascii_digit() => c.parse::<u32>().ok()?,
                _ => return None,
            };
            let somme: u32 = corps
                .chars()
                .enumerate()
                .map(|(i, c)| (10 - i as u32) * c.to_digit(10).unwrap())
                .sum::<u32>()
                + cle_v;
            if !somme.is_multiple_of(11) {
                return None;
            }
            let mut douze: Vec<u32> = vec![9, 7, 8];
            douze.extend(corps.chars().map(|c| c.to_digit(10).unwrap()));
            let k = cle_isbn13(&douze);
            let mut out: String = douze
                .iter()
                .map(|d| char::from_digit(*d, 10).unwrap())
                .collect();
            out.push(char::from_digit(k, 10).unwrap());
            Some(out)
        }
        _ => None,
    }
}

/// ISSN valide → forme `NNNN-NNNC`. `None` sinon.
pub fn issn_depuis(brut: &str) -> Option<String> {
    let s = nettoyer_identifiant(brut);
    if s.len() != 8 {
        return None;
    }
    let (corps, cle) = s.split_at(7);
    if !corps.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let cle_v = match cle {
        "X" => 10,
        c if c.len() == 1 && c.as_bytes()[0].is_ascii_digit() => c.parse::<u32>().ok()?,
        _ => return None,
    };
    let somme: u32 = corps
        .chars()
        .enumerate()
        .map(|(i, c)| (8 - i as u32) * c.to_digit(10).unwrap())
        .sum::<u32>()
        + cle_v;
    somme
        .is_multiple_of(11)
        .then(|| format!("{}-{}", &s[..4], &s[4..]))
}

// ---------------------------------------------------------------------------------------------------------------
// Normalisation
// ---------------------------------------------------------------------------------------------------------------

fn sans_accent(c: char) -> Option<&'static str> {
    Some(match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => "a",
        'ç' => "c",
        'é' | 'è' | 'ê' | 'ë' => "e",
        'î' | 'ï' | 'í' | 'ì' => "i",
        'ñ' => "n",
        'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
        'ù' | 'û' | 'ü' | 'ú' => "u",
        'ÿ' | 'ý' => "y",
        'œ' => "oe",
        'æ' => "ae",
        'ß' => "ss",
        _ => return None,
    })
}

/// Minuscules, sans accent, lettres et chiffres séparés par un seul espace.
pub fn normaliser_texte(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut sep = true;
    for c in s.chars().flat_map(|c| c.to_lowercase()) {
        if let Some(r) = sans_accent(c) {
            out.push_str(r);
            sep = false;
        } else if c.is_alphanumeric() {
            out.push(c);
            sep = false;
        } else if !sep {
            out.push(' ');
            sep = true;
        }
    }
    out.trim_end().to_string()
}

/// Titre normalisé pour le doublon et la recherche : comme [`normaliser_texte`], sans article initial
/// (« Le », « La », « Les », « L' », « Un », « Une », « Des », « The », « A »).
pub fn normaliser_titre(titre: &str) -> String {
    let n = normaliser_texte(titre);
    for art in [
        "le ", "la ", "les ", "l ", "un ", "une ", "des ", "the ", "a ", "an ",
    ] {
        if let Some(r) = n.strip_prefix(art) {
            if !r.is_empty() {
                return r.to_string();
            }
        }
    }
    n
}

// ---------------------------------------------------------------------------------------------------------------
// Codes fermés
// ---------------------------------------------------------------------------------------------------------------

macro_rules! codes {
    ($(#[$m:meta])* $nom:ident { $($v:ident => $c:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $nom { $($v),+ }
        impl $nom {
            pub const TOUS: &'static [$nom] = &[$($nom::$v),+];
            pub fn code(self) -> &'static str { match self { $($nom::$v => $c),+ } }
            pub fn parse(s: &str) -> Option<Self> { match s.trim() { $($c => Some($nom::$v),)+ _ => None } }
        }
    };
}

codes! {
    /// Nature d'une notice (§8.1).
    NatureNotice {
        Livre => "livre", Bd => "bd", Manga => "manga", Album => "album", LivreAudio => "livre_audio",
        GrosCaracteres => "gros_caracteres", Falc => "falc", Periodique => "periodique", Numero => "numero",
        Article => "article", Dvd => "dvd", Cd => "cd", RessourceNumerique => "ressource_numerique",
        Exposition => "exposition", Jeu => "jeu", Kit => "kit", Manuel => "manuel",
        DocumentOrientation => "document_orientation", TravailEleve => "travail_eleve",
    }
}

codes! {
    /// Rôle d'un auteur sur une notice (§8.2).
    RoleAuteur {
        Auteur => "auteur", Illustrateur => "illustrateur", Traducteur => "traducteur", Scenariste => "scenariste",
        Dessinateur => "dessinateur", Preface => "preface", Directeur => "directeur", Interprete => "interprete",
    }
}

codes! {
    /// Niveau de lecture.
    NiveauLecture { Cycle3 => "cycle3", Cycle4 => "cycle4", Lycee => "lycee", Adulte => "adulte", Tous => "tous" }
}

codes! {
    /// Version adaptée (§8.2, NV pour DAISY).
    Adaptation {
        Aucune => "aucune", GrosCaracteres => "gros_caracteres", Audio => "audio", Falc => "falc", Daisy => "daisy",
    }
}

codes! {
    /// État physique d'un exemplaire.
    EtatExemplaire { Neuf => "neuf", Bon => "bon", Use => "use", Abime => "abime", HorsService => "hors_service" }
}

codes! {
    /// Statut d'un exemplaire (§9).
    StatutExemplaire {
        Disponible => "disponible", EnPret => "en_pret", Reserve => "reserve", ExcluPret => "exclu_pret",
        EnReparation => "en_reparation", Perdu => "perdu", Retire => "retire",
    }
}

codes! {
    /// Mode d'acquisition (§9).
    ModeAcquisition { Achat => "achat", Don => "don", Specimen => "specimen", Abonnement => "abonnement", Transfert => "transfert" }
}

codes! {
    /// Devenir d'un exemplaire retiré de l'inventaire (désherbage).
    DevenirRetrait { Pilon => "pilon", Don => "don", Vente => "vente", Transfert => "transfert", Archive => "archive" }
}

codes! {
    /// Domaine d'un exemplaire : le moteur est commun au CDI, aux manuels et au matériel du socle 44 (Q-CDI2).
    DomaineExemplaire { Cdi => "cdi", Manuel => "manuel", Materiel44 => "materiel_44" }
}

impl NatureNotice {
    /// Une notice de cette nature décrit un document qui a des exemplaires physiques prêtables.
    pub fn physique(self) -> bool {
        !matches!(
            self,
            Self::RessourceNumerique | Self::Article | Self::TravailEleve | Self::Periodique
        )
    }
}

/// Manuel rendu : la dégradation n'est proposée que pour un écart significatif (abîmé ou hors service, et pire qu'à la remise).
pub fn manuel_degrade(remis: EtatExemplaire, rendu: EtatExemplaire) -> bool {
    let rang = |e| match e {
        EtatExemplaire::Neuf => 0,
        EtatExemplaire::Bon => 1,
        EtatExemplaire::Use => 2,
        EtatExemplaire::Abime => 3,
        EtatExemplaire::HorsService => 4,
    };
    rang(rendu) >= 3 && rang(rendu) > rang(remis)
}

// ---------------------------------------------------------------------------------------------------------------
// Statuts d'exemplaire
// ---------------------------------------------------------------------------------------------------------------

/// Statuts qu'un documentaliste pose **à la main** ; `en_pret` et `reserve` n'appartiennent qu'au prêt et à la
/// réservation (R-CDI9) : changer ces statuts à la main fabriquerait un prêt fantôme.
pub fn statut_manuel_permis(s: StatutExemplaire) -> bool {
    matches!(
        s,
        StatutExemplaire::Disponible
            | StatutExemplaire::ExcluPret
            | StatutExemplaire::EnReparation
            | StatutExemplaire::Perdu
    )
}

/// Refus d'une transition de statut à la main, en phrase fixe ; `None` quand elle est permise.
///
/// * un exemplaire `retire` ne change plus (on le « réintègre » par une action dédiée, pas par un statut) ;
/// * un exemplaire en prêt ou réservé ne change pas à la main : on enregistre le retour d'abord ;
/// * on ne passe pas à la main à `en_pret`, `reserve` ni `retire` (désherbage = action dédiée avec motif et devenir).
pub fn refus_transition_statut(
    de: StatutExemplaire,
    vers: StatutExemplaire,
) -> Option<&'static str> {
    if de == vers {
        return Some("l'exemplaire a déjà ce statut");
    }
    if de == StatutExemplaire::Retire {
        return Some("un exemplaire retiré de l'inventaire ne change plus de statut");
    }
    if matches!(de, StatutExemplaire::EnPret | StatutExemplaire::Reserve) {
        return Some("enregistrer d'abord le retour ou l'annulation de la réservation");
    }
    if !statut_manuel_permis(vers) {
        return Some("ce statut ne se pose pas à la main");
    }
    None
}

// ---------------------------------------------------------------------------------------------------------------
// Code-barres
// ---------------------------------------------------------------------------------------------------------------

/// Nombre de chiffres du numéro d'ordre dans un code-barres de l'établissement.
pub const CODE_BARRES_CHIFFRES: usize = 8;

fn cle_mod10(chiffres: &str) -> u32 {
    let somme: u32 = chiffres
        .chars()
        .rev()
        .enumerate()
        .map(|(i, c)| {
            let d = c.to_digit(10).unwrap_or(0);
            if i.is_multiple_of(2) {
                3 * d
            } else {
                d
            }
        })
        .sum();
    (10 - somme % 10) % 10
}

/// Code-barres d'un exemplaire pour le numéro d'ordre `n` du compteur de l'établissement : `CDI` + 8 chiffres +
/// clé (modulo 10). Ex. `CDI000000013`.
pub fn code_barres_depuis_numero(n: u64) -> Option<String> {
    if n == 0 || n >= 10u64.pow(CODE_BARRES_CHIFFRES as u32) {
        return None;
    }
    let corps = format!("{:0width$}", n, width = CODE_BARRES_CHIFFRES);
    Some(format!("CDI{}{}", corps, cle_mod10(&corps)))
}

/// Le code lu au scanner est-il un code-barres CDI bien formé (clé juste) ?
pub fn code_barres_valide(code: &str) -> bool {
    let c = code.trim();
    let Some(r) = c.strip_prefix("CDI") else {
        return false;
    };
    r.len() == CODE_BARRES_CHIFFRES + 1
        && r.chars().all(|x| x.is_ascii_digit())
        && cle_mod10(&r[..CODE_BARRES_CHIFFRES]) == r.chars().last().unwrap().to_digit(10).unwrap()
}

/// Un code-barres saisi à la main (exemplaire d'un don, d'un autre SIGB) : 3 à 40 caractères imprimables sans
/// espace ; jamais le préfixe `CDI` (réservé au compteur : un code saisi ne doit pas préempter un numéro futur).
pub fn code_barres_saisi_admis(code: &str) -> bool {
    let c = code.trim();
    (3..=40).contains(&c.chars().count())
        && c.chars().all(|x| x.is_ascii_graphic())
        && !c.to_ascii_uppercase().starts_with("CDI")
}

// ---------------------------------------------------------------------------------------------------------------
// Prêt (BIB2)
// ---------------------------------------------------------------------------------------------------------------

codes! {
    /// Catégorie d'emprunteur (§10.1).
    CategorieEmprunteur {
        EleveCollege => "eleve_college", EleveLycee => "eleve_lycee", EleveInterne => "eleve_interne",
        Personnel => "personnel", Intervenant => "intervenant",
    }
}

/// Valeurs par défaut prêtes (D-023) : (maximum de documents, durée en jours, prolongations).
pub fn regle_par_defaut(c: CategorieEmprunteur) -> (i32, i32, i32) {
    match c {
        CategorieEmprunteur::Personnel => (10, 56, 1),
        CategorieEmprunteur::Intervenant => (5, 28, 1),
        _ => (3, 21, 1),
    }
}

/// Durée par défaut d'une nature plus courte que la règle générale (DVD, revues : une semaine).
pub fn duree_nature_par_defaut(n: NatureNotice) -> Option<i32> {
    match n {
        NatureNotice::Dvd | NatureNotice::Cd | NatureNotice::Periodique | NatureNotice::Numero => {
            Some(7)
        }
        _ => None,
    }
}

/// Contrôle d'un prêt au comptoir. Retourne le refus en phrase fixe, `None` si le prêt est permis.
///
/// * `en_cours` : prêts ouverts de l'emprunteur ; `en_retard` : parmi eux, ceux dont l'échéance est dépassée ;
/// * R-CDI7 : un retard ne bloque que **le prêt suivant**, et une dérogation motivée du documentaliste le lève ;
/// * le maximum de documents se dérogue de la même façon.
pub fn refus_pret(
    statut: StatutExemplaire,
    pretable: bool,
    maximum: i32,
    en_cours: i32,
    en_retard: i32,
    derogation: bool,
) -> Option<&'static str> {
    match statut {
        StatutExemplaire::Disponible => {}
        StatutExemplaire::EnPret => {
            return Some("l'exemplaire est déjà prêté : enregistrer son retour")
        }
        StatutExemplaire::Reserve => {
            return Some("l'exemplaire est mis de côté pour une réservation")
        }
        StatutExemplaire::ExcluPret => return Some("document en consultation sur place"),
        StatutExemplaire::EnReparation => return Some("l'exemplaire est en réparation"),
        StatutExemplaire::Perdu => return Some("l'exemplaire est déclaré perdu"),
        StatutExemplaire::Retire => return Some("l'exemplaire est sorti de l'inventaire"),
    }
    if !pretable {
        return Some("ce type de document ne se prête pas à cette catégorie d'emprunteur");
    }
    if !derogation {
        if en_retard > 0 {
            return Some(
                "l'emprunteur a un document en retard : le rendre, ou déroger avec un motif",
            );
        }
        if en_cours >= maximum {
            return Some("nombre maximum de documents atteint : déroger avec un motif");
        }
    }
    None
}

/// Échéance : `jour` + `duree` jours.
pub fn echeance(jour: chrono::NaiveDate, duree_jours: i32) -> chrono::NaiveDate {
    jour + chrono::Duration::days(duree_jours.max(1) as i64)
}

/// R-CDI8 : une échéance tombe sur la prochaine ouverture du CDI. Borne de garde : au-delà d'un an sans ouverture (réglage
/// incohérent), la date demandée est conservée.
pub fn prochaine_ouverture(
    jour: chrono::NaiveDate,
    ferme: impl Fn(chrono::NaiveDate) -> bool,
) -> chrono::NaiveDate {
    (0..366)
        .map(|n| jour + chrono::Duration::days(n))
        .find(|d| !ferme(*d))
        .unwrap_or(jour)
}

// ---------------------------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_echeance_glisse_a_la_prochaine_ouverture() {
        let d = |j| chrono::NaiveDate::from_ymd_opt(2027, 2, j).unwrap();
        assert_eq!(prochaine_ouverture(d(3), |_| false), d(3));
        assert_eq!(
            prochaine_ouverture(d(6), |x| x >= d(6) && x <= d(21)),
            d(22)
        );
        assert_eq!(
            prochaine_ouverture(d(3), |_| true),
            d(3),
            "jamais ouvert : la date reste"
        );
    }

    #[test]
    fn un_manuel_use_n_est_pas_degrade() {
        use EtatExemplaire::*;
        assert!(!manuel_degrade(Neuf, Use));
        assert!(!manuel_degrade(Abime, Abime));
        assert!(manuel_degrade(Bon, Abime));
        assert!(manuel_degrade(Abime, HorsService));
    }

    #[test]
    fn isbn13_valide_et_nettoye() {
        assert_eq!(
            isbn13_depuis("978-2-07-040850-4").as_deref(),
            Some("9782070408504")
        );
        assert_eq!(
            isbn13_depuis("ISBN 978 2 07 040850 4").as_deref(),
            Some("9782070408504")
        );
        assert_eq!(isbn13_depuis("9782070408505"), None, "clé fausse");
        assert_eq!(isbn13_depuis("9772070408504"), None, "préfixe hors 978/979");
        assert_eq!(isbn13_depuis(""), None);
        assert_eq!(isbn13_depuis("97820704085"), None);
    }

    #[test]
    fn isbn10_converti_en_isbn13() {
        // Le Petit Prince (Gallimard) 2-07-040850-7 ↔ 978-2-07-040850-4
        assert_eq!(
            isbn13_depuis("2-07-040850-7").as_deref(),
            Some("9782070408504")
        );
        // Clé X.
        assert_eq!(
            isbn13_depuis("080442957X").as_deref(),
            Some("9780804429573")
        );
        assert_eq!(isbn13_depuis("2070408509"), None);
    }

    #[test]
    fn issn_valide() {
        assert_eq!(issn_depuis("0317-8471").as_deref(), Some("0317-8471"));
        assert_eq!(issn_depuis("03178471").as_deref(), Some("0317-8471"));
        assert_eq!(issn_depuis("2434-561X").as_deref(), Some("2434-561X"));
        assert_eq!(issn_depuis("0317-8472"), None);
        assert_eq!(issn_depuis("1234"), None);
    }

    #[test]
    fn titre_normalise_sans_accent_ni_article() {
        assert_eq!(normaliser_titre("L'Étranger"), "etranger");
        assert_eq!(normaliser_titre("Le Petit Prince"), "petit prince");
        assert_eq!(
            normaliser_titre("  Les   Misérables — Tome 1 "),
            "miserables tome 1"
        );
        assert_eq!(normaliser_titre("Œuvres complètes"), "oeuvres completes");
        assert_eq!(
            normaliser_titre("La"),
            "la",
            "un titre réduit à l'article le garde"
        );
        assert_eq!(normaliser_titre(""), "");
        assert_eq!(normaliser_texte("Amélie  Nothomb!"), "amelie nothomb");
    }

    #[test]
    fn codes_fermes_aller_retour() {
        for n in NatureNotice::TOUS {
            assert_eq!(NatureNotice::parse(n.code()), Some(*n));
        }
        assert_eq!(NatureNotice::parse("roman"), None);
        for s in StatutExemplaire::TOUS {
            assert_eq!(StatutExemplaire::parse(s.code()), Some(*s));
        }
        assert_eq!(NatureNotice::TOUS.len(), 19);
        assert!(NatureNotice::Livre.physique());
        assert!(!NatureNotice::RessourceNumerique.physique());
    }

    #[test]
    fn transitions_de_statut_a_la_main() {
        use StatutExemplaire::*;
        assert_eq!(refus_transition_statut(Disponible, ExcluPret), None);
        assert_eq!(refus_transition_statut(Disponible, EnReparation), None);
        assert_eq!(refus_transition_statut(EnReparation, Disponible), None);
        assert_eq!(refus_transition_statut(Disponible, Perdu), None);
        assert!(
            refus_transition_statut(Disponible, EnPret).is_some(),
            "le prêt est un fait, pas un statut libre"
        );
        assert!(refus_transition_statut(Disponible, Reserve).is_some());
        assert!(
            refus_transition_statut(Disponible, Retire).is_some(),
            "le retrait passe par le désherbage"
        );
        assert!(
            refus_transition_statut(EnPret, Disponible).is_some(),
            "retour d'abord"
        );
        assert!(refus_transition_statut(Retire, Disponible).is_some());
        assert!(refus_transition_statut(Disponible, Disponible).is_some());
    }

    #[test]
    fn code_barres_avec_cle() {
        let c = code_barres_depuis_numero(1).unwrap();
        assert_eq!(c.len(), 12);
        assert!(c.starts_with("CDI0000000"));
        assert!(code_barres_valide(&c));
        // Un chiffre faux est détecté.
        let mut faux: Vec<char> = c.chars().collect();
        faux[8] = if faux[8] == '9' { '8' } else { '9' };
        assert!(!code_barres_valide(&faux.into_iter().collect::<String>()));
        assert_eq!(code_barres_depuis_numero(0), None);
        assert_eq!(code_barres_depuis_numero(100_000_000), None);
        assert!(code_barres_valide(
            &code_barres_depuis_numero(99_999_999).unwrap()
        ));
        // Deux numéros voisins donnent deux codes distincts.
        assert_ne!(code_barres_depuis_numero(12), code_barres_depuis_numero(13));
    }

    #[test]
    fn code_barres_saisi() {
        assert!(code_barres_saisi_admis("BCDI-4521"));
        assert!(
            !code_barres_saisi_admis("CDI000000013"),
            "préfixe réservé au compteur"
        );
        assert!(!code_barres_saisi_admis("cdi1234"));
        assert!(!code_barres_saisi_admis("ab"));
        assert!(!code_barres_saisi_admis("a b c"));
    }

    #[test]
    fn controle_du_pret() {
        use StatutExemplaire::*;
        assert_eq!(refus_pret(Disponible, true, 3, 0, 0, false), None);
        assert!(
            refus_pret(EnPret, true, 3, 0, 0, true).is_some(),
            "un exemplaire prêté ne se prête pas, même avec dérogation"
        );
        assert!(refus_pret(ExcluPret, true, 3, 0, 0, true).is_some());
        assert!(
            refus_pret(Disponible, false, 3, 0, 0, true).is_some(),
            "nature non prêtable"
        );
        assert!(
            refus_pret(Disponible, true, 3, 3, 0, false).is_some(),
            "maximum atteint"
        );
        assert_eq!(
            refus_pret(Disponible, true, 3, 3, 0, true),
            None,
            "dérogation"
        );
        assert!(
            refus_pret(Disponible, true, 3, 1, 1, false).is_some(),
            "R-CDI7 : le retard bloque le prêt suivant"
        );
        assert_eq!(refus_pret(Disponible, true, 3, 1, 1, true), None);
    }

    #[test]
    fn regles_par_defaut() {
        assert_eq!(
            regle_par_defaut(CategorieEmprunteur::EleveCollege),
            (3, 21, 1)
        );
        assert_eq!(
            regle_par_defaut(CategorieEmprunteur::Personnel),
            (10, 56, 1)
        );
        assert_eq!(duree_nature_par_defaut(NatureNotice::Dvd), Some(7));
        assert_eq!(duree_nature_par_defaut(NatureNotice::Livre), None);
        let j = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        assert_eq!(
            echeance(j, 21),
            chrono::NaiveDate::from_ymd_opt(2026, 12, 28).unwrap()
        );
        assert_eq!(CategorieEmprunteur::TOUS.len(), 5);
    }
}

/// Le CDI comme lieu (`45_CDI.md` §12, R-CDI11) : ce qui permet d'accueillir un élève sur une plage.
pub mod lieu {
    use chrono::{Datelike, NaiveDate, NaiveTime};

    /// Ouverture hebdomadaire : `jour` 1 = lundi.
    #[derive(Clone, Copy, Debug)]
    pub struct Creneau {
        pub jour: i16,
        pub debut: NaiveTime,
        pub fin: NaiveTime,
        pub jauge: i32,
    }

    /// Fermeture d'un jour ; sans heures, la journée entière.
    #[derive(Clone, Copy, Debug)]
    pub struct Fermeture {
        pub heures: Option<(NaiveTime, NaiveTime)>,
    }

    /// Plage d'une présence déjà comptée (élève attendu ou présent) ou d'un responsable.
    pub type Plage = (NaiveTime, NaiveTime);

    fn chevauche(a: Plage, b: Plage) -> bool {
        a.0 < b.1 && b.0 < a.1
    }

    /// Refuse l'accueil hors ouverture, pendant une fermeture, sans responsable présent ou au-delà de la jauge.
    pub fn verifier_accueil(
        creneaux: &[Creneau],
        fermetures: &[Fermeture],
        responsables: &[Plage],
        occupants: &[Plage],
        jour: NaiveDate,
        plage: Plage,
        nouveaux: usize,
    ) -> Result<(), &'static str> {
        if plage.1 <= plage.0 {
            return Err("la fin doit être après le début");
        }
        let semaine = jour.weekday().number_from_monday() as i16;
        let Some(c) = creneaux
            .iter()
            .find(|c| c.jour == semaine && c.debut <= plage.0 && plage.1 <= c.fin)
        else {
            return Err("le CDI n'est pas ouvert sur cette plage");
        };
        if fermetures
            .iter()
            .any(|f| f.heures.is_none_or(|h| chevauche(h, plage)))
        {
            return Err("le CDI est fermé sur cette plage");
        }
        if !responsables.iter().any(|r| r.0 <= plage.0 && plage.0 < r.1) {
            return Err("aucun responsable n'est déclaré présent au CDI");
        }
        let occupes = occupants.iter().filter(|o| chevauche(**o, plage)).count();
        if occupes + nouveaux > c.jauge.max(0) as usize {
            return Err("la jauge du CDI est atteinte");
        }
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn h(n: u32) -> NaiveTime {
            NaiveTime::from_hms_opt(n, 0, 0).unwrap()
        }

        #[test]
        fn accueil_exige_ouverture_responsable_et_place() {
            let lundi = NaiveDate::from_ymd_opt(2026, 9, 7).unwrap();
            let c = [Creneau {
                jour: 1,
                debut: h(8),
                fin: h(17),
                jauge: 2,
            }];
            let r = [(h(8), h(12))];
            let ok = |f: &[Fermeture], o: &[Plage], p: Plage, n| {
                verifier_accueil(&c, f, &r, o, lundi, p, n)
            };
            assert!(ok(&[], &[], (h(9), h(10)), 2).is_ok());
            assert!(
                ok(&[], &[(h(9), h(10))], (h(9), h(10)), 2).is_err(),
                "jauge"
            );
            assert!(
                ok(&[], &[(h(8), h(9))], (h(9), h(10)), 2).is_ok(),
                "une plage qui se termine ne compte pas"
            );
            assert!(
                ok(&[], &[], (h(13), h(14)), 1).is_err(),
                "pas de responsable l'après-midi"
            );
            assert!(ok(&[Fermeture { heures: None }], &[], (h(9), h(10)), 1).is_err());
            assert!(ok(
                &[Fermeture {
                    heures: Some((h(10), h(11)))
                }],
                &[],
                (h(9), h(10)),
                1
            )
            .is_ok());
            assert!(
                ok(&[], &[], (h(16), h(18)), 1).is_err(),
                "déborde l'ouverture"
            );
        }
    }
}
