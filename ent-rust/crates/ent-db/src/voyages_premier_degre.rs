//! Socle 42, lot V8a (suite) : règles pures du premier degré (conception 42 §5.3, §5.6, §8.2).
//!
//! Module **sans base de données** et sans horloge : tout est passé en paramètre, les jours sont des **jours calendaires**
//! (dates civiles Europe/Paris, jamais UTC), ce qui rend chaque règle testable à plat.
//!
//! * **Taux d'encadrement** (§5.6) : au moins 2 adultes dont un enseignant ; maternelle 2 jusqu'à 16 élèves puis +1 par tranche
//!   (entamée) de 8 ; élémentaire sans nuitée 2 jusqu'à 30 puis +1 par 15 ; élémentaire en voyage 2 jusqu'à 24 puis +1 par 12.
//!   Classe mixte = taux de la maternelle ; sortie école-collège du cycle 3 = taux de l'élémentaire. Exception : sortie de
//!   proximité d'une demi-journée au plus (le taux n'est alors qu'un avertissement).
//! * **Délais** (§5.3) : le directeur autorise une sortie sans nuitée au moins 3 jours avant, 15 jours pour un pays frontalier ;
//!   un voyage relève de l'IEN : dossier 4 semaines avant (France) ou 6 semaines (étranger), réponse au plus tard 15 jours
//!   (France) ou 4 semaines (étranger) avant.
//! * **Pays frontaliers** : liste dans le code (frontières terrestres de la France métropolitaine).

use chrono::{DateTime, Duration, NaiveDate, Utc};
use serde::Serialize;

/// Délai du directeur pour une sortie sans nuitée : destination de proximité ou en France.
pub const DELAI_SORTIE_JOURS: i64 = 3;
/// Délai du directeur pour une sortie sans nuitée vers un pays frontalier (ou plus loin).
pub const DELAI_SORTIE_FRONTALIER_JOURS: i64 = 15;
/// Dossier de voyage à l'IEN : 4 semaines avant (France), 6 semaines avant (étranger).
pub const IEN_DEPOT_FRANCE_JOURS: i64 = 28;
pub const IEN_DEPOT_ETRANGER_JOURS: i64 = 42;
/// Réponse de l'IEN au plus tard : 15 jours avant (France), 4 semaines avant (étranger).
pub const IEN_REPONSE_FRANCE_JOURS: i64 = 15;
pub const IEN_REPONSE_ETRANGER_JOURS: i64 = 28;
/// Une « demi-journée » : même jour civil et au plus 4 h 30 de durée.
pub const DEMI_JOURNEE_MAX_MINUTES: i64 = 270;

/// Pays frontaliers de la France métropolitaine, noms normalisés (minuscules, sans accent) et codes ISO.
const PAYS_FRONTALIERS: [&str; 16] = [
    "belgique",
    "luxembourg",
    "allemagne",
    "suisse",
    "italie",
    "monaco",
    "espagne",
    "andorre",
    "be",
    "lu",
    "de",
    "ch",
    "it",
    "mc",
    "es",
    "ad",
];

fn normaliser(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' => 'e',
            'à' | 'â' | 'ä' | 'À' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// Le pays (nom français ou code ISO) borde la France métropolitaine.
pub fn est_pays_frontalier(pays: &str) -> bool {
    let n = normaliser(pays);
    PAYS_FRONTALIERS.contains(&n.as_str())
}

/// Taux applicable à un groupe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Taux {
    Maternelle,
    Elementaire,
}

/// Taux d'un groupe d'élèves d'après le rang de leurs niveaux (PS 0 … CM2 7, `domain_eleve::rang_niveau`) : un seul élève de
/// maternelle (rang 0 à 2) donne le taux de la maternelle (classe mixte) ; la sortie école-collège du cycle 3 prend celui de
/// l'élémentaire. Sans niveau connu : `None` (le taux ne se calcule pas, il est signalé).
pub fn taux_applicable(rangs: &[u8], ecole_college_cycle3: bool) -> Option<Taux> {
    if rangs.is_empty() {
        return if ecole_college_cycle3 {
            Some(Taux::Elementaire)
        } else {
            None
        };
    }
    if ecole_college_cycle3 {
        return Some(Taux::Elementaire);
    }
    if rangs.iter().any(|r| *r <= 2) {
        Some(Taux::Maternelle)
    } else {
        Some(Taux::Elementaire)
    }
}

