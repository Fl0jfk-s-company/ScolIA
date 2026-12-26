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

/// Séparateurs qu'on trouve à l'intérieur d'un numéro (espaces insécables compris).
fn separateur(c: char) -> bool {
    matches!(c, ' ' | '.' | '-' | '\t' | '\u{a0}' | '\u{202f}')
}

fn cle_iban_juste(iban: &[char]) -> bool {
    let mut reste = 0u32;
    for c in iban[4..].iter().chain(&iban[..4]) {
        let Some(v) = c.to_digit(36) else {
            return false;
        };
        reste = (reste * if v < 10 { 10 } else { 100 } + v) % 97;
    }
    reste == 1
}

/// Fin (exclue) d'un IBAN écrit en groupes de 4 à partir de `debut` (espaces, points ou tirets, majuscules ou non). La clé
/// doit être juste (ou la forme française complète) : une phrase ordinaire n'est pas masquée.
fn iban_groupe(c: &[char], debut: usize) -> Option<usize> {
    let lettres = c.get(debut..debut + 2)?;
    if !lettres.iter().all(char::is_ascii_alphabetic) || (debut > 0 && c[debut - 1].is_alphanumeric()) {
        return None;
    }
    let mut iban: Vec<char> = Vec::new();
    let (mut i, mut groupe, mut fin) = (debut, 0usize, None);
    while i < c.len() && iban.len() < 34 {
        if c[i].is_ascii_alphanumeric() {
            iban.push(c[i]);
            groupe += 1;
            i += 1;
            if groupe > 4 {
                break;
            }
            if c.get(i).is_some_and(|x| x.is_alphanumeric()) {
                continue;
            }
            let n = iban.len();
            let francais = n == 27
                && iban[0].eq_ignore_ascii_case(&'f')
                && iban[1].eq_ignore_ascii_case(&'r')
                && iban.iter().filter(|x| x.is_ascii_digit()).count() >= 20;
            if (15..=34).contains(&n)
                && iban[2].is_ascii_digit()
                && iban[3].is_ascii_digit()
                && (francais || cle_iban_juste(&iban))
            {
                fin = Some(i);
            }
        } else {
            // Un groupe plus court que 4 termine le numéro, sauf le code pays isolé (« FR 76 »).
            if groupe != 4 && !(iban.len() == 2 && groupe == 2) {
                break;
            }
            let apres = i + c[i..].iter().take(3).take_while(|x| separateur(**x)).count();
            if apres == i || !c.get(apres).is_some_and(char::is_ascii_alphanumeric) {
                break;
            }
            // « FR 76 » : la clé complète le premier groupe de 4.
            groupe = if iban.len() == 2 { 2 } else { 0 };
            i = apres;
        }
    }
    fin
}

fn masquer_iban_groupes(texte: &str, trouves: &mut Vec<Identifiant>) -> String {
    let c: Vec<char> = texte.chars().collect();
    let mut res = String::with_capacity(texte.len());
    let mut i = 0;
    while i < c.len() {
        if let Some(fin) = iban_groupe(&c, i) {
            trouves.push(Identifiant::Iban);
            res.push_str(Identifiant::Iban.jeton());
            i = fin;
        } else {
            res.push(c[i]);
            i += 1;
        }
    }
    res
}

/// Longueur du séparateur à franchir en `e` avant le chiffre suivant : un caractère, ou « - » / « . » entouré d'espaces.
fn saut(c: &[char], e: usize) -> Option<usize> {
    let chiffre = |i: usize| c.get(i).is_some_and(char::is_ascii_digit);
    let x = *c.get(e)?;
    if (separateur(x) || x == '+') && chiffre(e + 1) {
        return Some(1);
    }
    let espace = |i: usize| c.get(i).is_some_and(|x| matches!(x, ' ' | '\u{a0}' | '\u{202f}'));
    (espace(e) && matches!(c.get(e + 1), Some('-' | '.')) && espace(e + 2) && chiffre(e + 3)).then_some(3)
}

/// Après « +33 » : le « (0) » (ou la parenthèse fermante de « (+33) ») à ignorer.
fn saut_indicatif(c: &[char], e: usize) -> Option<usize> {
    let mut i = e;
    if c.get(i).is_some_and(|x| separateur(*x)) {
        i += 1;
    }
    if c.get(i..i + 3) == Some(&['(', '0', ')'][..]) {
        i += 3;
    } else if c.get(i) == Some(&')') {
        i += 1;
    } else {
        return None;
    }
    if c.get(i).is_some_and(|x| separateur(*x)) {
        i += 1;
    }
    c.get(i).is_some_and(char::is_ascii_digit).then_some(i - e)
}

/// Masque les identifiants et rend aussi leurs types (journal : « un IBAN a été masqué »).
pub fn masquer(texte: &str) -> (String, Vec<Identifiant>) {
    let mut trouves = Vec::new();
    // 1. e-mails, IBAN et INE : mot par mot, séparateurs conservés.
    let texte = masquer_iban_groupes(texte, &mut trouves);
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
                } else if let Some(n) = matches!(chiffres.as_str(), "33" | "0033")
                    .then(|| saut_indicatif(&chars, e))
                    .flatten()
                    .or_else(|| saut(&chars, e))
                {
                    e += n;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formes_ecrites_d_iban_et_de_telephone() {
        for iban in [
            "FR14 2004 1010 0505 0001 3M02 606",
            "fr14.2004.1010.0505.0001.3m02.606",
            "FR14-2004-1010-0505-0001-3M02-606",
            "FR 14 2004 1010 0505 0001 3M02 606",
            "FR14\u{a0}2004\u{a0}1010\u{a0}0505\u{a0}0001\u{a0}3M02\u{a0}606",
            "GB82.WEST.1234.5698.7654.32",
        ] {
            let (m, t) = masquer(&format!("compte {iban} merci"));
            assert_eq!((m.as_str(), t), ("compte [IBAN] merci", vec![Identifiant::Iban]), "{iban}");
        }
        for tel in [
            "+33 (0)6 12 34 56 78",
            "+33(0)612345678",
            "06 - 12 - 34 - 56 - 78",
            "06\u{a0}12\u{a0}34\u{a0}56\u{a0}78",
        ] {
            let (m, t) = masquer(&format!("tél. {tel} merci"));
            assert_eq!((m.as_str(), t), ("tél. [TELEPHONE] merci", vec![Identifiant::Telephone]), "{tel}");
        }
        for ordinaire in [
            "de 12 élèves en 2025 - 2026, salle 104 (0) à 8.30",
            "la 4eme 2 aura 30 copies pour le 12.05.2026",
        ] {
            assert_eq!(masquer(ordinaire).0, ordinaire);
        }
    }
}
