//! Reprise des données d'un ancien logiciel par fichier tableur : ce qu'on peut reprendre, les
//! champs attendus de chaque reprise, et les échanges de l'écran. Aucun format d'un éditeur n'est
//! supposé : l'établissement associe lui-même les colonnes de son fichier aux champs.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// D'où vient le fichier (mémorisé avec la correspondance de colonnes).
pub const SOURCES: [(&str, &str); 5] = [
    ("charlemagne", "Charlemagne"),
    ("ecole_directe", "École Directe"),
    ("pronote", "Pronote"),
    ("application_actuelle", "Application actuelle"),
    ("tableur", "Tableur"),
];

/// Qui la ligne concerne.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Sujet {
    Eleve,
    Personnel,
    Aucun,
}

/// Comment un champ se lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Genre {
    Texte,
    Date,
    Nombre,
}

/// Colonne de rangement d'un champ d'historique.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Case {
    /// Sert à retrouver la personne, n'est pas rangé.
    Personne,
    DateDebut,
    DateFin,
    Annee,
    Periode,
    Libelle,
    Valeur,
    Detail,
    Nombre,
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Champ {
    pub code: &'static str,
    pub libelle: &'static str,
    pub genre: Genre,
    pub case: Case,
    pub obligatoire: bool,
    /// Titres de colonne qui le désignent d'ordinaire (minuscules, sans accents).
    pub synonymes: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Domaine {
    pub code: &'static str,
    pub libelle: &'static str,
    pub sujet: Sujet,
    /// Vrai : le fichier est seulement remis au format d'un import déjà présent (élèves,
    /// personnels), qui fait son propre aperçu et sa propre application.
    pub conversion: bool,
    pub champs: &'static [Champ],
}

const fn champ(
    code: &'static str,
    libelle: &'static str,
    genre: Genre,
    case: Case,
    obligatoire: bool,
    synonymes: &'static [&'static str],
) -> Champ {
    Champ {
        code,
        libelle,
        genre,
        case,
        obligatoire,
        synonymes,
    }
}

use Case as C;
use Genre as G;

const NOM: Champ = champ(
    "nom",
    "Nom",
    G::Texte,
    C::Personne,
    false,
    &["nom", "nom eleve", "nom de famille"],
);
const PRENOM: Champ = champ(
    "prenom",
    "Prénom",
    G::Texte,
    C::Personne,
    false,
    &["prenom", "prenom eleve"],
);
const NAISSANCE: Champ = champ(
    "date_naissance",
    "Date de naissance",
    G::Date,
    C::Personne,
    false,
    &[
        "date de naissance",
        "date naissance",
        "ne le",
        "naissance",
        "date_naissance",
    ],
);
const INE: Champ = champ(
    "ine",
    "INE",
    G::Texte,
    C::Personne,
    false,
    &["ine", "numero ine", "identifiant national"],
);
const EMAIL: Champ = champ(
    "email",
    "Courriel",
    G::Texte,
    C::Personne,
    false,
    &["email", "e-mail", "mail", "courriel"],
);

macro_rules! eleve {
    ($($c:expr),* $(,)?) => { &[INE, NOM, PRENOM, NAISSANCE, $($c),*] };
}

const DATE_SYN: &[&str] = &["date", "jour", "date debut", "debut", "du"];
const FIN_SYN: &[&str] = &["date fin", "fin", "au"];
const ANNEE_SYN: &[&str] = &["annee", "annee scolaire", "exercice"];
const DETAIL_SYN: &[&str] = &["commentaire", "observation", "detail", "remarque"];

macro_rules! col {
    ($code:literal, $libelle:literal, $oblig:literal, [$($s:literal),*]) => {
        champ($code, $libelle, G::Texte, C::Personne, $oblig, &[$code, $($s),*])
    };
}

