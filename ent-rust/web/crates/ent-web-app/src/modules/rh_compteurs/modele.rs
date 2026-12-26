//! Logique d'écran pure des compteurs de congés (socle 49, RH3).

/// Quantité en millièmes vers « 2,083 » (zéros de fin retirés).
pub fn phrase_milli(q: i64) -> String {
    let (signe, a) = (if q < 0 { "-" } else { "" }, q.unsigned_abs());
    let decimales = format!("{:03}", a % 1000);
    let decimales = decimales.trim_end_matches('0');
    if decimales.is_empty() {
        format!("{signe}{}", a / 1000)
    } else {
        format!("{signe}{},{decimales}", a / 1000)
    }
}

/// Saisie « 2,5 » ou « -1.25 » vers des millièmes ; trois décimales au plus.
pub fn milli_depuis_saisie(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let (signe, s) = match s.strip_prefix('-') {
        Some(r) => (-1, r.to_string()),
        None => (1, s),
    };
    let (entier, dec) = s.split_once('.').unwrap_or((s.as_str(), ""));
    if entier.is_empty()
        || dec.len() > 3
        || !entier
            .chars()
            .chain(dec.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let e: i64 = entier.parse().ok()?;
    let d: i64 = format!("{dec:0<3}").parse().ok()?;
    e.checked_mul(1000)?.checked_add(d).map(|v| v * signe)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantites() {
        assert_eq!(phrase_milli(2_083), "2,083");
        assert_eq!(phrase_milli(-1_500), "-1,5");
        assert_eq!(phrase_milli(25_000), "25");
        assert_eq!(milli_depuis_saisie("2,5"), Some(2_500));
        assert_eq!(milli_depuis_saisie("-1.25"), Some(-1_250));
        assert_eq!(milli_depuis_saisie("1,2345"), None);
        assert_eq!(milli_depuis_saisie(""), None);
    }
}
