//! Logique d'écran pure des virements et des taux.

pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let v = centimes.unsigned_abs();
    format!("{signe}{},{:02} €", v / 100, v % 100)
}

pub fn libelle_motif(motif: &str) -> &'static str {
    match motif {
        "sans_iban" => "aucun IBAN validé",
        "iban_invalide" => "IBAN enregistré invalide",
        "net_nul" => "net à payer nul ou négatif",
        _ => "écarté",
    }
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "prepare" => "à valider par une autre personne",
        "valide" => "validé, à remettre à la banque",
        "remis" => "remis à la banque",
        "annule" => "annulé",
        _ => "état inconnu",
    }
}

pub fn phrase_valeur(unite: &str, v: i64) -> String {
    match unite {
        "millioniemes" => format!("{},{:04} %", v / 10_000, v % 10_000),
        "centimes" => euros(v),
        _ => v.to_string(),
    }
}

pub fn aide_unite(unite: &str) -> &'static str {
    match unite {
        "millioniemes" => "en pour cent, 4 décimales au plus",
        "centimes" => "en euros",
        _ => "nombre entier",
    }
}

/// « 4,25 » selon l'unité : pour cent en millionièmes, euros en centimes, nombre tel quel.
pub fn valeur_saisie(texte: &str, unite: &str) -> Option<i64> {
    let decimales: u32 = match unite {
        "millioniemes" => 4,
        "centimes" => 2,
        _ => 0,
    };
    let t: String = texte
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == ',' { '.' } else { c })
        .collect();
    let (entier, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let chiffres = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if entier.is_empty()
        || !chiffres(entier)
        || !chiffres(frac)
        || frac.len() > decimales as usize
    {
        return None;
    }
    let mut f: String = frac.to_string();
    while f.len() < decimales as usize {
        f.push('0');
    }
    let f: i64 = if f.is_empty() { 0 } else { f.parse().ok()? };
    entier
        .parse::<i64>()
        .ok()?
        .checked_mul(10i64.pow(decimales))?
        .checked_add(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_selon_l_unite() {
        assert_eq!(valeur_saisie("4,25", "millioniemes"), Some(42_500));
        assert_eq!(valeur_saisie("12,3", "centimes"), Some(1_230));
        assert_eq!(valeur_saisie("151", "nombre"), Some(151));
        assert_eq!(valeur_saisie("1,5", "nombre"), None);
        assert_eq!(valeur_saisie("-1", "centimes"), None);
        assert_eq!(valeur_saisie("", "centimes"), None);
    }

    #[test]
    fn affichage() {
        assert_eq!(euros(152_005), "1520,05 €");
        assert_eq!(phrase_valeur("millioniemes", 42_500), "4,2500 %");
    }
}
