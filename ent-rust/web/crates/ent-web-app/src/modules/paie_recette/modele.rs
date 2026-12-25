//! Logique pure de la recette parallèle : lecture du fichier collé, libellés et phrases.

use ent_types::paie_rh22::{
    ComparaisonDto, CumulRepriseBody, OfficielBulletinBody, OfficielLigneBody,
};
use ent_web_ui::TonEtat;

/// Plafond de lignes lues d'un coup (le serveur borne aussi).
pub const LIGNES_MAX: usize = 20_000;

/// Montant en euros « 1234,56 » (espaces, virgule ou point, signe `-` admis) vers des centimes.
pub fn centimes(texte: &str) -> Option<i64> {
    // Espaces insécables comprises (U+00A0, U+202F), fréquentes dans un export collé.
    let t = texte.replace(char::is_whitespace, "").replace(',', ".");
    let (neg, t) = match t.strip_prefix('-') {
        Some(r) => (true, r.to_string()),
        None => (false, t),
    };
    let (ent, dec) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if ent.is_empty()
        || ent.len() > 9
        || dec.len() > 2
        || !ent.chars().all(|c| c.is_ascii_digit())
        || !dec.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let e: i64 = ent.parse().ok()?;
    let d: i64 = match dec.len() {
        0 => 0,
        1 => dec.parse::<i64>().ok()? * 10,
        _ => dec.parse().ok()?,
    };
    let v = e * 100 + d;
    Some(if neg { -v } else { v })
}

/// Lit le fichier collé. Lignes `B;matricule;brut;net_social;net_imposable;pas;net_a_payer` (un bulletin) et
/// `L;matricule;rubrique;base;sal;pat` (une ligne d'un bulletin déjà déclaré). Séparateur `;` ou tabulation ; lignes vides
/// et `#` ignorées. Erreur : « ligne N : … » en clair.
pub fn lire_fichier(texte: &str) -> Result<Vec<OfficielBulletinBody>, String> {
    let mut bulletins: Vec<OfficielBulletinBody> = Vec::new();
    let mut vues = 0usize;
    for (i, brut) in texte.lines().enumerate() {
        let l = brut.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        vues += 1;
        if vues > LIGNES_MAX {
            return Err(format!(
                "Plus de {LIGNES_MAX} lignes : découpez le fichier."
            ));
        }
        let n = i + 1;
        let c: Vec<&str> = l.split([';', '\t']).map(str::trim).collect();
        let m = |k: usize, nom: &str| -> Result<i64, String> {
            c.get(k)
                .and_then(|v| centimes(v))
                .ok_or_else(|| format!("ligne {n} : {nom} illisible (attendu 1234,56)."))
        };
        match c[0].to_ascii_uppercase().as_str() {
            "B" => {
                if c.len() != 7 {
                    return Err(format!("ligne {n} : un bulletin « B » a 7 colonnes."));
                }
                if c[1].is_empty() {
                    return Err(format!("ligne {n} : matricule vide."));
                }
                if bulletins.iter().any(|b| b.matricule == c[1]) {
                    return Err(format!("ligne {n} : matricule {} déjà déclaré.", c[1]));
                }
                bulletins.push(OfficielBulletinBody {
                    matricule: c[1].to_string(),
                    brut_centimes: m(2, "brut")?,
                    net_social_centimes: m(3, "net social")?,
                    net_imposable_centimes: m(4, "net imposable")?,
                    pas_centimes: m(5, "PAS")?,
                    net_a_payer_centimes: m(6, "net à payer")?,
                    lignes: vec![],
                });
            }
            "L" => {
                if c.len() != 6 {
                    return Err(format!("ligne {n} : une ligne « L » a 6 colonnes."));
                }
                if c[2].is_empty() {
                    return Err(format!("ligne {n} : rubrique vide."));
                }
                let ligne = OfficielLigneBody {
                    rubrique: c[2].to_string(),
                    base_centimes: m(3, "base")?,
                    montant_sal_centimes: m(4, "montant salarié")?,
                    montant_pat_centimes: m(5, "montant patronal")?,
                };
                match bulletins.iter_mut().find(|b| b.matricule == c[1]) {
                    Some(b) => b.lignes.push(ligne),
                    None => {
                        return Err(format!(
                            "ligne {n} : le bulletin du matricule {} doit être déclaré (« B ») avant ses lignes.",
                            c[1]
                        ))
                    }
                }
            }
            _ => return Err(format!("ligne {n} : commencez par B ou L.")),
        }
    }
    if bulletins.is_empty() {
        return Err("Le fichier ne contient aucun bulletin.".into());
    }
    Ok(bulletins)
}

