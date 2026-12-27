//! Rapprochement d'un nom de fichier avec un élève, **dans le navigateur** : rien ne sort. La proposition n'est faite
//! que si un seul élève a tous les mots de son nom et de son prénom dans le nom du fichier.

/// Mots en minuscules, sans accents ; tout ce qui n'est pas une lettre sépare.
pub fn mots(s: &str) -> Vec<String> {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ÿ' => 'y',
            'ñ' => 'n',
            c if c.is_alphabetic() => c,
            _ => ' ',
        })
        .collect::<String>()
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// `eleves` : (nom, prénom). Rend l'indice du seul élève reconnu ; deux candidats, aucune proposition.
pub fn proposer(fichier: &str, eleves: &[(String, String)]) -> Option<usize> {
    let base = fichier.rsplit_once('.').map_or(fichier, |(b, _)| b);
    let f = mots(base);
    let mut trouves = eleves.iter().enumerate().filter(|(_, (nom, prenom))| {
        let (n, p) = (mots(nom), mots(prenom));
        !n.is_empty() && !p.is_empty() && n.iter().chain(p.iter()).all(|m| f.contains(m))
    });
    let premier = trouves.next()?.0;
    trouves.next().is_none().then_some(premier)
}

/// Type du fichier d'après son extension ; `None` : non accepté.
pub fn type_mime(fichier: &str) -> Option<&'static str> {
    match fichier.rsplit_once('.')?.1.to_ascii_lowercase().as_str() {
        "pdf" => Some("application/pdf"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        _ => None,
    }
}

pub const FICHIERS_MAX: u32 = 40;

#[cfg(test)]
mod tests {
    use super::*;

    fn eleves() -> Vec<(String, String)> {
        [
            ("Durand", "Nora"),
            ("Le Gall", "Éloïse"),
            ("Martin", "Léo"),
            ("Martin", "Léa"),
        ]
        .iter()
        .map(|(n, p)| (n.to_string(), p.to_string()))
        .collect()
    }

    #[test]
    fn un_seul_eleve_reconnu_sinon_rien() {
        let e = eleves();
        assert_eq!(proposer("assurance_DURAND-nora 2026.pdf", &e), Some(0));
        assert_eq!(proposer("Eloise Le Gall.jpg", &e), Some(1));
        assert_eq!(proposer("martin.pdf", &e), None);
        assert_eq!(proposer("martin_lea_et_leo.pdf", &e), None);
        assert_eq!(proposer("scan0001.pdf", &e), None);
        assert_eq!(type_mime("a.PDF"), Some("application/pdf"));
        assert_eq!(type_mime("a.docx"), None);
    }
}
