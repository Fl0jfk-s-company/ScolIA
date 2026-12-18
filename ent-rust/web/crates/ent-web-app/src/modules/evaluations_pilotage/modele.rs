//! Logique d'écran pure du pilotage des évaluations (sans Leptos ni réseau), testée en natif.
//!
//! Aucune règle métier ici : qui voit quoi (direction, professeur, professeur principal), l'anonymat des autres
//! groupes, les seuils d'effectif, les moyennes et les écarts sont calculés par le serveur (moteur unique). L'écran
//! met en forme, prépare les corps et les fenêtres, et refuse seulement ce que le serveur refuserait. **Des
//! statistiques, jamais un classement** (R-V44) : l'écran n'ajoute ni tri par valeur ni rang ; l'ordre est celui du
//! serveur (libellés).

use chrono::{Duration, NaiveDate};
use ent_types::evaluations_v10::{
    AxeStatistiques, CreerCommuneBody, StatsDto, CHARGE_MAX_JOURS, NON_PUBLIEE_JOURS_MAX,
    NON_PUBLIEE_JOURS_MIN,
};

/// Millièmes de point → texte « 12,5 » (dixième de point, virgule française, arrondi au plus proche).
pub fn points(m: i64) -> String {
    let negatif = m < 0;
    let dixiemes = (m.abs() + 50) / 100;
    let texte = format!("{},{}", dixiemes / 10, dixiemes % 10);
    if negatif && dixiemes != 0 {
        format!("−{texte}")
    } else {
        texte
    }
}

/// Écart signé : « +1,2 », « −0,8 », « 0,0 ».
pub fn ecart(m: i64) -> String {
    let t = points(m);
    if m > 0 && !t.starts_with('−') && t != "0,0" {
        format!("+{t}")
    } else {
        t
    }
}

/// Phrase lue pour un écart (le signe seul ne suffit pas à un lecteur d'écran).
pub fn phrase_ecart(m: Option<i64>) -> String {
    match m {
        None => "Écart indisponible".to_string(),
        Some(v) if points(v) == "0,0" => "Examen et contrôle continu au même niveau".to_string(),
        Some(v) if v > 0 => format!("L'examen est plus haut de {} point(s)", points(v)),
        Some(v) => format!("L'examen est plus bas de {} point(s)", points(-v)),
    }
}

pub fn moyenne(s: &Option<StatsDto>) -> String {
    s.as_ref().map_or("—".to_string(), |s| points(s.moyenne_m))
}

pub fn mediane(s: &Option<StatsDto>) -> String {
    s.as_ref().map_or("—".to_string(), |s| points(s.mediane_m))
}

pub fn extremes(s: &Option<StatsDto>) -> String {
    s.as_ref().map_or("—".to_string(), |s| {
        format!("{} à {}", points(s.min_m), points(s.max_m))
    })
}

pub fn effectif(s: &Option<StatsDto>) -> String {
    s.as_ref()
        .map_or("0".to_string(), |s| s.effectif.to_string())
}

/// Part en millièmes (1 000 = tout) → « 12,5 % ».
pub fn pourcentage(part_m: i64) -> String {
    // 1 000 millièmes = 100 % : le millième est déjà le dixième de pour cent.
    format!("{},{} %", part_m / 10, part_m % 10)
}

pub const AXES: [(AxeStatistiques, &str); 4] = [
    (AxeStatistiques::Matiere, "Par matière"),
    (AxeStatistiques::Classe, "Par classe"),
    (AxeStatistiques::Niveau, "Par niveau"),
    (AxeStatistiques::Professeur, "Par professeur"),
];

pub fn axe_depuis_code(code: &str) -> AxeStatistiques {
    AXES.iter()
        .find(|(a, _)| a.as_str() == code)
        .map_or(AxeStatistiques::Matiere, |(a, _)| *a)
}

