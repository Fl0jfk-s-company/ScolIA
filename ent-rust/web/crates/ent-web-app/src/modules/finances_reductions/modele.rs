//! Logique pure de l'écran des réductions (socle 24, F8) : taux, libellés, composition du corps de la requête.

use ent_web_api::types_finances::{ReductionBody, ReductionDto};

pub const NATURES: [(&str, &str); 3] = [
    ("fratrie", "Fratrie (selon le rang de l'enfant)"),
    ("personnel", "Personnel de l'établissement"),
    ("autre", "Autre (accordée élève par élève)"),
];

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "fratrie" => "Fratrie",
        "personnel" => "Personnel",
        _ => "Autre",
    }
}

/// `1000` → `10 %`, `750` → `7,5 %`, `1` → `0,01 %`.
pub fn libelle_taux(bps: i32) -> String {
    let (e, d) = (bps / 100, bps % 100);
    match d {
        0 => format!("{e} %"),
        d if d % 10 == 0 => format!("{e},{} %", d / 10),
        d => format!("{e},{d:02} %"),
    }
}

/// Saisie en pour cent (`10`, `7,5`, `7.5 %`) → points de base ; de 0,01 % à 100 %.
pub fn taux_depuis_saisie(s: &str) -> Result<i32, String> {
    let n: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '%')
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    let (ent, frac) = n.split_once('.').unwrap_or((n.as_str(), ""));
    let bon = !ent.is_empty()
        && ent.chars().all(|c| c.is_ascii_digit())
        && frac.len() <= 2
        && frac.chars().all(|c| c.is_ascii_digit());
    if !bon {
        return Err("Taux en pour cent, par exemple 10 ou 7,5.".into());
    }
    let e: i32 = ent
        .parse()
        .map_err(|_| "Taux en pour cent, par exemple 10 ou 7,5.".to_string())?;
    let f: i32 = format!("{frac:0<2}").parse().unwrap_or(0);
    let bps = e.saturating_mul(100).saturating_add(f);
    if (1..=10_000).contains(&bps) {
        Ok(bps)
    } else {
        Err("Le taux va de 0,01 % à 100 %.".into())
    }
}

pub fn composer_reduction(
    annee: &str,
    code: &str,
    libelle: &str,
    nature: &str,
    rang_min: &str,
    taux: &str,
) -> Result<ReductionBody, String> {
    let (code, libelle) = (code.trim(), libelle.trim());
    if code.is_empty() || libelle.is_empty() {
        return Err("Le code et le libellé sont obligatoires.".into());
    }
    let rang_min = if nature == "fratrie" {
        match rang_min.trim().parse::<i16>() {
            Ok(r) if (2..=20).contains(&r) => Some(r),
            _ => return Err("Fratrie : indiquez à partir de quel enfant (2 à 20).".into()),
        }
    } else {
        None
    };
    Ok(ReductionBody {
        annee_scolaire: annee.trim().to_string(),
        code: code.to_string(),
        libelle: libelle.to_string(),
        nature: nature.to_string(),
        rang_min,
        taux_bps: taux_depuis_saisie(taux)?,
        categories: Vec::new(),
    })
}

/// « Fratrie : 10 % dès le 3e enfant » ; « Personnel : 50 % ».
pub fn phrase_reduction(r: &ReductionDto) -> String {
    let mut t = format!(
        "{} · {} : {}",
        r.code,
        libelle_nature(&r.nature),
        libelle_taux(r.taux_bps)
    );
    if let Some(rang) = r.rang_min {
        t.push_str(&format!(" dès le {rang}e enfant"));
    }
    if r.nature != "fratrie" {
        t.push_str(&format!(" · {} élève(s)", r.eleves.len()));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn taux_dans_les_deux_sens() {
        assert_eq!(taux_depuis_saisie("10"), Ok(1000));
        assert_eq!(taux_depuis_saisie("7,5 %"), Ok(750));
        assert_eq!(taux_depuis_saisie("0.01"), Ok(1));
        assert_eq!(taux_depuis_saisie("100"), Ok(10_000));
        assert!(taux_depuis_saisie("100,01").is_err());
        assert!(taux_depuis_saisie("0").is_err());
        assert!(taux_depuis_saisie("abc").is_err());
        assert!(taux_depuis_saisie("1,234").is_err());
        assert_eq!(libelle_taux(1000), "10 %");
        assert_eq!(libelle_taux(750), "7,5 %");
        assert_eq!(libelle_taux(1), "0,01 %");
    }

    #[test]
    fn la_fratrie_exige_un_rang() {
        assert!(composer_reduction("2026-2027", "FR3", "Fratrie", "fratrie", "", "10").is_err());
        let b = composer_reduction("2026-2027", "FR3", "Fratrie", "fratrie", "3", "10").unwrap();
        assert_eq!((b.rang_min, b.taux_bps), (Some(3), 1000));
        let p = composer_reduction("2026-2027", "PE", "Personnel", "personnel", "3", "50").unwrap();
        assert_eq!(p.rang_min, None);
        assert!(composer_reduction("2026-2027", " ", "x", "autre", "", "5").is_err());
    }

    #[test]
    fn phrase_de_reduction() {
        let r = ReductionDto {
            id: Uuid::nil(),
            annee_scolaire: "2026-2027".into(),
            code: "FR3".into(),
            libelle: "Fratrie".into(),
            nature: "fratrie".into(),
            rang_min: Some(3),
            taux_bps: 1000,
            categories: vec![],
            eleves: vec![],
        };
        assert_eq!(
            phrase_reduction(&r),
            "FR3 · Fratrie : 10 % dès le 3e enfant"
        );
    }
}
