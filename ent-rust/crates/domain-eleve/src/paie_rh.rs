//! Socle 49 (paie et administration du personnel), lot RH1 : règles pures sur les identifiants des salariés
//! (`docs/socles/49_PAIE.md` §10, §22, RHP-247). Aucune base, aucune horloge.
//!
//! * **NIR** : 15 caractères, clé de contrôle `97 − (13 premiers mod 97)`, Corse `2A`/`2B` (remplacés par 19 et 18) ;
//! * **IBAN** : forme du pays, longueur, clé ISO 7064 mod 97-10 ;
//! * **masquage** : ce qui s'affiche d'un NIR ou d'un IBAN (jamais la valeur entière hors du geste qui la demande).

/// Normalise : retire espaces, tirets et points ; majuscules.
fn nettoyer(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !matches!(c, '-' | '.'))
        .flat_map(char::to_uppercase)
        .collect()
}

/// Clé de contrôle d'un NIR dont on donne les 13 premiers caractères (Corse admise) ; `None` si le format est faux.
pub fn cle_nir(treize: &str) -> Option<u32> {
    if treize.chars().count() != 13 {
        return None;
    }
    let mut n: u64 = 0;
    let chars: Vec<char> = treize.chars().collect();
    // Département : indices 5 et 6 (0-indexé), `2A` → 19, `2B` → 18 (le numéro entier est alors diminué).
    let mut corse: u64 = 0;
    let mut texte = String::with_capacity(13);
    for (i, c) in chars.iter().enumerate() {
        if i == 6 && (*c == 'A' || *c == 'B') && chars[5] == '2' {
            corse = if *c == 'A' { 1_000_000 } else { 2_000_000 };
            texte.push('0');
        } else if c.is_ascii_digit() {
            texte.push(*c);
        } else {
            return None;
        }
    }
    n += texte.parse::<u64>().ok()?;
    n -= corse.min(n);
    Some((97 - (n % 97)) as u32)
}

/// NIR valide → valeur normalisée de 15 caractères ; sinon le motif du refus (sans jamais citer la valeur).
pub fn nir_valide(brut: &str) -> Result<String, &'static str> {
    let s = nettoyer(brut);
    if s.chars().count() != 15 {
        return Err("le numéro de sécurité sociale compte 15 caractères");
    }
    if !matches!(s.chars().next(), Some('1' | '2' | '3' | '4' | '7' | '8')) {
        return Err("le numéro de sécurité sociale commence par 1, 2, 3, 4, 7 ou 8");
    }
    let (base, cle) = s.split_at(13);
    // `parse` accepte un signe (`+5`) : la clé est faite de deux chiffres, rien d'autre.
    if !cle.chars().all(|c| c.is_ascii_digit()) {
        return Err("la clé du numéro de sécurité sociale est numérique");
    }
    let cle: u32 = cle
        .parse()
        .map_err(|_| "la clé du numéro de sécurité sociale est numérique")?;
    let attendue =
        cle_nir(base).ok_or("le numéro de sécurité sociale n'a pas la forme attendue")?;
    if attendue != cle {
        return Err("la clé de contrôle du numéro de sécurité sociale est fausse");
    }
    Ok(s)
}

/// `1 69 •• •• ••• ••• 46` : sexe, année et clé ; le reste est masqué (RHP-247 : la valeur n'est lue que sur demande).
pub fn nir_masque(nir: &str) -> String {
    let c: Vec<char> = nir.chars().collect();
    if c.len() != 15 {
        return "•••••••••••••••".to_string();
    }
    format!("{} {}{} •• •• ••• ••• {}{}", c[0], c[1], c[2], c[13], c[14])
}

fn longueur_iban(pays: &str) -> Option<usize> {
    Some(match pays {
        "FR" | "MC" => 27,
        "DE" => 22,
        "BE" => 16,
        "ES" => 24,
        "IT" => 27,
        "LU" => 20,
        "CH" => 21,
        "NL" => 18,
        "PT" => 25,
        "GB" => 22,
        "IE" => 22,
        "AT" => 20,
        _ => return None,
    })
}

