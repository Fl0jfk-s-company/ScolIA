//! Logique d'écran pure : montants (euros saisis, centimes envoyés), libellés, saisie de l'année de campagne.
//! Aucune règle métier : le serveur (`ent-db`, PBA12-M1) juge états, montants, doublons et droits.

/// Montant en euros saisi (« 1 234,56 », « 1234.5 », « 1234 ») converti en centimes. Strictement positif, deux décimales au plus.
pub fn montant_saisi(texte: &str) -> Result<i64, String> {
    let t: String = texte
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{202f}' && *c != '€')
        .collect();
    let t = t.replace(',', ".");
    let (entier, decimales) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    let chiffres = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    if entier.is_empty()
        || !chiffres(entier)
        || !chiffres(decimales)
        || decimales.len() > 2
        || entier.len() > 9
    {
        return Err("Montant en euros attendu (par exemple 1 250,00).".to_string());
    }
    let e: i64 = entier
        .parse()
        .map_err(|_| "Montant trop grand.".to_string())?;
    let d: i64 = if decimales.is_empty() {
        0
    } else {
        format!("{decimales:0<2}")
            .parse()
            .map_err(|_| "Montant invalide.".to_string())?
    };
    let c = e * 100 + d;
    if c <= 0 {
        return Err("Le montant doit être supérieur à zéro.".to_string());
    }
    Ok(c)
}

/// Texte d'un montant en centimes : « 1 234,56 € » (espace insécable fine entre milliers).
pub fn centimes_en_texte(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    let (e, d) = (a / 100, a % 100);
    let s = e.to_string();
    let mut groupes: Vec<String> = Vec::new();
    let oct: Vec<char> = s.chars().collect();
    let mut fin = oct.len();
    while fin > 0 {
        let debut = fin.saturating_sub(3);
        groupes.push(oct[debut..fin].iter().collect());
        fin = debut;
    }
    groupes.reverse();
    format!("{signe}{},{d:02} €", groupes.join("\u{202f}"))
}

/// Écart reçu moins annoncé, en clair.
pub fn texte_ecart(ecart_centimes: i64) -> String {
    match ecart_centimes {
        0 => "conforme à l'annonce".to_string(),
        e if e < 0 => format!("{} de moins que l'annonce", centimes_en_texte(-e)),
        e => format!("{} de plus que l'annonce", centimes_en_texte(e)),
    }
}

/// Année de campagne saisie (4 chiffres).
pub fn campagne_saisie(texte: &str) -> Result<i16, String> {
    match texte.trim().parse::<i16>() {
        Ok(c) if (2024..=2100).contains(&c) => Ok(c),
        _ => Err("Année de campagne attendue (de 2024 à 2100).".to_string()),
    }
}

/// Retour de la convocation des membres d'une instance.
pub fn texte_convocation(convoquees: usize, ignorees: usize) -> String {
    let c = match convoquees {
        0 => "Aucune personne convoquée".to_string(),
        1 => "1 personne convoquée".to_string(),
        n => format!("{n} personnes convoquées"),
    };
    if ignorees == 0 {
        format!("{c}.")
    } else {
        format!("{c} ; {ignorees} ignorée(s) (déjà convoquée, ou non convocable : élève, responsable d'élève).")
    }
}

pub fn libelle_statut_habilitation(statut: &str) -> &'static str {
    match statut {
        "a_deposer" => "À déposer",
        "deposee" => "Déposée, en attente de décision",
        "habilitee" => "Habilité",
        _ => "Refusée",
    }
}

pub fn libelle_qualite(qualite: &str) -> &'static str {
    match qualite {
        "representant_ufa" => "Représentant de l'UFA",
        "enseignant" => "Enseignant",
        "direction" => "Direction",
        _ => "Autre",
    }
}

pub fn libelle_presence(presence: &str) -> &'static str {
    match presence {
        "present" => "Présent",
        "excuse" => "Excusé",
        "absent" => "Absent",
        _ => "Convoqué",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_saisis() {
        assert_eq!(montant_saisi("1 250,00"), Ok(125_000));
        assert_eq!(montant_saisi("1250.5"), Ok(125_050));
        assert_eq!(montant_saisi("1250"), Ok(125_000));
        assert_eq!(montant_saisi("0,05 €"), Ok(5));
        assert_eq!(montant_saisi("12\u{202f}000,10"), Ok(1_200_010));
    }

    #[test]
    fn montants_refuses() {
        for t in [
            "",
            "0",
            "0,00",
            "-5",
            "12,345",
            "abc",
            "1,2,3",
            ",50",
            "1234567890",
        ] {
            assert!(montant_saisi(t).is_err(), "{t:?} doit être refusé");
        }
    }

    #[test]
    fn centimes_et_ecarts() {
        assert_eq!(centimes_en_texte(125_000), "1\u{202f}250,00 €");
        assert_eq!(centimes_en_texte(5), "0,05 €");
        assert_eq!(
            centimes_en_texte(123_456_789),
            "1\u{202f}234\u{202f}567,89 €"
        );
        assert_eq!(centimes_en_texte(-1_000), "-10,00 €");
        assert_eq!(texte_ecart(0), "conforme à l'annonce");
        assert_eq!(texte_ecart(-10_000), "100,00 € de moins que l'annonce");
        assert_eq!(texte_ecart(250), "2,50 € de plus que l'annonce");
    }

    #[test]
    fn convocation_en_clair() {
        assert_eq!(texte_convocation(2, 0), "2 personnes convoquées.");
        assert!(texte_convocation(0, 3).starts_with("Aucune personne convoquée ; 3 ignorée(s)"));
        assert_eq!(texte_convocation(1, 0), "1 personne convoquée.");
    }

    #[test]
    fn campagne_et_libelles() {
        assert_eq!(campagne_saisie(" 2028 "), Ok(2028));
        assert!(campagne_saisie("1999").is_err());
        assert!(campagne_saisie("x").is_err());
        assert_eq!(libelle_statut_habilitation("habilitee"), "Habilité");
        assert_eq!(libelle_qualite("representant_ufa"), "Représentant de l'UFA");
        assert_eq!(libelle_presence("convoque"), "Convoqué");
    }
}
