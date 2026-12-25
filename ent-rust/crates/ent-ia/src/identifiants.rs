//! Masquage des identifiants interdits dans un contexte envoyé à un modèle (R-CH7) : INE, NIR, IBAN, téléphone, e-mail. Un identifiant
//! tapé ou présent dans une vue est remplacé par un jeton de type (`[IBAN]`) ; on ne tente jamais de « réparer » ou de reformater.
//! Détection volontairement large : un faux positif coûte un mot masqué, un faux négatif coûte une fuite.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Identifiant {
    Email,
    Iban,
    Nir,
    Ine,
    Telephone,
}

impl Identifiant {
    pub fn jeton(self) -> &'static str {
        match self {
            Identifiant::Email => "[EMAIL]",
            Identifiant::Iban => "[IBAN]",
            Identifiant::Nir => "[NUMERO_SECU]",
            Identifiant::Ine => "[INE]",
            Identifiant::Telephone => "[TELEPHONE]",
        }
    }
}

fn ponctuation_finale(c: char) -> bool {
    matches!(
        c,
        '.' | ',' | ';' | ':' | '!' | '?' | ')' | '(' | '"' | '\'' | '»' | '«'
    )
}

fn est_iban_debut(mot: &str) -> bool {
    let c: Vec<char> = mot.chars().collect();
    c.len() >= 4
        && c[0].is_ascii_alphabetic()
        && c[1].is_ascii_alphabetic()
        && c[2].is_ascii_digit()
        && c[3].is_ascii_digit()
        && c.iter().all(|x| x.is_ascii_alphanumeric())
}

fn est_ine(mot: &str) -> bool {
    mot.len() == 11
        && mot.chars().all(|c| c.is_ascii_alphanumeric())
        && mot.chars().filter(char::is_ascii_digit).count() >= 9
        && mot.chars().any(|c| c.is_ascii_alphabetic())
}

/// Masque les identifiants et rend aussi leurs types (journal : « un IBAN a été masqué »).
pub fn masquer(texte: &str) -> (String, Vec<Identifiant>) {
    let mut trouves = Vec::new();
    // 1. e-mails, IBAN et INE : mot par mot, séparateurs conservés.
    let morceaux: Vec<&str> = texte.split_inclusive(char::is_whitespace).collect();
    let mut sortie = String::with_capacity(texte.len());
    let mut i = 0;
    while i < morceaux.len() {
        let brut = morceaux[i];
        let mot = brut.trim_end();
        let fin = &brut[mot.len()..];
        let coeur = mot.trim_matches(ponctuation_finale);
        let avant = &mot[..mot.find(coeur).unwrap_or(0)];
        let apres = &mot[avant.len() + coeur.len()..];
        if coeur.contains('@') && coeur.rsplit('@').next().is_some_and(|d| d.contains('.')) {
            trouves.push(Identifiant::Email);
            sortie.push_str(avant);
            sortie.push_str(Identifiant::Email.jeton());
            sortie.push_str(apres);
            sortie.push_str(fin);
            i += 1;
            continue;
        }
        if est_iban_debut(coeur) && !coeur.is_empty() {
            // IBAN groupé par 4 : on absorbe les mots suivants alphanumériques de ≤ 4 caractères tant que la longueur reste plausible.
            let mut total = coeur.len();
            let mut j = i + 1;
            let mut dernier_fin = fin;
            while j < morceaux.len() && total < 34 {
                let m = morceaux[j].trim_end();
                if !m.is_empty()
                    && m.len() <= 4
                    && m.chars().all(|c| c.is_ascii_alphanumeric())
                    && dernier_fin.chars().all(|c| c == ' ')
                {
                    total += m.len();
                    dernier_fin = &morceaux[j][m.len()..];
                    j += 1;
                } else {
                    break;
                }
            }
            if total >= 15 {
                trouves.push(Identifiant::Iban);
                sortie.push_str(avant);
                sortie.push_str(Identifiant::Iban.jeton());
                sortie.push_str(apres);
                sortie.push_str(dernier_fin);
                i = j;
                continue;
            }
        }
        if est_ine(coeur) {
            trouves.push(Identifiant::Ine);
            sortie.push_str(avant);
            sortie.push_str(Identifiant::Ine.jeton());
            sortie.push_str(apres);
            sortie.push_str(fin);
            i += 1;
            continue;
        }
        sortie.push_str(brut);
        i += 1;
    }
    // 2. suites de chiffres (téléphone, numéro de sécurité sociale), séparateurs usuels admis.
    let chars: Vec<char> = sortie.chars().collect();
    let mut res = String::with_capacity(chars.len());
    let mut k = 0;
    while k < chars.len() {
        let c = chars[k];
        if c.is_ascii_digit() || (c == '+' && chars.get(k + 1).is_some_and(char::is_ascii_digit)) {
            let mut e = k;
            let mut chiffres = String::new();
            while e < chars.len() {
                let x = chars[e];
                if x.is_ascii_digit() {
                    chiffres.push(x);
                    e += 1;
                } else if matches!(x, ' ' | '.' | '-' | '+')
                    && chars.get(e + 1).is_some_and(char::is_ascii_digit)
                {
                    e += 1;
                } else {
                    break;
                }
            }
            let genre = if (chiffres.len() == 13 || chiffres.len() == 15)
                && (chiffres.starts_with('1') || chiffres.starts_with('2'))
            {
                Some(Identifiant::Nir)
            } else if (chiffres.len() == 10 && chiffres.starts_with('0'))
                || (chiffres.len() == 11 && chiffres.starts_with("33"))
                || (chiffres.len() == 13 && chiffres.starts_with("0033"))
                || (chiffres.len() == 12 && chiffres.starts_with("330"))
            {
                Some(Identifiant::Telephone)
            } else {
                None
            };
            if let Some(g) = genre {
                trouves.push(g);
                res.push_str(g.jeton());
                k = e;
                continue;
            }
            res.extend(&chars[k..e]);
            k = e;
            continue;
        }
        res.push(c);
        k += 1;
    }
    trouves.sort();
    trouves.dedup();
    (res, trouves)
}
