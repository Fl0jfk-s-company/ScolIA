//! Présentation de la reprise par fichier : décodage du tableur, CSV des écarts, libellés.

use ent_types::reprise_fichiers::{LigneEcart, LigneHistorique};

/// UTF-8, sinon l'encodage des tableurs Windows (Windows-1252), fréquent à l'export.
pub fn texte(octets: &[u8]) -> String {
    match std::str::from_utf8(octets) {
        Ok(t) => t.to_string(),
        Err(_) => octets.iter().map(|o| windows_1252(*o)).collect(),
    }
}

fn windows_1252(o: u8) -> char {
    match o {
        0x80 => '€',
        0x85 => '…',
        0x8C => 'Œ',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x96 => '–',
        0x97 => '—',
        0x9C => 'œ',
        0x9F => 'Ÿ',
        _ => char::from(o),
    }
}

/// Cellule de tableur ; une valeur qui commencerait une formule est désamorcée.
fn cellule(v: &str) -> String {
    let v = if v.starts_with(['=', '+', '-', '@', '\t']) {
        format!("'{v}")
    } else {
        v.to_string()
    };
    format!("\"{}\"", v.replace('"', "\"\""))
}

pub fn ecarts_csv(lignes: &[LigneEcart]) -> String {
    let mut s = String::from("Ligne;Personne;Motif\n");
    for l in lignes {
        s.push_str(&format!(
            "{};{};{}\n",
            l.numero,
            cellule(&l.personne),
            cellule(&l.motif)
        ));
    }
    s
}

/// Adresse « data: » d'un CSV (BOM pour les tableurs).
pub fn adresse_csv(contenu: &str) -> String {
    let mut s = String::from("data:text/csv;charset=utf-8,%EF%BB%BF");
    for o in contenu.bytes() {
        if o.is_ascii_alphanumeric() || matches!(o, b'-' | b'_' | b'.' | b'~') {
            s.push(char::from(o));
        } else {
            s.push_str(&format!("%{o:02X}"));
        }
    }
    s
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "essai" => "essai à blanc",
        "applique" => "reprise",
        "annule" => "annulée",
        _ => "",
    }
}

pub fn libelle_cote(c: &str) -> &'static str {
    if c == "fichier_seul" {
        "Dans le fichier, pas dans ScolIA"
    } else {
        "Dans ScolIA, pas dans le fichier"
    }
}

pub fn quand(l: &LigneHistorique) -> String {
    match (&l.date_debut, &l.date_fin) {
        (Some(a), Some(b)) if a != b => format!("{a} au {b}"),
        (Some(a), _) => a.clone(),
        _ => [l.annee.as_deref(), l.periode.as_deref()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" "),
    }
}

pub fn valeur(valeur: Option<String>, nombre: Option<f64>) -> String {
    [nombre.map(|n| format!("{n}")), valeur]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_export_windows_et_un_export_utf8() {
        assert_eq!(texte("Zoé".as_bytes()), "Zoé");
        assert_eq!(texte(&[b'Z', b'o', 0xE9, b' ', 0x92]), "Zoé ’");
    }

    #[test]
    fn le_csv_des_ecarts_desamorce_les_formules() {
        let s = ecarts_csv(&[LigneEcart {
            numero: 2,
            statut: "ecart".into(),
            motif: "x".into(),
            personne: "=1+1".into(),
        }]);
        assert!(s.contains("\"'=1+1\""), "{s}");
    }
}
