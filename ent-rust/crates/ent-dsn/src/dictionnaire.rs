//! Dictionnaire des rubriques écrites par ce lot. **Seul endroit** où figurent numéros, formats et obligations : toute correction
//! issue de la recette (DSN-Val, plateforme éditeurs, RR-32 et RR-33) se fait ici.
//!
//! [NV] Les blocs 20, 22, 23, 50 (PAS), 60, 62 et les natures de signalement ont été recoupés avec des guides officiels ou
//! d'organismes (net-entreprises, MSA, Agirc-Arrco) ; le reste, les longueurs et les listes de codes n'ont pas été relus dans le
//! cahier technique en vigueur. Le lot RH17a n'est pas recetté tant que DSN-Val n'a pas accepté un mois fictif complet (K-RH4).

/// Format d'une valeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Texte de 1 à `n` caractères.
    Texte(usize),
    /// Chiffres seulement, de 1 à `n`.
    Chiffres(usize),
    /// Chiffres seulement, exactement `n`.
    ChiffresExact(usize),
    /// Date `jjmmaaaa`.
    Date,
    /// Décimal à deux chiffres après le point, signe possible.
    Decimal,
    /// Un code parmi une liste.
    Code(&'static [&'static str]),
    Siren,
    Nic,
    /// NIR tel que déclaré : 13 caractères, sans la clé (département 2A ou 2B possible).
    Nir,
}

#[derive(Debug, Clone, Copy)]
pub struct Rubrique {
    pub numero: &'static str,
    pub libelle: &'static str,
    pub format: Format,
    pub obligatoire: bool,
}

const fn r(
    numero: &'static str,
    libelle: &'static str,
    format: Format,
    obligatoire: bool,
) -> Rubrique {
    Rubrique {
        numero,
        libelle,
        format,
        obligatoire,
    }
}

/// Blocs dans l'ordre d'écriture, avec leur bloc parent et leur cardinalité minimale et maximale (0 = illimité).
#[derive(Debug, Clone, Copy)]
pub struct Bloc {
    pub nom: &'static str,
    pub libelle: &'static str,
    pub parent: Option<&'static str>,
    pub min: usize,
    pub max: usize,
}

