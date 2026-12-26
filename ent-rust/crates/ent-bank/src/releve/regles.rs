//! Règles pures du rapprochement (socle 25, lot P5b) : lecture des références dans un libellé, frais bancaires, proximité de
//! noms. Aucune base : ce qui est **certain** se décide dans `ent-db`, ces fonctions n'en sont que les briques.

/// Jetons d'un texte libre : suites de lettres, chiffres et traits d'union, en majuscules (`F2026-000123`).
pub fn jetons(texte: &str) -> Vec<String> {
    texte
        .split(|c: char| !(c.is_alphanumeric() || c == '-'))
        .map(|t| t.trim_matches('-'))
        .filter(|t| !t.is_empty())
        .map(|t| t.to_uppercase())
        .collect()
}

/// Forme comparable d'un numéro de pièce : lettres et chiffres seuls, en majuscules.
pub fn forme(numero: &str) -> String {
    numero.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

/// Le texte cite-t-il exactement ce numéro de pièce ? (jeton entier : `F2026-000012` n'est pas cité par `F2026-0000123`).
pub fn cite_numero(texte: &str, numero: &str) -> bool {
    let cible = forme(numero);
    !cible.is_empty() && jetons(texte).iter().any(|j| forme(j) == cible)
}

/// Un débit de frais bancaires : famille ou sous-famille ISO de frais, ou mots du libellé.
pub fn est_frais_bancaires(code_banque: Option<&str>, libelle: &str) -> bool {
    if let Some(c) = code_banque {
        let sous = c.rsplit('-').next().unwrap_or("");
        if matches!(sous, "CHRG" | "COMM" | "FEES" | "TAXE") {
            return true;
        }
    }
    let l = libelle.to_uppercase();
    ["FRAIS", "COMMISSION", "AGIOS", "TENUE DE COMPTE", "COTISATION CARTE", "COTISATION COMPTE"].iter().any(|m| l.contains(m))
}

fn plie(c: char) -> char {
    match c {
        'à' | 'â' | 'ä' | 'À' | 'Â' | 'Ä' => 'A',
        'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' | 'Ê' | 'Ë' => 'E',
        'î' | 'ï' | 'Î' | 'Ï' => 'I',
        'ô' | 'ö' | 'Ô' | 'Ö' => 'O',
        'ù' | 'û' | 'ü' | 'Ù' | 'Û' | 'Ü' => 'U',
        'ç' | 'Ç' => 'C',
        _ => c.to_ascii_uppercase(),
    }
}

fn mots(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphabetic())
        .map(|m| m.chars().map(plie).collect::<String>())
        .filter(|m| m.chars().count() >= 4 && !["FAMILLE", "MONSIEUR", "MADAME", "MLLE", "VIREMENT"].contains(&m.as_str()))
        .collect()
}

/// Deux noms se ressemblent-ils assez pour **suggérer** (jamais pour imputer) ? Au moins un mot de quatre lettres commun.
pub fn nom_proche(a: &str, b: &str) -> bool {
    let (ma, mb) = (mots(a), mots(b));
    ma.iter().any(|x| mb.contains(x))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cite_le_numero_entier_seulement() {
        assert!(cite_numero("VIREMENT FACTURE F2026-000123 MERCI", "F2026-000123"));
        assert!(cite_numero("virement f2026000123", "F2026-000123"));
        assert!(!cite_numero("VIR F2026-0001234", "F2026-000123"));
        assert!(!cite_numero("VIR F2026-000012", "F2026-000123"));
        assert!(!cite_numero("", "F2026-000123"));
        assert!(!cite_numero("texte", ""));
    }

    #[test]
    fn frais_par_code_ou_par_libelle() {
        assert!(est_frais_bancaires(Some("ACMT-MDOP-CHRG"), "X"));
        assert!(est_frais_bancaires(None, "FRAIS DE TENUE DE COMPTE"));
        assert!(est_frais_bancaires(None, "Commission d'intervention"));
        assert!(!est_frais_bancaires(Some("PMNT-RCDT-ESCT"), "VIREMENT SCOLARITE"));
    }

    #[test]
    fn noms_proches_sans_accents_ni_titres() {
        assert!(nom_proche("Lily POTTER", "Famille Potter"));
        assert!(nom_proche("Hélène Béranger", "BERANGER Hélène"));
        assert!(!nom_proche("Lily POTTER", "Famille Weasley"));
        assert!(!nom_proche("M. Li", "Famille Li"));
    }
}