/// Lit les cumuls repris : une ligne `matricule;code;montant` (code du moteur en minuscules, montant en euros).
pub fn lire_cumuls(texte: &str) -> Result<Vec<CumulRepriseBody>, String> {
    let mut v = Vec::new();
    for (i, brut) in texte.lines().enumerate() {
        let l = brut.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        let n = i + 1;
        let c: Vec<&str> = l.split([';', '\t']).map(str::trim).collect();
        if c.len() != 3 || c[0].is_empty() {
            return Err(format!("ligne {n} : attendu matricule;code;montant."));
        }
        let code_ok = (3..=60).contains(&c[1].len())
            && c[1]
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_');
        if !code_ok {
            return Err(format!(
                "ligne {n} : code de cumul invalide (minuscules, chiffres, _)."
            ));
        }
        let montant = centimes(c[2])
            .ok_or_else(|| format!("ligne {n} : montant illisible (attendu 1234,56)."))?;
        v.push(CumulRepriseBody {
            matricule: c[0].to_string(),
            code: c[1].to_string(),
            montant_centimes: montant,
        });
    }
    if v.is_empty() {
        return Err("Aucun cumul à reprendre.".into());
    }
    Ok(v)
}

pub fn libelle_critere(code: &str) -> &'static str {
    match code {
        "K-RH1" => "Net à payer",
        "K-RH2" => "Ligne de bulletin",
        "K-RH3" => "Brut, net social, net imposable, PAS",
        "manquant_officiel" => "Bulletin absent de l'export officiel",
        "quarantaine" => "Matricule inconnu de ScolIA",
        _ => "Critère inconnu",
    }
}

pub fn libelle_etat_comparaison(code: &str) -> &'static str {
    match code {
        "ouverte" => "En cours",
        "close" => "Close",
        _ => "État inconnu",
    }
}

pub fn ton_comparaison(c: &ComparaisonDto) -> TonEtat {
    if c.etat == "close" {
        TonEtat::Ok
    } else if c.ecarts_ouverts == 0 {
        TonEtat::Info
    } else {
        TonEtat::Avertissement
    }
}

/// Explication d'un écart : 10 à 500 caractères (le serveur revérifie).
pub fn explication_valide(t: &str) -> bool {
    (10..=500).contains(&t.trim().chars().count())
}

/// « 12 sur 14 » : conformes sur total.
pub fn ratio(conformes: u32, total: u32) -> String {
    format!("{conformes} sur {total}")
}

/// Le clôturer n'est possible que sans écart ouvert.
pub fn peut_clore(c: &ComparaisonDto) -> bool {
    c.etat == "ouverte" && c.ecarts_ouverts == 0
}

/// Écart en euros avec signe explicite (« +1,20 € »).
pub fn phrase_ecart(centimes: Option<i64>) -> String {
    match centimes {
        None => "—".into(),
        Some(c) => {
            let s = if c < 0 { "-" } else { "+" };
            let a = c.unsigned_abs();
            format!("{s}{},{:02} €", a / 100, a % 100)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants() {
        assert_eq!(centimes("1 234,56"), Some(123_456));
        assert_eq!(centimes("0"), Some(0));
        assert_eq!(centimes("-3,5"), Some(-350));
        assert_eq!(centimes("1,234"), None);
        assert_eq!(centimes(""), None);
        assert_eq!(centimes("abc"), None);
        assert_eq!(centimes("1\u{202f}234,56"), Some(123_456));
        assert_eq!(centimes("-1\u{a0}000"), Some(-100_000));
    }

    #[test]
    fn explication() {
        assert!(!explication_valide("trop peu"));
        assert!(explication_valide("arrondi du logiciel"));
        assert!(!explication_valide(&"x".repeat(501)));
    }

    #[test]
    fn fichier_valide() {
        let t = "# export\nB;M01;2500,00;2000,00;2100,00;0;1950,50\nL;M01;maladie;100;10,5;0\nL;M01;retraite;100;1;2";
        let b = lire_fichier(t).unwrap();
        assert_eq!(b.len(), 1);
        assert_eq!(b[0].net_a_payer_centimes, 195_050);
        assert_eq!(b[0].lignes.len(), 2);
        assert_eq!(b[0].lignes[0].montant_sal_centimes, 1050);
    }

    #[test]
    fn fichier_refuse_en_clair() {
        assert!(lire_fichier("").is_err());
        assert!(lire_fichier("X;1").unwrap_err().contains("ligne 1"));
        assert!(lire_fichier("L;M01;r;1;1;1").unwrap_err().contains("avant"));
        assert!(lire_fichier("B;M01;1;1;1;1")
            .unwrap_err()
            .contains("7 colonnes"));
        let doublon = "B;M01;1;1;1;1;1\nB;M01;1;1;1;1;1";
        assert!(lire_fichier(doublon).unwrap_err().contains("déjà"));
        assert!(lire_fichier("B;M01;x;1;1;1;1")
            .unwrap_err()
            .contains("brut"));
    }

    #[test]
    fn cumuls() {
        let v = lire_cumuls("M01;brut_annuel;12000,50\n# c\nM02;pas_annuel;0").unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].montant_centimes, 1_200_050);
        assert!(lire_cumuls("M01;Brut;1").is_err());
        assert!(lire_cumuls("M01;ab;1").is_err());
        assert!(lire_cumuls("").is_err());
    }

    #[test]
    fn phrases() {
        assert_eq!(phrase_ecart(Some(120)), "+1,20 €");
        assert_eq!(phrase_ecart(Some(-5)), "-0,05 €");
        assert_eq!(phrase_ecart(None), "—");
        assert_eq!(ratio(3, 4), "3 sur 4");
    }
}