pub fn libelle_vue_journal(vue: &str) -> String {
    match vue {
        "statistiques" => "Statistiques de période",
        "natures" => "Répartition par nature",
        "harmonisation" => "Harmonisation d'un niveau",
        "commune" => "Comparaison d'une évaluation commune",
        "ecarts_examen" => "Écarts à l'examen blanc",
        autre => return autre.to_string(),
    }
    .to_string()
}

pub fn libelle_axe(axe: &str) -> String {
    AXES.iter()
        .find(|(a, _)| a.as_str() == axe)
        .map(|(_, l)| l.to_lowercase())
        .unwrap_or_else(|| axe.to_string())
}

// ── Évaluation commune ─────────────────────────────────────────────────────────────────────────────────────────

pub const LIBELLE_COMMUNE_MAX: usize = 120;

/// Saisie de la création d'une évaluation commune. Le barème est saisi en points (« 20 », « 10,5 »).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieCommune {
    pub libelle: String,
    pub date: String,
    pub bareme: String,
    pub examen_blanc: bool,
}

/// Lit un nombre de points saisi (« 20 », « 10,5 », « 10.5 ») en millièmes ; strictement positif, 3 décimales au plus.
pub fn bareme_en_milliemes(texte: &str) -> Result<i64, &'static str> {
    let t = texte.trim().replace(',', ".");
    if t.is_empty() {
        return Err("Indiquez le barème (par exemple 20).");
    }
    let (entier, decimales) = t.split_once('.').unwrap_or((&t, ""));
    if entier.is_empty()
        || !entier.chars().all(|c| c.is_ascii_digit())
        || !decimales.chars().all(|c| c.is_ascii_digit())
        || decimales.len() > 3
        || entier.len() > 4
    {
        return Err("Le barème doit être un nombre de points (par exemple 20 ou 10,5).");
    }
    let e: i64 = entier.parse().map_err(|_| "Barème illisible.")?;
    let mut d: i64 = if decimales.is_empty() {
        0
    } else {
        decimales.parse().map_err(|_| "Barème illisible.")?
    };
    for _ in decimales.len()..3 {
        d *= 10;
    }
    let m = e * 1000 + d;
    if m == 0 {
        return Err("Le barème doit être supérieur à zéro.");
    }
    Ok(m)
}

/// Contrôle local puis corps de création. Aucune évaluation n'est rattachée à la création : le rattachement se fait
/// ensuite, évaluation par évaluation, par le serveur qui vérifie date, barème et unicité par cours.
pub fn corps_commune(s: &SaisieCommune) -> Result<CreerCommuneBody, String> {
    let libelle = s.libelle.trim();
    if libelle.is_empty() {
        return Err(
            "Donnez un nom à l'évaluation commune (par exemple « Bac blanc de français »).".into(),
        );
    }
    if libelle.chars().count() > LIBELLE_COMMUNE_MAX {
        return Err("Le nom est trop long (120 caractères au plus).".into());
    }
    let date_eval = NaiveDate::parse_from_str(s.date.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez la date de l'évaluation.".to_string())?;
    let bareme_m = bareme_en_milliemes(&s.bareme).map_err(String::from)?;
    Ok(CreerCommuneBody {
        libelle: libelle.to_string(),
        date_eval,
        bareme_m,
        examen_blanc: s.examen_blanc,
        evaluations: Vec::new(),
    })
}

// ── Charge et retards ───────────────────────────────────────────────────────────────────────────────────────────

/// Fenêtre de charge : du ≤ au, 120 jours au plus (le serveur refuse au-delà).
pub fn fenetre_charge(du: &str, au: &str) -> Result<(NaiveDate, NaiveDate), String> {
    let d = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de début illisible.".to_string())?;
    let a = NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d")
        .map_err(|_| "Date de fin illisible.".to_string())?;
    if a < d {
        return Err("La fin doit être après le début.".into());
    }
    if (a - d).num_days() + 1 > CHARGE_MAX_JOURS {
        return Err(format!(
            "La fenêtre ne peut pas dépasser {CHARGE_MAX_JOURS} jours."
        ));
    }
    Ok((d, a))
}

/// Fenêtre proposée par défaut : aujourd'hui et les huit semaines suivantes (< 120 jours).
pub fn fenetre_par_defaut(jour: NaiveDate) -> (NaiveDate, NaiveDate) {
    (jour, jour + Duration::days(8 * 7 - 1))
}

/// Délai des évaluations non publiées : vide = délai de l'établissement (le serveur le choisit).
pub fn delai_non_publiees(texte: &str) -> Result<Option<i64>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<i64>() {
        Ok(n) if (NON_PUBLIEE_JOURS_MIN..=NON_PUBLIEE_JOURS_MAX).contains(&n) => Ok(Some(n)),
        _ => Err(format!(
            "Le délai est un nombre de jours entre {NON_PUBLIEE_JOURS_MIN} et {NON_PUBLIEE_JOURS_MAX}."
        )),
    }
}