/// IBAN valide → valeur normalisée (majuscules, sans espaces) ; sinon le motif du refus. Pays admis : zone SEPA courante ;
/// la longueur et la clé mod 97 sont contrôlées.
pub fn iban_valide(brut: &str) -> Result<String, &'static str> {
    let s = nettoyer(brut);
    if s.len() < 15 || s.len() > 34 || !s.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("l'IBAN n'a pas la forme attendue");
    }
    let pays = &s[..2];
    if !pays.chars().all(|c| c.is_ascii_alphabetic())
        || !s[2..4].chars().all(|c| c.is_ascii_digit())
    {
        return Err("l'IBAN commence par deux lettres de pays et deux chiffres de clé");
    }
    match longueur_iban(pays) {
        Some(l) if l == s.len() => {}
        Some(_) => return Err("la longueur de l'IBAN ne correspond pas à son pays"),
        None => return Err("pays d'IBAN non pris en charge"),
    }
    // Déplacer les 4 premiers caractères à la fin, lettres → 10..35, reste mod 97 = 1.
    let reordonne = format!("{}{}", &s[4..], &s[..4]);
    let mut reste: u32 = 0;
    for c in reordonne.chars() {
        let v = c.to_digit(36).expect("alphanumérique");
        reste = if v >= 10 {
            (reste * 100 + v) % 97
        } else {
            (reste * 10 + v) % 97
        };
    }
    if reste != 1 {
        return Err("la clé de contrôle de l'IBAN est fausse");
    }
    Ok(s)
}

/// `FR•• •••• •••• •••• •••• •••• 189` : pays et quatre derniers caractères seulement.
pub fn iban_masque(iban: &str) -> String {
    let n = iban.chars().count();
    if n < 8 {
        return "••••".to_string();
    }
    let pays: String = iban.chars().take(2).collect();
    let fin: String = iban.chars().skip(n - 4).collect();
    format!("{pays}•• •••• •••• {fin}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nir_connu_valide_et_normalise() {
        assert_eq!(
            nir_valide("2 69 05 49 588 157 80").unwrap(),
            "269054958815780"
        );
        assert_eq!(nir_valide("269054958815780").unwrap(), "269054958815780");
    }

    #[test]
    fn nir_refuse_cle_fausse_longueur_et_premier_chiffre() {
        assert!(nir_valide("269054958815781").unwrap_err().contains("clé"));
        assert!(nir_valide("26905495881578").unwrap_err().contains("15"));
        assert!(nir_valide("969054958815780")
            .unwrap_err()
            .contains("commence"));
        assert!(nir_valide("2690549588157AB").is_err());
    }

    #[test]
    fn nir_refuse_une_cle_signee() {
        // Une clé attendue à un chiffre ne s'écrit pas `+5` : la valeur normalisée ne contiendrait pas que des chiffres.
        let base = (1..=999u32)
            .map(|i| format!("26905495{i:05}"))
            .find(|b| cle_nir(b).is_some_and(|c| c < 10))
            .expect("une base à clé courte");
        let cle = cle_nir(&base).unwrap();
        assert!(nir_valide(&format!("{base}{cle:02}")).is_ok());
        assert!(nir_valide(&format!("{base}+{cle}")).is_err());
    }

    #[test]
    fn nir_corse() {
        // 1 84 12 2A 004 001 : clé calculée sur le numéro avec 2A → 19 (soustraction de 1 000 000).
        let base = "1841 22A004001".replace(' ', "");
        let cle = cle_nir(&base).unwrap();
        assert!((1..=97).contains(&cle));
        let nir = format!("{base}{cle:02}");
        assert_eq!(nir_valide(&nir).unwrap(), nir);
        // 2B : autre clé.
        let base_b = "1841 22B004001".replace(' ', "");
        assert_ne!(cle_nir(&base_b), cle_nir(&base));
    }

    #[test]
    fn nir_masque_ne_garde_que_sexe_annee_et_cle() {
        let m = nir_masque("269054958815780");
        assert_eq!(m, "2 69 •• •• ••• ••• 80");
        assert!(!m.contains("0549"));
    }

    #[test]
    fn iban_valides_et_refus() {
        assert_eq!(
            iban_valide("FR76 3000 6000 0112 3456 7890 189").unwrap(),
            "FR7630006000011234567890189"
        );
        assert_eq!(
            iban_valide("de89 3704 0044 0532 0130 00").unwrap(),
            "DE89370400440532013000"
        );
        assert!(iban_valide("FR76 3000 6000 0112 3456 7890 188")
            .unwrap_err()
            .contains("clé"));
        assert!(iban_valide("FR76 3000").is_err());
        assert!(iban_valide("XX89 3704 0044 0532 0130 00")
            .unwrap_err()
            .contains("pays"));
        assert!(iban_valide("DE89 3704 0044 0532 0130 0")
            .unwrap_err()
            .contains("longueur"));
    }

    #[test]
    fn iban_masque_ne_garde_que_pays_et_fin() {
        let m = iban_masque("FR7630006000011234567890189");
        assert_eq!(m, "FR•• •••• •••• 0189");
        assert!(!m.contains("3000"));
    }
}
