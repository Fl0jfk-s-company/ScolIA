//! Logique d'écran pure des semaines A/B (sans Leptos ni réseau), testée en natif. Le serveur décide de tout (droits,
//! recalcul, étiquettes forcées retirées de la règle) ; ces fonctions préparent libellés et saisies.

use chrono::{Datelike, NaiveDate, Weekday};
use ent_types::structure_calendrier::{
    ForcerSemaineDto, RegleSemaineDto, RegleSemaineSaisieDto, SemaineDto,
};
use ent_web_ui::TonEtat;
use uuid::Uuid;

pub type ErreurChamp = (&'static str, String);

/// Modes de la règle (`alternance_continue`, `reprise_apres_vacances`).
pub const MODES: [(&str, &str); 2] = [
    (
        "alternance_continue",
        "Alternance continue (les vacances ne comptent pas)",
    ),
    (
        "reprise_apres_vacances",
        "Reprise à la première étiquette après chaque vacances",
    ),
];

pub fn libelle_mode(code: &str) -> &'static str {
    MODES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Mode inconnu")
}

pub fn date_courte(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Étiquettes séparées par des virgules ou des espaces : « A, B » → ["A", "B"].
pub fn lire_etiquettes(s: &str) -> Vec<String> {
    s.split(|c: char| c == ',' || c == ';' || c.is_whitespace())
        .map(|e| e.trim().to_uppercase())
        .filter(|e| !e.is_empty())
        .collect()
}

/// « A, B » pour préremplir le champ.
pub fn texte_etiquettes(r: &RegleSemaineDto) -> String {
    r.etiquettes.join(", ")
}

/// Règle saisie : 2 à 4 étiquettes distinctes (alphanumériques, 8 caractères au plus), un mode connu et un lundi.
pub fn composer_regle(
    annee_id: Uuid,
    etiquettes: &str,
    mode: &str,
    premiere_semaine: &str,
) -> Result<RegleSemaineSaisieDto, Vec<ErreurChamp>> {
    let mut erreurs = Vec::new();
    let e = lire_etiquettes(etiquettes);
    let mut distinctes = e.clone();
    distinctes.sort();
    distinctes.dedup();
    if !(2..=4).contains(&e.len()) {
        erreurs.push((
            "sw-etiquettes",
            "Indiquez entre 2 et 4 étiquettes (par exemple A, B).".to_string(),
        ));
    } else if distinctes.len() != e.len() {
        erreurs.push((
            "sw-etiquettes",
            "Les étiquettes doivent être différentes.".to_string(),
        ));
    } else if e
        .iter()
        .any(|x| x.chars().count() > 8 || !x.chars().all(char::is_alphanumeric))
    {
        erreurs.push((
            "sw-etiquettes",
            "Une étiquette tient en 8 lettres ou chiffres au plus.".to_string(),
        ));
    }
    if !MODES.iter().any(|(c, _)| *c == mode) {
        erreurs.push(("sw-mode", "Choisissez un mode.".to_string()));
    }
    let lundi = match NaiveDate::parse_from_str(premiere_semaine.trim(), "%Y-%m-%d") {
        Ok(d) if d.weekday() == Weekday::Mon => Some(d),
        Ok(_) => {
            erreurs.push((
                "sw-premiere",
                "La première semaine commence un lundi.".to_string(),
            ));
            None
        }
        Err(_) => {
            erreurs.push(("sw-premiere", "La date n'est pas valide.".to_string()));
            None
        }
    };
    if !erreurs.is_empty() {
        return Err(erreurs);
    }
    Ok(RegleSemaineSaisieDto {
        annee_id,
        etiquettes: e,
        mode: mode.to_string(),
        premiere_semaine: lundi.expect("vérifié"),
    })
}

/// Semaine forcée : le lundi vient de la ligne ; l'étiquette vide = semaine sans étiquette ; le motif est obligatoire.
pub fn composer_forcage(
    annee_id: Uuid,
    lundi: NaiveDate,
    etiquette: &str,
    motif: &str,
) -> Result<ForcerSemaineDto, Vec<ErreurChamp>> {
    let m = motif.trim();
    if m.is_empty() {
        return Err(vec![("sf-motif", "Le motif est obligatoire.".to_string())]);
    }
    let e = etiquette.trim();
    Ok(ForcerSemaineDto {
        annee_id,
        lundi,
        etiquette: (!e.is_empty()).then(|| e.to_string()),
        motif: m.to_string(),
    })
}

/// Étiquette affichée : la lettre, ou « — » (vacances ou hors règle).
pub fn libelle_etiquette(s: &SemaineDto) -> String {
    s.etiquette.clone().unwrap_or_else(|| "—".to_string())
}

pub fn est_forcee(s: &SemaineDto) -> bool {
    s.source == "force"
}

pub fn etat_semaine(s: &SemaineDto) -> Option<(String, TonEtat)> {
    est_forcee(s).then(|| ("Forcée".to_string(), TonEtat::Avertissement))
}

pub fn resume_semaines(n: usize, forcees: usize) -> String {
    match (n, forcees) {
        (0, _) => "Aucune semaine.".to_string(),
        (n, 0) => format!("{n} semaines."),
        (n, f) => format!(
            "{n} semaines dont {f} forcée{}.",
            if f > 1 { "s" } else { "" }
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn semaine(etiquette: Option<&str>, source: &str) -> SemaineDto {
        SemaineDto {
            lundi: d(9, 7),
            etiquette: etiquette.map(String::from),
            source: source.into(),
            motif: None,
        }
    }

    #[test]
    fn les_etiquettes_se_lisent_avec_virgules_ou_espaces() {
        assert_eq!(lire_etiquettes("a, b"), vec!["A", "B"]);
        assert_eq!(lire_etiquettes(" 1 ; 2  3 "), vec!["1", "2", "3"]);
        assert!(lire_etiquettes("  ").is_empty());
    }

    #[test]
    fn la_regle_suit_les_limites_du_serveur() {
        let a = Uuid::from_u128(1);
        let e = composer_regle(a, "A", "?", "2026-09-08").unwrap_err();
        let champs: Vec<&str> = e.iter().map(|(c, _)| *c).collect();
        assert_eq!(champs, vec!["sw-etiquettes", "sw-mode", "sw-premiere"]);
        assert!(
            composer_regle(a, "A, a", "alternance_continue", "2026-09-07").unwrap_err()[0]
                .1
                .contains("différentes")
        );
        assert!(
            composer_regle(a, "A, B-1", "alternance_continue", "2026-09-07").unwrap_err()[0]
                .1
                .contains("8 lettres")
        );
        assert!(composer_regle(a, "A B C D E", "alternance_continue", "2026-09-07").is_err());
        let r = composer_regle(a, "a, b", "reprise_apres_vacances", "2026-09-07").unwrap();
        assert_eq!(r.etiquettes, vec!["A", "B"]);
        assert_eq!(r.premiere_semaine, d(9, 7));
        assert_eq!(
            serde_json::to_value(&r).unwrap()["mode"],
            "reprise_apres_vacances"
        );
    }

    #[test]
    fn le_forcage_exige_un_motif_et_accepte_l_absence_d_etiquette() {
        let a = Uuid::nil();
        assert!(composer_forcage(a, d(9, 7), "A", " ").is_err());
        let f = composer_forcage(a, d(9, 7), " ", " Semaine d'examens ").unwrap();
        assert!(f.etiquette.is_none());
        assert_eq!(f.motif, "Semaine d'examens");
        assert_eq!(
            composer_forcage(a, d(9, 7), " B ", "x")
                .unwrap()
                .etiquette
                .as_deref(),
            Some("B")
        );
        assert!(serde_json::to_value(&f).unwrap()["etiquette"].is_null());
    }

    #[test]
    fn l_etat_et_les_libelles_se_disent() {
        assert_eq!(libelle_etiquette(&semaine(None, "calcule")), "—");
        assert_eq!(libelle_etiquette(&semaine(Some("B"), "calcule")), "B");
        assert!(etat_semaine(&semaine(Some("A"), "calcule")).is_none());
        assert_eq!(
            etat_semaine(&semaine(Some("A"), "force")).unwrap().0,
            "Forcée"
        );
        assert_eq!(resume_semaines(0, 0), "Aucune semaine.");
        assert_eq!(resume_semaines(36, 0), "36 semaines.");
        assert_eq!(resume_semaines(36, 2), "36 semaines dont 2 forcées.");
        assert_eq!(
            libelle_mode("alternance_continue"),
            "Alternance continue (les vacances ne comptent pas)"
        );
        assert_eq!(libelle_mode("?"), "Mode inconnu");
    }

    #[test]
    fn la_regle_prerempli_le_champ() {
        let r = RegleSemaineDto {
            etiquettes: vec!["A".into(), "B".into()],
            mode: "alternance_continue".into(),
            premiere_semaine: d(9, 7),
        };
        assert_eq!(texte_etiquettes(&r), "A, B");
        assert_eq!(date_courte(r.premiere_semaine), "07/09/2026");
    }
}