/// Phrase du retard d'une évaluation non publiée : un fait, sans reproche.
pub fn phrase_retard(jours: i64, saisis: i64, correction: bool, programmee: bool) -> String {
    let etat = if programmee {
        "publication programmée"
    } else if correction {
        "en cours de correction"
    } else if saisis == 0 {
        "aucun résultat saisi"
    } else {
        "résultats saisis, pas encore publiés"
    };
    format!("{jours} jour(s) depuis la date de l'évaluation · {saisis} résultat(s) · {etat}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stats(m: i64) -> Option<StatsDto> {
        Some(StatsDto {
            effectif: 24,
            moyenne_m: m,
            mediane_m: m,
            min_m: 4000,
            max_m: 18500,
        })
    }

    #[test]
    fn les_points_sont_arrondis_au_dixieme_avec_la_virgule() {
        assert_eq!(points(12_500), "12,5");
        assert_eq!(points(12_449), "12,4");
        assert_eq!(points(12_450), "12,5");
        assert_eq!(points(20_000), "20,0");
        assert_eq!(points(0), "0,0");
        assert_eq!(points(-800), "−0,8");
        assert_eq!(points(-10), "0,0");
    }

    #[test]
    fn les_ecarts_portent_leur_signe_et_se_disent() {
        assert_eq!(ecart(1_200), "+1,2");
        assert_eq!(ecart(-800), "−0,8");
        assert_eq!(ecart(0), "0,0");
        assert_eq!(ecart(20), "0,0");
        assert!(phrase_ecart(Some(-800)).contains("plus bas de 0,8"));
        assert!(phrase_ecart(Some(1500)).contains("plus haut de 1,5"));
        assert!(phrase_ecart(Some(10)).contains("même niveau"));
        assert_eq!(phrase_ecart(None), "Écart indisponible");
    }

    #[test]
    fn statistiques_absentes_sont_un_tiret() {
        assert_eq!(moyenne(&None), "—");
        assert_eq!(mediane(&None), "—");
        assert_eq!(extremes(&None), "—");
        assert_eq!(effectif(&None), "0");
        assert_eq!(moyenne(&stats(11_250)), "11,3");
        assert_eq!(extremes(&stats(11_250)), "4,0 à 18,5");
    }

    #[test]
    fn la_part_des_coefficients_est_un_pourcentage() {
        assert_eq!(pourcentage(1000), "100,0 %");
        assert_eq!(pourcentage(333), "33,3 %");
        assert_eq!(pourcentage(0), "0,0 %");
    }

    #[test]
    fn les_axes_ont_un_code_serveur_et_un_repli() {
        assert_eq!(axe_depuis_code("classe"), AxeStatistiques::Classe);
        assert_eq!(axe_depuis_code("professeur"), AxeStatistiques::Professeur);
        assert_eq!(axe_depuis_code("n'importe quoi"), AxeStatistiques::Matiere);
        // L'axe « cours » est imposé au professeur par le serveur : il n'est pas proposé.
        assert!(AXES.iter().all(|(a, _)| *a != AxeStatistiques::Cours));
        assert_eq!(libelle_axe("niveau"), "par niveau");
    }

    #[test]
    fn le_bareme_se_lit_en_milliemes() {
        assert_eq!(bareme_en_milliemes("20"), Ok(20_000));
        assert_eq!(bareme_en_milliemes(" 10,5 "), Ok(10_500));
        assert_eq!(bareme_en_milliemes("10.25"), Ok(10_250));
        assert_eq!(bareme_en_milliemes("0,001"), Ok(1));
        assert!(bareme_en_milliemes("").is_err());
        assert!(bareme_en_milliemes("0").is_err());
        assert!(bareme_en_milliemes("-5").is_err());
        assert!(bareme_en_milliemes("abc").is_err());
        assert!(bareme_en_milliemes("1,2345").is_err());
        assert!(bareme_en_milliemes(",5").is_err());
        assert!(bareme_en_milliemes("12345").is_err());
    }

    #[test]
    fn la_commune_se_cree_sans_evaluation() {
        let s = SaisieCommune {
            libelle: "  Bac blanc de français ".into(),
            date: "2027-02-10".into(),
            bareme: "20".into(),
            examen_blanc: true,
        };
        let b = corps_commune(&s).unwrap();
        assert_eq!(b.libelle, "Bac blanc de français");
        assert_eq!(b.bareme_m, 20_000);
        assert!(b.examen_blanc && b.evaluations.is_empty());
        let mut sans_nom = s.clone();
        sans_nom.libelle = "  ".into();
        assert!(corps_commune(&sans_nom).is_err());
        let mut sans_date = s.clone();
        sans_date.date = String::new();
        assert!(corps_commune(&sans_date).is_err());
        let mut long = s.clone();
        long.libelle = "x".repeat(LIBELLE_COMMUNE_MAX + 1);
        assert!(corps_commune(&long).is_err());
        let mut bareme = s;
        bareme.bareme = "zéro".into();
        assert!(corps_commune(&bareme).is_err());
    }

    #[test]
    fn la_fenetre_de_charge_est_bornee() {
        let (d, a) = fenetre_charge("2027-01-04", "2027-02-28").unwrap();
        assert_eq!((a - d).num_days(), 55);
        assert!(fenetre_charge("2027-02-28", "2027-01-04").is_err());
        assert!(fenetre_charge("2027-01-01", "2027-06-01").is_err());
        assert!(fenetre_charge("n", "2027-06-01").is_err());
        // Exactement 120 jours passe, 121 non.
        assert!(fenetre_charge("2027-01-01", "2027-04-30").is_ok());
        assert!(fenetre_charge("2027-01-01", "2027-05-01").is_err());
        let (d, a) = fenetre_par_defaut(NaiveDate::from_ymd_opt(2027, 1, 4).unwrap());
        assert!(fenetre_charge(&d.to_string(), &a.to_string()).is_ok());
    }

    #[test]
    fn le_delai_des_non_publiees() {
        assert_eq!(delai_non_publiees(""), Ok(None));
        assert_eq!(delai_non_publiees(" 21 "), Ok(Some(21)));
        assert!(delai_non_publiees("0").is_err());
        assert!(delai_non_publiees("121").is_err());
        assert!(delai_non_publiees("trois").is_err());
        assert!(phrase_retard(18, 0, false, false).contains("aucun résultat"));
        assert!(phrase_retard(18, 12, true, false).contains("correction"));
        assert!(phrase_retard(18, 12, false, true).contains("programmée"));
        assert!(phrase_retard(18, 12, false, false).contains("pas encore publiés"));
    }

    #[test]
    fn libelles_du_journal() {
        assert_eq!(libelle_vue_journal("natures"), "Répartition par nature");
        assert_eq!(libelle_vue_journal("autre_vue"), "autre_vue");
    }
}