/// Champs de l'import des élèves (`scolia_eleves_v1`), dans son ordre.
const CHAMPS_ELEVES: &[Champ] = &[
    col!("nom", "Nom", true, ["nom eleve", "nom de famille"]),
    col!("prenom", "Prénom", true, ["prenom eleve"]),
    col!(
        "date_naissance",
        "Date de naissance",
        true,
        ["date de naissance", "ne le", "naissance"]
    ),
    col!("sexe", "Sexe", false, ["genre", "civilite"]),
    col!("ine", "INE", false, ["numero ine"]),
    col!("classe", "Classe", false, ["division", "code classe"]),
    col!("regime", "Régime", false, ["regime", "demi-pension"]),
    col!(
        "resp1_nom",
        "Responsable 1 : nom",
        false,
        ["nom responsable 1", "nom pere", "nom resp 1"]
    ),
    col!(
        "resp1_prenom",
        "Responsable 1 : prénom",
        false,
        ["prenom responsable 1", "prenom resp 1"]
    ),
    col!(
        "resp1_email",
        "Responsable 1 : courriel",
        false,
        ["email responsable 1", "mail resp 1"]
    ),
    col!(
        "resp1_telephone",
        "Responsable 1 : téléphone",
        false,
        ["telephone responsable 1", "tel resp 1"]
    ),
    col!(
        "resp1_lien",
        "Responsable 1 : lien",
        false,
        ["lien responsable 1", "qualite responsable 1"]
    ),
    col!(
        "resp1_legal",
        "Responsable 1 : responsable légal (oui/non)",
        false,
        ["legal resp 1"]
    ),
    col!(
        "resp2_nom",
        "Responsable 2 : nom",
        false,
        ["nom responsable 2", "nom mere", "nom resp 2"]
    ),
    col!(
        "resp2_prenom",
        "Responsable 2 : prénom",
        false,
        ["prenom responsable 2", "prenom resp 2"]
    ),
    col!(
        "resp2_email",
        "Responsable 2 : courriel",
        false,
        ["email responsable 2", "mail resp 2"]
    ),
    col!(
        "resp2_telephone",
        "Responsable 2 : téléphone",
        false,
        ["telephone responsable 2", "tel resp 2"]
    ),
    col!(
        "resp2_lien",
        "Responsable 2 : lien",
        false,
        ["lien responsable 2", "qualite responsable 2"]
    ),
    col!(
        "resp2_legal",
        "Responsable 2 : responsable légal (oui/non)",
        false,
        ["legal resp 2"]
    ),
];

/// Champs de l'import des personnels.
const CHAMPS_PERSONNELS: &[Champ] = &[
    col!("nom", "Nom", true, ["nom de famille", "nom d'usage"]),
    col!("prenom", "Prénom", false, []),
    col!(
        "email",
        "Courriel",
        false,
        ["e-mail", "mail", "courriel", "adresse mail"]
    ),
    col!("fonction", "Fonction", false, ["poste", "metier"]),
    col!("matricule", "Matricule", false, ["matricule interne"]),
    col!(
        "telephone",
        "Téléphone",
        false,
        ["tel", "portable", "mobile"]
    ),
];