/// Nombre d'adultes exigé (compté, enseignant compris). Aucun élève : aucune exigence.
pub fn adultes_requis(taux: Taux, avec_nuitee: bool, eleves: u32) -> u32 {
    if eleves == 0 {
        return 0;
    }
    let (seuil, tranche) = match (taux, avec_nuitee) {
        (Taux::Maternelle, _) => (16, 8),
        (Taux::Elementaire, false) => (30, 15),
        (Taux::Elementaire, true) => (24, 12),
    };
    if eleves <= seuil {
        2
    } else {
        2 + (eleves - seuil).div_ceil(tranche)
    }
}

/// Exception : sortie de proximité d'une demi-journée au plus, sans nuitée.
pub fn exception_proximite(
    destination: &str,
    avec_nuitee: bool,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
) -> bool {
    destination == "proximite"
        && !avec_nuitee
        && domain_eleve::horloge::date_paris(debut) == domain_eleve::horloge::date_paris(fin)
        && fin >= debut
        && (fin - debut) <= Duration::minutes(DEMI_JOURNEE_MAX_MINUTES)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EcartEncadrement {
    /// Le niveau des élèves est inconnu : le taux ne peut pas être calculé.
    TauxIncalculable,
    AdultesInsuffisants,
    AucunEnseignant,
}

impl EcartEncadrement {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::TauxIncalculable => "Premier degré : le niveau des élèves est inconnu, le taux d'encadrement ne peut pas être calculé.",
            Self::AdultesInsuffisants => "Premier degré : le nombre d'adultes est inférieur au taux d'encadrement.",
            Self::AucunEnseignant => "Premier degré : au moins un enseignant doit encadrer la sortie.",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Encadrement {
    pub taux: Option<Taux>,
    pub eleves: u32,
    /// Adultes comptés (responsable et encadrants ; les accompagnants non comptés sont exclus).
    pub adultes: u32,
    pub enseignants: u32,
    pub adultes_requis: u32,
    /// Sortie de proximité d'une demi-journée au plus : le taux n'est qu'un avertissement.
    pub exception_proximite: bool,
    pub ecarts: Vec<EcartEncadrement>,
}

impl Encadrement {
    pub fn conforme(&self) -> bool {
        self.ecarts.is_empty()
    }
    /// L'écart empêche la confirmation (sauf exception de proximité et réglage « avertissement »).
    pub fn bloque(&self, taux_bloquant: bool) -> bool {
        !self.conforme() && taux_bloquant && !self.exception_proximite
    }
    pub fn message(&self) -> String {
        self.ecarts
            .iter()
            .map(|e| e.libelle())
            .collect::<Vec<_>>()
            .join(" ")
            + &format!(
                " (élèves : {}, adultes comptés : {}, dont enseignants : {}, exigés : {}).",
                self.eleves, self.adultes, self.enseignants, self.adultes_requis
            )
    }
}

/// Évalue l'encadrement d'une sortie du premier degré.
pub fn evaluer_encadrement(
    rangs: &[u8],
    ecole_college_cycle3: bool,
    avec_nuitee: bool,
    eleves: u32,
    adultes: u32,
    enseignants: u32,
    exception: bool,
) -> Encadrement {
    let taux = taux_applicable(rangs, ecole_college_cycle3);
    let requis = taux.map_or(0, |t| adultes_requis(t, avec_nuitee, eleves));
    let mut ecarts = Vec::new();
    if eleves > 0 {
        if taux.is_none() {
            ecarts.push(EcartEncadrement::TauxIncalculable);
        }
        if taux.is_some() && adultes < requis {
            ecarts.push(EcartEncadrement::AdultesInsuffisants);
        }
        if enseignants == 0 {
            ecarts.push(EcartEncadrement::AucunEnseignant);
        }
    }
    Encadrement {
        taux,
        eleves,
        adultes,
        enseignants,
        adultes_requis: requis,
        exception_proximite: exception,
        ecarts,
    }
}

/// Jours calendaires entre deux dates civiles (Europe/Paris), négatif si `au` précède `du`.
pub fn jours_calendaires(du: NaiveDate, au: NaiveDate) -> i64 {
    (au - du).num_days()
}

/// La destination est un voyage hors de France (pays frontalier compris).
pub fn destination_etrangere(destination: &str) -> bool {
    matches!(destination, "frontalier" | "etranger")
}

#[derive(Debug, Clone, Serialize)]
pub struct DelaiDirecteur {
    pub minimum_jours: i64,
    pub jours_restants: i64,
    pub conforme: bool,
}

/// Délai d'autorisation par le directeur d'une sortie **sans nuitée** (3 jours, 15 jours au-delà de la frontière).
pub fn delai_directeur(
    aujourdhui: NaiveDate,
    depart: NaiveDate,
    destination: &str,
) -> DelaiDirecteur {
    let minimum_jours = if destination_etrangere(destination) {
        DELAI_SORTIE_FRONTALIER_JOURS
    } else {
        DELAI_SORTIE_JOURS
    };
    let jours_restants = jours_calendaires(aujourdhui, depart);
    DelaiDirecteur {
        minimum_jours,
        jours_restants,
        conforme: jours_restants >= minimum_jours,
    }
}

/// Suivi de l'IEN tel que saisi par la direction (derniers faits connus).
#[derive(Debug, Clone, Copy, Default)]
pub struct SuiviIen {
    pub depose_le: Option<NaiveDate>,
    /// Dernière réponse : (favorable, date).
    pub reponse: Option<(bool, NaiveDate)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EcartIen {
    DepotEnRetard,
    ReponseAttendue,
    ReponseEnRetard,
    ReponseDefavorable,
}

impl EcartIen {
    pub fn libelle(self) -> &'static str {
        match self {
            Self::DepotEnRetard => "IEN : le dossier du voyage n'a pas été déposé dans le délai (4 semaines avant en France, 6 semaines à l'étranger).",
            Self::ReponseAttendue => "IEN : la réponse de l'IEN n'est pas enregistrée.",
            Self::ReponseEnRetard => "IEN : la réponse est arrivée après l'échéance (15 jours avant en France, 4 semaines à l'étranger).",
            Self::ReponseDefavorable => "IEN : la dernière réponse de l'IEN est défavorable.",
        }
    }
    /// Un retard de l'administration ne bloque jamais : seule l'absence de réponse favorable ou un refus peut bloquer.
    pub fn bloquant_possible(self) -> bool {
        matches!(self, Self::ReponseAttendue | Self::ReponseDefavorable)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EvaluationIen {
    pub depot_limite: NaiveDate,
    pub reponse_limite: NaiveDate,
    pub ecarts: Vec<EcartIen>,
}

impl EvaluationIen {
    /// Bloque si une réponse favorable manque ou si elle est défavorable, et que le réglage le demande.
    pub fn bloque(&self, reponse_bloquante: bool) -> bool {
        reponse_bloquante && self.ecarts.iter().any(|e| e.bloquant_possible())
    }
    pub fn message(&self) -> String {
        self.ecarts
            .iter()
            .map(|e| e.libelle())
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// Suivi de l'IEN d'un voyage : échéances (jours calendaires avant le départ) et écarts.
pub fn evaluer_ien(
    aujourdhui: NaiveDate,
    depart: NaiveDate,
    destination: &str,
    suivi: SuiviIen,
) -> EvaluationIen {
    let (depot, reponse) = if destination_etrangere(destination) {
        (IEN_DEPOT_ETRANGER_JOURS, IEN_REPONSE_ETRANGER_JOURS)
    } else {
        (IEN_DEPOT_FRANCE_JOURS, IEN_REPONSE_FRANCE_JOURS)
    };
    let depot_limite = depart - Duration::days(depot);
    let reponse_limite = depart - Duration::days(reponse);
    let mut ecarts = Vec::new();
    match suivi.depose_le {
        Some(d) if d > depot_limite => ecarts.push(EcartIen::DepotEnRetard),
        None if aujourdhui > depot_limite => ecarts.push(EcartIen::DepotEnRetard),
        _ => {}
    }
    match suivi.reponse {
        None => ecarts.push(EcartIen::ReponseAttendue),
        Some((favorable, le)) => {
            if le > reponse_limite {
                ecarts.push(EcartIen::ReponseEnRetard);
            }
            if !favorable {
                ecarts.push(EcartIen::ReponseDefavorable);
            }
        }
    }
    EvaluationIen {
        depot_limite,
        reponse_limite,
        ecarts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn taux_maternelle() {
        assert_eq!(adultes_requis(Taux::Maternelle, false, 1), 2);
        assert_eq!(adultes_requis(Taux::Maternelle, false, 16), 2);
        assert_eq!(adultes_requis(Taux::Maternelle, false, 17), 3);
        assert_eq!(adultes_requis(Taux::Maternelle, true, 24), 3);
        assert_eq!(adultes_requis(Taux::Maternelle, false, 25), 4);
        assert_eq!(adultes_requis(Taux::Maternelle, false, 0), 0);
    }

    #[test]
    fn taux_elementaire() {
        assert_eq!(adultes_requis(Taux::Elementaire, false, 30), 2);
        assert_eq!(adultes_requis(Taux::Elementaire, false, 31), 3);
        assert_eq!(adultes_requis(Taux::Elementaire, false, 45), 3);
        assert_eq!(adultes_requis(Taux::Elementaire, false, 46), 4);
        assert_eq!(adultes_requis(Taux::Elementaire, true, 24), 2);
        assert_eq!(adultes_requis(Taux::Elementaire, true, 25), 3);
        assert_eq!(adultes_requis(Taux::Elementaire, true, 36), 3);
        assert_eq!(adultes_requis(Taux::Elementaire, true, 37), 4);
    }

    #[test]
    fn classe_mixte_et_cycle_3() {
        assert_eq!(taux_applicable(&[2, 3], false), Some(Taux::Maternelle));
        assert_eq!(taux_applicable(&[3, 4, 7], false), Some(Taux::Elementaire));
        assert_eq!(taux_applicable(&[6, 7], true), Some(Taux::Elementaire));
        assert_eq!(taux_applicable(&[], false), None);
    }

    #[test]
    fn encadrement_conforme_et_ecarts() {
        let e = evaluer_encadrement(&[3], false, false, 31, 3, 1, false);
        assert!(e.conforme() && !e.bloque(true));
        let e = evaluer_encadrement(&[3], false, false, 31, 2, 1, false);
        assert_eq!(e.ecarts, vec![EcartEncadrement::AdultesInsuffisants]);
        assert!(e.bloque(true) && !e.bloque(false));
        let e = evaluer_encadrement(&[3], false, false, 10, 2, 0, false);
        assert_eq!(e.ecarts, vec![EcartEncadrement::AucunEnseignant]);
        let e = evaluer_encadrement(&[], false, false, 10, 2, 1, false);
        assert_eq!(e.ecarts, vec![EcartEncadrement::TauxIncalculable]);
        // L'exception de proximité n'est qu'un avertissement.
        let e = evaluer_encadrement(&[3], false, false, 31, 1, 1, true);
        assert!(!e.conforme() && !e.bloque(true));
        assert!(e.message().contains("adultes comptés : 1"));
        // Aucun élève : rien à contrôler.
        assert!(evaluer_encadrement(&[3], false, false, 0, 0, 0, false).conforme());
    }

    #[test]
    fn exception_demi_journee() {
        let t = |h: u32, m: u32| Utc.with_ymd_and_hms(2027, 1, 12, h, m, 0).unwrap();
        assert!(exception_proximite("proximite", false, t(8, 0), t(12, 0)));
        assert!(exception_proximite("proximite", false, t(8, 0), t(12, 30)));
        assert!(!exception_proximite("proximite", false, t(8, 0), t(12, 31)));
        assert!(!exception_proximite("france", false, t(8, 0), t(10, 0)));
        assert!(!exception_proximite("proximite", true, t(8, 0), t(10, 0)));
        let lendemain = Utc.with_ymd_and_hms(2027, 1, 13, 9, 0, 0).unwrap();
        assert!(!exception_proximite(
            "proximite",
            false,
            t(14, 0),
            lendemain
        ));
        // 23 h UTC l'hiver = minuit passé à Paris : deux jours civils différents.
        let soir = Utc.with_ymd_and_hms(2027, 1, 12, 22, 30, 0).unwrap();
        let apres = Utc.with_ymd_and_hms(2027, 1, 12, 23, 30, 0).unwrap();
        assert!(!exception_proximite("proximite", false, soir, apres));
    }

    #[test]
    fn delais_du_directeur_en_jours_calendaires() {
        let depart = d(2027, 3, 10);
        assert!(delai_directeur(d(2027, 3, 7), depart, "proximite").conforme);
        assert!(!delai_directeur(d(2027, 3, 8), depart, "france").conforme);
        let r = delai_directeur(d(2027, 3, 8), depart, "france");
        assert_eq!((r.minimum_jours, r.jours_restants), (3, 2));
        assert!(delai_directeur(d(2027, 2, 23), depart, "frontalier").conforme);
        assert!(!delai_directeur(d(2027, 2, 24), depart, "frontalier").conforme);
        // Passage à l'heure d'été (28 mars 2027) : on compte des jours civils, pas des multiples de 24 h.
        assert_eq!(jours_calendaires(d(2027, 3, 26), d(2027, 3, 29)), 3);
    }

    #[test]
    fn suivi_ien() {
        let depart = d(2027, 5, 31);
        // France : dépôt au plus tard le 3 mai (28 j), réponse au plus tard le 16 mai (15 j).
        let e = evaluer_ien(d(2027, 4, 1), depart, "france", SuiviIen::default());
        assert_eq!(
            (e.depot_limite, e.reponse_limite),
            (d(2027, 5, 3), d(2027, 5, 16))
        );
        assert_eq!(e.ecarts, vec![EcartIen::ReponseAttendue]);
        assert!(e.bloque(true) && !e.bloque(false));
        let ok = SuiviIen {
            depose_le: Some(d(2027, 5, 3)),
            reponse: Some((true, d(2027, 5, 16))),
        };
        assert!(evaluer_ien(d(2027, 5, 20), depart, "france", ok)
            .ecarts
            .is_empty());
        let tard = SuiviIen {
            depose_le: Some(d(2027, 5, 4)),
            reponse: Some((true, d(2027, 5, 17))),
        };
        let e = evaluer_ien(d(2027, 5, 20), depart, "france", tard);
        assert_eq!(
            e.ecarts,
            vec![EcartIen::DepotEnRetard, EcartIen::ReponseEnRetard]
        );
        assert!(
            !e.bloque(true),
            "un retard n'est jamais bloquant, seule une réponse manquante ou défavorable l'est"
        );
        let non = SuiviIen {
            depose_le: Some(d(2027, 4, 1)),
            reponse: Some((false, d(2027, 4, 20))),
        };
        assert!(evaluer_ien(d(2027, 5, 1), depart, "france", non).bloque(true));
        // Étranger : 6 semaines (19 avril) et 4 semaines (3 mai).
        let e = evaluer_ien(d(2027, 4, 1), depart, "etranger", SuiviIen::default());
        assert_eq!(
            (e.depot_limite, e.reponse_limite),
            (d(2027, 4, 19), d(2027, 5, 3))
        );
        // Sans dépôt et échéance passée : en retard.
        let e = evaluer_ien(d(2027, 4, 20), depart, "etranger", SuiviIen::default());
        assert!(e.ecarts.contains(&EcartIen::DepotEnRetard));
    }

    #[test]
    fn pays_frontaliers() {
        for p in [
            "Belgique",
            "  allemagne ",
            "SUISSE",
            "Espagne",
            "Luxembourg",
            "Italie",
            "Monaco",
            "Andorre",
            "ch",
        ] {
            assert!(est_pays_frontalier(p), "{p}");
        }
        for p in ["Royaume-Uni", "Portugal", "Irlande", "", "Pays-Bas"] {
            assert!(!est_pays_frontalier(p), "{p}");
        }
    }
}
