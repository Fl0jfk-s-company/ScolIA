//! Lot A8 : refus des mots de passe **trop connus**, sans service extérieur ni envoi de quoi que ce soit.
//!
//! Une liste de racines (mots les plus fréquents dans les fuites françaises et internationales) suffit : on ramène la
//! saisie à sa racine (minuscules, substitutions courantes `4`→`a`, `0`→`o`…, chiffres et signes retirés aux bouts), ce
//! qui couvre `Motdepasse2026!` comme `M0tDeP@sse`. Les suites et répétitions sont refusées par règle.

/// Racines trop connues (sans accent, en minuscules). Une racine courte n'est refusée que seule ou répétée.
const RACINES: &[&str] = &[
    "motdepasse", "monmotdepasse", "password", "passwd", "passw", "pass", "passe", "azerty", "azertyuiop", "azertyu",
    "qwerty", "qwertyuiop", "qwertz", "qsdfghjklm", "qsdfghj", "wxcvbn", "asdfghjkl", "asdfgh", "zxcvbnm", "admin",
    "administrateur", "administrator", "root", "user", "utilisateur", "guest", "invite", "test", "testtest", "demo",
    "bonjour", "bonsoir", "salut", "coucou", "bienvenue", "welcome", "letmein", "login", "connexion", "changeme",
    "changezmoi", "default", "secret", "master", "iloveyou", "jetaime", "jetadore", "monamour", "amour", "loulou",
    "doudou", "chouchou", "cheval", "chocolat", "soleil", "princesse", "princess", "papillon", "marseille", "paris",
    "lyon", "toulouse", "bordeaux", "nantes", "football", "baseball", "superman", "batman", "pokemon", "naruto",
    "starwars", "dragon", "monkey", "shadow", "sunshine", "michael", "jordan", "nicolas", "camille", "thomas", "julien",
    "france", "vacances", "trustno", "whatever", "computer", "ordinateur", "internet", "google", "facebook", "ecole",
    "college", "lycee", "eleve", "professeur", "prof", "direction", "secretariat", "scolia", "pronote", "charlemagne",
    "ecoledirecte", "maison", "famille", "maman", "papa", "mamanpapa", "papamaman", "abcdef", "abcdefgh", "abcdefghij",
    "abcd", "abc",
];

fn sans_accent(c: char) -> char {
    match c {
        'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'î' | 'ï' | 'í' => 'i',
        'ô' | 'ö' | 'ó' => 'o',
        'ù' | 'û' | 'ü' | 'ú' => 'u',
        'ç' => 'c',
        c => c,
    }
}

fn substitution(c: char) -> char {
    match c {
        '@' | '4' => 'a',
        '3' => 'e',
        '1' | '!' => 'i',
        '0' => 'o',
        '5' | '$' => 's',
        '7' => 't',
        c => c,
    }
}

/// Lettres seules, après substitution à l'intérieur du mot ; les chiffres et signes des deux bouts sont retirés d'abord.
fn racines(saisie: &str) -> [String; 2] {
    let bas: String = saisie.to_lowercase().chars().map(sans_accent).collect();
    let coeur = bas.trim_matches(|c: char| !c.is_alphabetic());
    let lettres = coeur.chars().filter(|c| c.is_alphabetic()).collect();
    let substitue = coeur.chars().map(substitution).filter(|c| c.is_alphabetic()).collect();
    [lettres, substitue]
}

/// La plus petite période qui engendre le mot (`toto` → `to`).
fn motif(mot: &str) -> &str {
    let n = mot.len();
    (1..n)
        .filter(|p| n.is_multiple_of(*p) && mot.is_char_boundary(*p))
        .find(|p| mot.as_bytes().chunks(*p).all(|c| c == &mot.as_bytes()[..*p]))
        .map_or(mot, |p| &mot[..p])
}

/// Suite croissante ou décroissante de bout en bout (`1234567890`, `9876543210`, `abcdefghij`).
fn suite(mot: &str) -> bool {
    let v: Vec<i64> = mot.chars().map(|c| if c == '0' { 58 } else { i64::from(u32::from(c)) }).collect();
    v.len() > 3 && [1, -1].iter().any(|pas| v.windows(2).all(|w| w[1] - w[0] == *pas || (w[0] == 58 && w[1] == 49)))
}

/// Pure : ce mot de passe figure-t-il parmi les plus devinables ? `email` : la partie avant `@` est refusée aussi.
pub fn mot_de_passe_trop_connu(saisie: &str, email: Option<&str>) -> bool {
    let bas = saisie.to_lowercase();
    if motif(&bas).chars().count() <= 3 || suite(&bas) {
        return true;
    }
    let r = racines(saisie);
    if r[0].is_empty() {
        // Que des chiffres et des signes : une date ou un numéro de téléphone se devine.
        let chiffres = saisie.chars().filter(char::is_ascii_digit).count();
        return chiffres == saisie.chars().count() && chiffres <= 14;
    }
    if r.iter().any(|m| RACINES.contains(&m.as_str()) || RACINES.contains(&motif(m))) {
        return true;
    }
    email
        .and_then(|e| e.split('@').next())
        .map(|local| racines(local)[0].clone())
        .is_some_and(|local| local.len() >= 4 && r[0] == local)
}

#[cfg(test)]
mod tests {
    use super::mot_de_passe_trop_connu as connu;

    #[test]
    fn les_plus_connus_sont_refuses_sous_toutes_leurs_formes() {
        for m in [
            "motdepasse", "MotDePasse2026!", "M0tDeP@sse1", "azertyuiop", "Azerty12345", "password123", "P@ssw0rd2026",
                "01012012", "ScolIA2026!", "Élève-2026!!", "abcdefghij",
        ] {
            assert!(connu(m, None), "{m} devrait être refusé");
        }
    }

    #[test]
    fn les_phrases_et_mots_de_passe_solides_passent() {
        for m in [
            "DevLocalPass1!", "le chat dort sur le radiateur", "Tr0uvere-42-lune", "vR8#kq2LpZ", "bonjour les voisins du 3",
            "Marseille en hiver 1987", "4815162342 tableau",
        ] {
            assert!(!connu(m, None), "{m} devrait être accepté");
        }
    }

    #[test]
    fn l_adresse_du_compte_ne_sert_pas_de_mot_de_passe() {
        assert!(connu("Minerva.McGonagall1", Some("minerva.mcgonagall@poudlard.test")));
        assert!(!connu("Minerva.McGonagall1", Some("albus@poudlard.test")));
        assert!(!connu("Minerva.McGonagall1", None));
    }
}