pub const BLOCS: &[Bloc] = &[
    Bloc {
        nom: "S10.G00.00",
        libelle: "envoi",
        parent: None,
        min: 1,
        max: 1,
    },
    Bloc {
        nom: "S10.G00.01",
        libelle: "émetteur",
        parent: Some("S10.G00.00"),
        min: 1,
        max: 1,
    },
    Bloc {
        nom: "S10.G00.02",
        libelle: "contact émetteur",
        parent: Some("S10.G00.01"),
        min: 1,
        max: 0,
    },
    Bloc {
        nom: "S20.G00.05",
        libelle: "déclaration",
        parent: None,
        min: 1,
        max: 1,
    },
    Bloc {
        nom: "S21.G00.06",
        libelle: "entreprise",
        parent: Some("S20.G00.05"),
        min: 1,
        max: 1,
    },
    Bloc {
        nom: "S21.G00.11",
        libelle: "établissement",
        parent: Some("S21.G00.06"),
        min: 1,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.20",
        libelle: "versement organisme",
        parent: Some("S21.G00.11"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.22",
        libelle: "bordereau de cotisation",
        parent: Some("S21.G00.20"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.23",
        libelle: "cotisation agrégée",
        parent: Some("S21.G00.22"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.30",
        libelle: "individu",
        parent: Some("S21.G00.11"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.40",
        libelle: "contrat",
        parent: Some("S21.G00.30"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.78",
        libelle: "base assujettie",
        parent: Some("S21.G00.40"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.81",
        libelle: "cotisation individuelle",
        parent: Some("S21.G00.40"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.60",
        libelle: "arrêt de travail",
        parent: Some("S21.G00.40"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.62",
        libelle: "fin du contrat",
        parent: Some("S21.G00.40"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.50",
        libelle: "versement individu",
        parent: Some("S21.G00.30"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S21.G00.51",
        libelle: "rémunération",
        parent: Some("S21.G00.50"),
        min: 0,
        max: 0,
    },
    Bloc {
        nom: "S90.G00.90",
        libelle: "total de l'envoi",
        parent: None,
        min: 1,
        max: 1,
    },
];

const OUI_NON_01_02: &[&str] = &["01", "02"];
const NATURE_DECLARATION: &[&str] = &["01", "04", "05", "07"];
const TYPE_DECLARATION: &[&str] = &["01", "02", "03"];
const NORMES: &[&str] = &["P26V01", "P27V01"];
const SEXE: &[&str] = &["01", "02"];
const NATURE_CONTRAT: &[&str] = &[
    "01", "02", "03", "07", "08", "09", "10", "29", "32", "50", "60", "70", "80", "81", "82", "89",
    "90",
];
const MODALITE_TEMPS: &[&str] = &["10", "20", "21"];
const MOTIF_ARRET: &[&str] = &[
    "01", "02", "03", "04", "05", "06", "07", "09", "15", "16", "17", "18", "99",
];
const UNITE_QUOTITE: &[&str] = &["10", "20", "21", "30", "31", "32"];

pub const RUBRIQUES: &[Rubrique] = &[
    r("S10.G00.00.001", "nom du logiciel", Format::Texte(20), true),
    r(
        "S10.G00.00.002",
        "nom de l'éditeur",
        Format::Texte(100),
        true,
    ),
    r(
        "S10.G00.00.003",
        "numéro de version",
        Format::Texte(20),
        true,
    ),
    r(
        "S10.G00.00.005",
        "code envoi (01 test, 02 réel)",
        Format::Code(OUI_NON_01_02),
        true,
    ),
    r("S10.G00.00.006", "norme", Format::Code(NORMES), true),
    r(
        "S10.G00.00.007",
        "point de dépôt",
        Format::Code(OUI_NON_01_02),
        true,
    ),
    r(
        "S10.G00.00.008",
        "type d'envoi",
        Format::Code(OUI_NON_01_02),
        true,
    ),
    r("S10.G00.01.001", "SIREN de l'émetteur", Format::Siren, true),
    r("S10.G00.01.002", "NIC de l'émetteur", Format::Nic, true),
    r(
        "S10.G00.01.003",
        "raison sociale de l'émetteur",
        Format::Texte(80),
        true,
    ),
    r(
        "S10.G00.01.004",
        "voie de l'émetteur",
        Format::Texte(120),
        true,
    ),
    r(
        "S10.G00.01.005",
        "code postal de l'émetteur",
        Format::ChiffresExact(5),
        true,
    ),
    r(
        "S10.G00.01.006",
        "localité de l'émetteur",
        Format::Texte(80),
        true,
    ),
    r(
        "S10.G00.02.001",
        "code civilité du contact",
        Format::ChiffresExact(2),
        true,
    ),
    r("S10.G00.02.002", "nom du contact", Format::Texte(80), true),
    r(
        "S10.G00.02.004",
        "courriel du contact",
        Format::Texte(100),
        true,
    ),
    r(
        "S20.G00.05.001",
        "nature de la déclaration",
        Format::Code(NATURE_DECLARATION),
        true,
    ),
    r(
        "S20.G00.05.002",
        "type de la déclaration",
        Format::Code(TYPE_DECLARATION),
        true,
    ),
    r(
        "S20.G00.05.003",
        "fraction de la déclaration",
        Format::Code(&["11"]),
        true,
    ),
    r(
        "S20.G00.05.004",
        "ordre de la déclaration",
        Format::Chiffres(2),
        true,
    ),
    r(
        "S20.G00.05.005",
        "mois principal déclaré",
        Format::Date,
        true,
    ),
    r(
        "S20.G00.05.007",
        "date de constitution du fichier",
        Format::Date,
        true,
    ),
    r(
        "S20.G00.05.008",
        "champ de la déclaration",
        Format::ChiffresExact(2),
        true,
    ),
    r(
        "S20.G00.05.010",
        "devise de la déclaration",
        Format::Code(&["01"]),
        true,
    ),
    r(
        "S21.G00.06.001",
        "SIREN de l'entreprise",
        Format::Siren,
        true,
    ),
    r("S21.G00.06.002", "NIC du siège", Format::Nic, true),
    r(
        "S21.G00.11.001",
        "NIC de l'établissement",
        Format::Nic,
        true,
    ),
    r("S21.G00.11.002", "code activité", Format::Texte(6), true),
    r(
        "S21.G00.11.003",
        "voie de l'établissement",
        Format::Texte(120),
        true,
    ),
    r(
        "S21.G00.11.004",
        "code postal de l'établissement",
        Format::ChiffresExact(5),
        true,
    ),
    r(
        "S21.G00.11.005",
        "localité de l'établissement",
        Format::Texte(80),
        true,
    ),
    r(
        "S21.G00.20.001",
        "identifiant de l'organisme",
        Format::Texte(14),
        true,
    ),
    r(
        "S21.G00.20.002",
        "entité d'affectation des opérations",
        Format::Texte(14),
        false,
    ),
    r("S21.G00.20.003", "BIC", Format::Texte(11), false),
    r("S21.G00.20.004", "IBAN", Format::Texte(34), false),
    r(
        "S21.G00.20.005",
        "montant du versement",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.22.001",
        "identifiant de l'organisme du bordereau",
        Format::Texte(14),
        true,
    ),
    r(
        "S21.G00.22.002",
        "entité d'affectation du bordereau",
        Format::Texte(14),
        false,
    ),
    r(
        "S21.G00.22.003",
        "début de période du bordereau",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.22.004",
        "fin de période du bordereau",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.22.005",
        "montant du bordereau",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.23.001",
        "code de cotisation agrégée",
        Format::ChiffresExact(3),
        true,
    ),
    r(
        "S21.G00.23.002",
        "qualifiant d'assiette",
        Format::Chiffres(3),
        true,
    ),
    r("S21.G00.23.003", "taux agrégé", Format::Decimal, false),
    r("S21.G00.23.004", "assiette agrégée", Format::Decimal, true),
    r("S21.G00.23.005", "montant agrégé", Format::Decimal, true),
    r("S21.G00.30.001", "NIR", Format::Nir, true),
    r("S21.G00.30.002", "nom de famille", Format::Texte(80), true),
    r("S21.G00.30.004", "prénoms", Format::Texte(80), true),
    r("S21.G00.30.005", "sexe", Format::Code(SEXE), true),
    r("S21.G00.30.006", "date de naissance", Format::Date, true),
    r(
        "S21.G00.30.007",
        "lieu de naissance",
        Format::Texte(30),
        true,
    ),
    r(
        "S21.G00.30.008",
        "voie du salarié",
        Format::Texte(120),
        false,
    ),
    r(
        "S21.G00.30.009",
        "code postal du salarié",
        Format::ChiffresExact(5),
        false,
    ),
    r(
        "S21.G00.30.010",
        "localité du salarié",
        Format::Texte(80),
        false,
    ),
    r(
        "S21.G00.40.001",
        "date de début du contrat",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.40.002",
        "statut conventionnel",
        Format::ChiffresExact(2),
        true,
    ),
    r(
        "S21.G00.40.003",
        "statut catégoriel retraite complémentaire",
        Format::ChiffresExact(2),
        true,
    ),
    r("S21.G00.40.004", "code PCS-ESE", Format::Texte(6), true),
    r(
        "S21.G00.40.006",
        "libellé de l'emploi",
        Format::Texte(120),
        true,
    ),
    r(
        "S21.G00.40.007",
        "nature du contrat",
        Format::Code(NATURE_CONTRAT),
        true,
    ),
    r(
        "S21.G00.40.009",
        "numéro du contrat",
        Format::Texte(20),
        true,
    ),
    r(
        "S21.G00.40.010",
        "date de fin prévisionnelle",
        Format::Date,
        false,
    ),
    r(
        "S21.G00.40.011",
        "unité de mesure de la quotité",
        Format::Code(UNITE_QUOTITE),
        true,
    ),
    r(
        "S21.G00.40.012",
        "quotité de référence",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.40.013",
        "quotité du contrat",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.40.014",
        "modalité d'exercice du temps de travail",
        Format::Code(MODALITE_TEMPS),
        true,
    ),
    r(
        "S21.G00.40.017",
        "convention collective (IDCC)",
        Format::ChiffresExact(4),
        true,
    ),
    r(
        "S21.G00.40.018",
        "régime maladie",
        Format::ChiffresExact(3),
        true,
    ),
    r(
        "S21.G00.40.020",
        "régime vieillesse",
        Format::ChiffresExact(3),
        true,
    ),
    r(
        "S21.G00.78.001",
        "code de base assujettie",
        Format::ChiffresExact(2),
        true,
    ),
    r(
        "S21.G00.78.002",
        "début de période de la base",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.78.003",
        "fin de période de la base",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.78.004",
        "montant de la base",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.78.005",
        "numéro du contrat de la base",
        Format::Texte(20),
        true,
    ),
    r(
        "S21.G00.81.001",
        "code de cotisation",
        Format::ChiffresExact(3),
        true,
    ),
    r(
        "S21.G00.81.002",
        "identifiant de l'organisme",
        Format::Texte(14),
        true,
    ),
    r(
        "S21.G00.81.003",
        "assiette de la cotisation",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.81.004",
        "montant de la cotisation",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.81.005",
        "taux de la cotisation",
        Format::Decimal,
        false,
    ),
    r(
        "S21.G00.81.006",
        "numéro du contrat de la cotisation",
        Format::Texte(20),
        true,
    ),
    r(
        "S21.G00.60.001",
        "motif de l'arrêt de travail",
        Format::Code(MOTIF_ARRET),
        true,
    ),
    r(
        "S21.G00.60.002",
        "dernier jour travaillé",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.60.003",
        "fin prévisionnelle de l'arrêt",
        Format::Date,
        false,
    ),
    r(
        "S21.G00.60.004",
        "subrogation",
        Format::Code(OUI_NON_01_02),
        true,
    ),
    r("S21.G00.60.010", "date de la reprise", Format::Date, false),
    r(
        "S21.G00.60.011",
        "motif de la reprise",
        Format::Code(OUI_NON_01_02),
        false,
    ),
    r(
        "S21.G00.62.001",
        "date de fin du contrat",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.62.002",
        "motif de rupture",
        Format::ChiffresExact(3),
        true,
    ),
    r(
        "S21.G00.62.006",
        "dernier jour travaillé et payé",
        Format::Date,
        false,
    ),
    r("S21.G00.50.001", "date du versement", Format::Date, true),
    r(
        "S21.G00.50.002",
        "rémunération nette fiscale",
        Format::Decimal,
        true,
    ),
    r(
        "S21.G00.50.003",
        "numéro du versement",
        Format::Chiffres(3),
        true,
    ),
    r("S21.G00.50.004", "net versé", Format::Decimal, true),
    r("S21.G00.50.006", "taux du PAS", Format::Decimal, false),
    r(
        "S21.G00.50.007",
        "type du taux du PAS",
        Format::ChiffresExact(2),
        false,
    ),
    r("S21.G00.50.009", "montant du PAS", Format::Decimal, false),
    r(
        "S21.G00.51.001",
        "début de période de rémunération",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.51.002",
        "fin de période de rémunération",
        Format::Date,
        true,
    ),
    r(
        "S21.G00.51.010",
        "numéro du contrat de la rémunération",
        Format::Texte(20),
        true,
    ),
    r(
        "S21.G00.51.011",
        "type de rémunération",
        Format::ChiffresExact(3),
        true,
    ),
    r(
        "S21.G00.51.013",
        "montant de la rémunération",
        Format::Decimal,
        true,
    ),
    r(
        "S90.G00.90.001",
        "nombre total de rubriques de l'envoi",
        Format::Chiffres(9),
        true,
    ),
    r(
        "S90.G00.90.002",
        "nombre de déclarations de l'envoi",
        Format::Chiffres(4),
        true,
    ),
];

pub fn rubrique(numero: &str) -> Option<&'static Rubrique> {
    RUBRIQUES.iter().find(|r| r.numero == numero)
}

pub fn bloc(nom: &str) -> Option<&'static Bloc> {
    BLOCS.iter().find(|b| b.nom == nom)
}

/// Bloc d'une rubrique : les dix premiers caractères (`S21.G00.40`).
pub fn bloc_de(numero: &str) -> &str {
    numero.get(..10).unwrap_or(numero)
}
