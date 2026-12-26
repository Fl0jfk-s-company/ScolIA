//! Libellés et contrôles de saisie du fonds social, de la veille et des accords (sans Leptos ni réseau).

pub const NATURES: [&str; 5] = ["cantine", "internat", "voyage", "fournitures", "transport"];

pub const TRANCHES: [(&str, &str); 5] = [
    ("t1", "Tranche 1 (ressources les plus basses)"),
    ("t2", "Tranche 2"),
    ("t3", "Tranche 3"),
    ("t4", "Tranche 4"),
    ("t5", "Tranche 5"),
];

pub const COMPOSITIONS: [(&str, &str); 5] = [
    ("parent_seul", "Parent seul"),
    ("couple", "Couple"),
    ("famille_nombreuse", "Famille nombreuse"),
    ("garde_alternee", "Garde alternée"),
    ("autre", "Autre"),
];

pub const AVIS: [(&str, &str); 3] = [
    ("favorable", "Favorable"),
    ("reserve", "Réservé"),
    ("defavorable", "Défavorable"),
];

pub const OBJETS: [(&str, &str); 2] = [("suivi", "Suivi"), ("bilan", "Bilan")];

pub const ACTIONS_VEILLE: [(&str, &str); 8] = [
    ("tutorat", "Tutorat"),
    ("entretien_famille", "Entretien avec la famille"),
    ("orientation_psy", "Orientation vers le psychologue"),
    ("orientation_ass", "Orientation vers l'assistante sociale"),
    ("amenagement_edt", "Aménagement de l'emploi du temps"),
    ("ppre", "Programme de réussite (PPRE)"),
    ("stage_remobilisation", "Stage de remobilisation"),
    (
        "liaison_mlds_psad",
        "Liaison avec la mission de lutte contre le décrochage",
    ),
];

pub const DECISIONS: [(&str, &str); 5] = [
    ("maintenir", "Maintenir le suivi"),
    ("ajouter_action", "Ajouter une action"),
    ("orienter", "Orienter"),
    ("clore", "Clore (à faire ensuite)"),
    ("aucune", "Aucune décision"),
];

pub const CLOTURES: [(&str, &str); 4] = [
    ("objectifs_atteints", "Objectifs atteints"),
    ("sortie_etablissement", "Sortie de l'établissement"),
    ("orientation", "Orientation"),
    ("autre", "Autre"),
];

pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn choix(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

/// « 12,50 » ou « 12.5 » en centimes ; au plus deux décimales, ni négatif ni au-delà de 100 000 €.
pub fn centimes(saisie: &str) -> Result<i64, String> {
    let refus = || "Indiquez un montant en euros, par exemple 45,50.".to_string();
    let texte: String = saisie
        .trim()
        .trim_end_matches('€')
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    let (entier, reste) = texte.split_once([',', '.']).unwrap_or((&texte, ""));
    let chiffres = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if entier.is_empty()
        || entier.len() > 6
        || reste.len() > 2
        || !chiffres(entier)
        || !chiffres(reste)
    {
        return Err(refus());
    }
    let euros: i64 = entier.parse().map_err(|_| refus())?;
    let cents: i64 = format!("{reste:0<2}").parse().map_err(|_| refus())?;
    Some(euros * 100 + cents)
        .filter(|c| *c <= 10_000_000)
        .ok_or_else(refus)
}

/// Un agrégat masqué par le serveur (petit effectif) se dit, il ne se lit pas « zéro ».
pub fn effectif(n: Option<i64>) -> String {
    n.map_or_else(|| "moins de 5 (masqué)".to_string(), |v| v.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_montant_se_lit_en_centimes_et_refuse_le_reste() {
        assert_eq!(centimes("45,5"), Ok(4550));
        assert_eq!(centimes(" 1 200 € "), Ok(120_000));
        assert_eq!(centimes("0"), Ok(0));
        for faux in ["", "-3", "4,555", "abc", "1000000", ","] {
            assert!(centimes(faux).is_err(), "{faux}");
        }
    }

    #[test]
    fn un_petit_effectif_reste_masque() {
        assert_eq!(effectif(None), "moins de 5 (masqué)");
        assert_eq!(effectif(Some(12)), "12");
    }
}