pub const DOMAINES: [Domaine; 11] = [
    Domaine {
        code: "eleves",
        libelle: "Élèves et responsables",
        sujet: Sujet::Aucun,
        conversion: true,
        champs: CHAMPS_ELEVES,
    },
    Domaine {
        code: "personnels",
        libelle: "Personnels",
        sujet: Sujet::Aucun,
        conversion: true,
        champs: CHAMPS_PERSONNELS,
    },
    Domaine {
        code: "absences",
        libelle: "Absences et retards",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ("date_debut", "Date", G::Date, C::DateDebut, true, DATE_SYN),
            champ("date_fin", "Jusqu'au", G::Date, C::DateFin, false, FIN_SYN),
            champ(
                "valeur",
                "Type (absence ou retard)",
                G::Texte,
                C::Valeur,
                false,
                &["type", "nature"]
            ),
            champ(
                "libelle",
                "Motif",
                G::Texte,
                C::Libelle,
                false,
                &["motif", "raison"]
            ),
            champ(
                "detail",
                "Justifiée",
                G::Texte,
                C::Detail,
                false,
                &["justifiee", "justifie", "regularisee"]
            ),
            champ(
                "nombre",
                "Demi-journées ou minutes",
                G::Nombre,
                C::Nombre,
                false,
                &["demi-journees", "duree", "minutes", "nb demi-journees"]
            ),
        ],
    },
    Domaine {
        code: "resultats",
        libelle: "Moyennes et appréciations des bulletins",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ(
                "annee",
                "Année scolaire",
                G::Texte,
                C::Annee,
                true,
                ANNEE_SYN
            ),
            champ(
                "periode",
                "Période",
                G::Texte,
                C::Periode,
                true,
                &["periode", "trimestre", "semestre"]
            ),
            champ(
                "libelle",
                "Matière",
                G::Texte,
                C::Libelle,
                true,
                &["matiere", "discipline"]
            ),
            champ(
                "nombre",
                "Moyenne de l'élève",
                G::Nombre,
                C::Nombre,
                false,
                &["moyenne", "note", "moy eleve"]
            ),
            champ(
                "valeur",
                "Moyenne de la classe",
                G::Texte,
                C::Valeur,
                false,
                &["moyenne classe", "moy classe"]
            ),
            champ(
                "detail",
                "Appréciation",
                G::Texte,
                C::Detail,
                false,
                &["appreciation", "commentaire"]
            ),
        ],
    },
    Domaine {
        code: "competences",
        libelle: "Compétences évaluées",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ(
                "annee",
                "Année scolaire",
                G::Texte,
                C::Annee,
                true,
                ANNEE_SYN
            ),
            champ(
                "periode",
                "Période",
                G::Texte,
                C::Periode,
                false,
                &["periode", "trimestre", "cycle"]
            ),
            champ(
                "libelle",
                "Compétence",
                G::Texte,
                C::Libelle,
                true,
                &["competence", "item", "intitule"]
            ),
            champ(
                "valeur",
                "Niveau",
                G::Texte,
                C::Valeur,
                true,
                &["niveau", "positionnement", "resultat"]
            ),
        ],
    },
    Domaine {
        code: "restauration",
        libelle: "Repas et badges de restauration",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ("date_debut", "Date", G::Date, C::DateDebut, true, DATE_SYN),
            champ(
                "libelle",
                "Service ou formule",
                G::Texte,
                C::Libelle,
                false,
                &["service", "formule", "forfait", "regime"]
            ),
            champ(
                "valeur",
                "Numéro de badge",
                G::Texte,
                C::Valeur,
                false,
                &["badge", "numero badge", "carte"]
            ),
            champ(
                "nombre",
                "Nombre de repas",
                G::Nombre,
                C::Nombre,
                false,
                &["repas", "nb repas", "quantite"]
            ),
        ],
    },
    Domaine {
        code: "internat",
        libelle: "Internat : nuits et sorties",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ("date_debut", "Date", G::Date, C::DateDebut, true, DATE_SYN),
            champ("date_fin", "Jusqu'au", G::Date, C::DateFin, false, FIN_SYN),
            champ(
                "libelle",
                "Nature (nuit, sortie, appel)",
                G::Texte,
                C::Libelle,
                true,
                &["nature", "type"]
            ),
            champ(
                "valeur",
                "Chambre ou dortoir",
                G::Texte,
                C::Valeur,
                false,
                &["chambre", "dortoir", "lit"]
            ),
            champ(
                "detail",
                "Commentaire",
                G::Texte,
                C::Detail,
                false,
                DETAIL_SYN
            ),
        ],
    },
    Domaine {
        code: "periscolaire",
        libelle: "Périscolaire et transports",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ("date_debut", "Date", G::Date, C::DateDebut, true, DATE_SYN),
            champ(
                "libelle",
                "Activité ou ligne",
                G::Texte,
                C::Libelle,
                true,
                &["activite", "ligne", "atelier"]
            ),
            champ(
                "valeur",
                "Présence",
                G::Texte,
                C::Valeur,
                false,
                &["presence", "present"]
            ),
            champ(
                "nombre",
                "Montant",
                G::Nombre,
                C::Nombre,
                false,
                &["montant", "tarif"]
            ),
        ],
    },
    Domaine {
        code: "voyages",
        libelle: "Voyages et sorties passés",
        sujet: Sujet::Eleve,
        conversion: false,
        champs: eleve![
            champ(
                "annee",
                "Année scolaire",
                G::Texte,
                C::Annee,
                true,
                ANNEE_SYN
            ),
            champ(
                "libelle",
                "Voyage ou sortie",
                G::Texte,
                C::Libelle,
                true,
                &["voyage", "sortie", "titre", "intitule"]
            ),
            champ(
                "date_debut",
                "Départ",
                G::Date,
                C::DateDebut,
                false,
                &["depart", "date", "date debut"]
            ),
            champ(
                "date_fin",
                "Retour",
                G::Date,
                C::DateFin,
                false,
                &["retour", "date fin"]
            ),
            champ(
                "detail",
                "Commentaire",
                G::Texte,
                C::Detail,
                false,
                DETAIL_SYN
            ),
        ],
    },
    Domaine {
        code: "absences_personnel",
        libelle: "Absences du personnel",
        sujet: Sujet::Personnel,
        conversion: false,
        champs: &[
            EMAIL,
            NOM,
            PRENOM,
            champ("date_debut", "Du", G::Date, C::DateDebut, true, DATE_SYN),
            champ("date_fin", "Au", G::Date, C::DateFin, false, FIN_SYN),
            champ(
                "libelle",
                "Motif",
                G::Texte,
                C::Libelle,
                false,
                &["motif", "nature"],
            ),
            champ(
                "detail",
                "Commentaire",
                G::Texte,
                C::Detail,
                false,
                DETAIL_SYN,
            ),
        ],
    },
    Domaine {
        code: "agenda",
        libelle: "Événements passés de l'agenda",
        sujet: Sujet::Aucun,
        conversion: false,
        champs: &[
            champ("date_debut", "Date", G::Date, C::DateDebut, true, DATE_SYN),
            champ("date_fin", "Jusqu'au", G::Date, C::DateFin, false, FIN_SYN),
            champ(
                "libelle",
                "Titre",
                G::Texte,
                C::Libelle,
                true,
                &["titre", "intitule", "evenement"],
            ),
            champ(
                "valeur",
                "Heure",
                G::Texte,
                C::Valeur,
                false,
                &["heure", "horaire"],
            ),
            champ(
                "detail",
                "Lieu ou description",
                G::Texte,
                C::Detail,
                false,
                &["lieu", "salle", "description"],
            ),
        ],
    },
];

