//! Mise en forme et gestes du simulateur, sans DOM ni horloge. Le calcul lui-même est au serveur.

use ent_types::simulateur::{SimAjustementDto, SimAnneeDto};
use uuid::Uuid;

/// Centièmes affichés « 26 » ou « 26,5 ».
pub fn centiemes(v: i64) -> String {
    let signe = if v < 0 { "-" } else { "" };
    let (e, d) = (v.unsigned_abs() / 100, v.unsigned_abs() % 100);
    match d {
        0 => format!("{signe}{e}"),
        d if d % 10 == 0 => format!("{signe}{e},{}", d / 10),
        d => format!("{signe}{e},{d:02}"),
    }
}

/// « 97,5 » (ou « 97.5 ») → 9750 centièmes. Deux décimales au plus ; les espaces de milliers sont admises.
pub fn lire_centiemes(s: &str) -> Option<i64> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let s = s.replace(',', ".");
    let (negatif, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.as_str()),
    };
    let (e, d) = s.split_once('.').unwrap_or((s, ""));
    let chiffres = |x: &str| x.chars().all(|c| c.is_ascii_digit());
    if e.is_empty() || d.len() > 2 || e.len() > 12 || !chiffres(e) || !chiffres(d) {
        return None;
    }
    let v = e.parse::<i64>().ok()? * 100 + format!("{d:0<2}").parse::<i64>().ok()?;
    Some(if negatif { -v } else { v })
}

fn signe(v: i64) -> String {
    if v > 0 {
        format!("+{v}")
    } else {
        v.to_string()
    }
}

/// « −1 division, −28 h, environ −1,6 poste » ; « Aucun écart » quand tout est nul.
pub fn phrase_ecart(a: &SimAnneeDto) -> String {
    let (div, h, p) = (
        a.ecart_divisions,
        a.ecart_heures_centiemes,
        a.ecart_postes_centiemes,
    );
    if div == 0 && h == 0 {
        return "Aucun écart avec l'année de départ".to_string();
    }
    let plus = |v: i64| if v > 0 { "+" } else { "" };
    let s = if div.abs() > 1 { "s" } else { "" };
    format!(
        "{} division{s}, {}{} h, environ {}{} poste",
        signe(div),
        plus(h),
        centiemes(h),
        plus(p),
        centiemes(p)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Geste {
    TrenteElevesDeMoins,
    FermerUneClasse,
    OptionTroisHeures,
}

pub fn geste(g: Geste, niveau_id: Uuid, annee_rang: u32) -> SimAjustementDto {
    let (genre, valeur, libelle) = match g {
        Geste::TrenteElevesDeMoins => ("eleves", -30, "30 élèves de moins"),
        Geste::FermerUneClasse => ("divisions", -1, "Fermer une classe"),
        Geste::OptionTroisHeures => ("heures", 3, "Ouvrir une option de 3 h"),
    };
    SimAjustementDto {
        annee_rang,
        niveau_id,
        genre: genre.to_string(),
        valeur,
        libelle: libelle.to_string(),
    }
}

pub fn libelle_origine(o: &str) -> &'static str {
    match o {
        "calculee" => "calculée sur l'historique",
        "saisie" => "saisie",
        _ => "par défaut (pas assez de recul)",
    }
}

/// Points d'une courbe dans un cadre `largeur` × `hauteur` ; l'axe part de zéro.
pub fn points_courbe(valeurs: &[i64], largeur: f64, hauteur: f64) -> String {
    let max = valeurs.iter().copied().max().unwrap_or(0).max(1) as f64;
    let pas = largeur / (valeurs.len().max(2) - 1) as f64;
    valeurs
        .iter()
        .enumerate()
        .map(|(i, v)| {
            format!(
                "{:.1},{:.1}",
                i as f64 * pas,
                hauteur - (*v).max(0) as f64 / max * hauteur
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// « Départ », « Année +1 »…
pub fn libelle_rang(rang: u32) -> String {
    if rang == 0 {
        "Départ".to_string()
    } else {
        format!("Année +{rang}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::simulateur::SimCelluleDto;

    #[test]
    fn centiemes_aller_retour() {
        assert_eq!(centiemes(2600), "26");
        assert_eq!(centiemes(-160), "-1,6");
        assert_eq!(centiemes(5), "0,05");
        assert_eq!(lire_centiemes("97,5"), Some(9750));
        assert_eq!(lire_centiemes("1 200,50"), Some(120_050));
        assert_eq!(lire_centiemes("12\u{202f}000"), Some(1_200_000));
        assert_eq!(lire_centiemes("-1.05"), Some(-105));
        assert_eq!(lire_centiemes("1,234"), None);
        assert_eq!(lire_centiemes(""), None);
        assert_eq!(lire_centiemes("abc"), None);
    }

    #[test]
    fn ecart_en_clair_et_courbe() {
        let cellule = SimCelluleDto {
            effectif: 0,
            divisions: 0,
            heures_centiemes: 0,
        };
        let mut a = SimAnneeDto {
            rang: 1,
            niveaux: vec![],
            total: cellule,
            ecart_divisions: -1,
            ecart_heures_centiemes: -2800,
            ecart_postes_centiemes: -160,
            estimation_centimes: None,
        };
        assert_eq!(phrase_ecart(&a), "-1 division, -28 h, environ -1,6 poste");
        a.ecart_divisions = 0;
        a.ecart_heures_centiemes = 0;
        assert_eq!(phrase_ecart(&a), "Aucun écart avec l'année de départ");
        assert_eq!(points_courbe(&[50, 100], 100.0, 10.0), "0.0,5.0 100.0,0.0");
        assert_eq!(points_courbe(&[0], 100.0, 10.0), "0.0,10.0");
    }
}