pub fn domaine(code: &str) -> Option<&'static Domaine> {
    DOMAINES.iter().find(|d| d.code == code)
}

pub fn libelle_source(code: &str) -> &str {
    SOURCES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ColonneAssociee {
    pub champ: String,
    pub colonne: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValeurTraduite {
    pub champ: String,
    pub valeur_source: String,
    pub valeur_cible: String,
}

/// Correspondance mémorisée pour un domaine et une source.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Correspondance {
    pub colonnes: Vec<ColonneAssociee>,
    pub valeurs: Vec<ValeurTraduite>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LireColonnesBody {
    pub domaine: String,
    pub source: String,
    pub contenu: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ColonnesLues {
    pub colonnes: Vec<String>,
    /// Trois premières lignes, pour vérifier à l'œil.
    pub exemples: Vec<Vec<String>>,
    pub lignes: u32,
    /// Correspondance mémorisée, sinon proposée d'après les titres.
    pub correspondance: Correspondance,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct EssaiBody {
    pub domaine: String,
    pub source: String,
    pub nom_fichier: String,
    pub contenu: String,
    pub correspondance: Correspondance,
    /// Sans INE ni date de naissance, accepter un nom et un prénom portés par une seule personne.
    #[serde(default)]
    pub nom_seul_accepte: bool,
}

/// Fichier remis au format d'un import existant.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Converti {
    pub contenu: String,
    pub lignes: u32,
    /// Lignes laissées de côté (champ obligatoire vide).
    pub ecarts: Vec<LigneEcart>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LigneEcart {
    pub numero: i32,
    pub statut: String,
    pub motif: String,
    pub personne: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TotalMois {
    /// `AAAA-MM`, ou l'année scolaire quand la reprise n'a pas de date.
    pub mois: String,
    pub lignes: i64,
    pub personnes: i64,
    pub nombre: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LotRepriseDto {
    pub id: Uuid,
    pub domaine: String,
    pub source: String,
    pub nom_fichier: String,
    pub statut: String,
    pub pretes: i32,
    pub ecarts: i32,
    pub doublons: i32,
    pub cree_le: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RapportLot {
    pub lot: LotRepriseDto,
    /// 500 premières lignes écartées (le compte complet est dans `lot`).
    pub lignes: Vec<LigneEcart>,
    pub totaux: Vec<TotalMois>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LigneHistorique {
    pub domaine: String,
    pub source: String,
    pub date_debut: Option<String>,
    pub date_fin: Option<String>,
    pub annee: Option<String>,
    pub periode: Option<String>,
    pub libelle: Option<String>,
    pub valeur: Option<String>,
    pub detail: Option<String>,
    pub nombre: Option<f64>,
}

/// Une ligne prête ou reprise d'un lot, avec la personne retrouvée dans ScolIA.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LigneLot {
    pub numero: i32,
    pub personne: String,
    pub donnee: LigneHistorique,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EcartAbsence {
    pub eleve_id: Uuid,
    pub eleve: String,
    pub jour: String,
    /// `fichier_seul` ou `scolia_seul`.
    pub cote: String,
}

/// Comparaison des absences reprises avec l'appel fait dans ScolIA, sur la période du fichier.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ComparaisonAbsences {
    pub du: Option<String>,
    pub au: Option<String>,
    pub concordantes: i64,
    /// Tous les écarts ; `ecarts` n'en montre que 2 000.
    #[serde(default)]
    pub total: i64,
    pub ecarts: Vec<EcartAbsence>,
}

// ───────────────────────── Modèles de tableurs (MSE-166) ─────────────────────────

/// Titre de colonne du modèle : le premier titre reconnu, avec majuscule, pour que la proposition de colonnes le retrouve.
pub fn titre_modele(c: &Champ) -> String {
    let t = c.synonymes.first().copied().unwrap_or(c.code);
    let mut lettres = t.chars();
    match lettres.next() {
        Some(p) => p.to_uppercase().chain(lettres).collect(),
        None => String::new(),
    }
}

fn cellule_modele(v: &str) -> String {
    if v.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", v.replace('"', "\"\""))
    } else {
        v.to_string()
    }
}

/// Le tableur à remplir : la ligne de titres seule (aucune donnée d'exemple qui pourrait être reprise par erreur).
pub fn modele_csv(d: &Domaine) -> String {
    let titres: Vec<String> = d
        .champs
        .iter()
        .map(|c| cellule_modele(&titre_modele(c)))
        .collect();
    format!("{}\n", titres.join(";"))
}

/// Le dictionnaire du modèle : ce que veut dire chaque colonne, si elle est obligatoire et sous quelle forme l'écrire.
pub fn dictionnaire_csv(d: &Domaine) -> String {
    let mut s = String::from("Colonne;Signification;Obligatoire;Forme;Autres titres reconnus\n");
    for c in d.champs {
        let forme = match c.genre {
            Genre::Texte => "Texte",
            Genre::Date => "Date jj/mm/aaaa",
            Genre::Nombre => "Nombre (12,5)",
        };
        let autres = c
            .synonymes
            .iter()
            .skip(1)
            .copied()
            .collect::<Vec<_>>()
            .join(", ");
        s.push_str(&format!(
            "{};{};{};{};{}\n",
            cellule_modele(&titre_modele(c)),
            cellule_modele(c.libelle),
            if c.obligatoire { "oui" } else { "non" },
            forme,
            cellule_modele(&autres),
        ));
    }
    s
}
