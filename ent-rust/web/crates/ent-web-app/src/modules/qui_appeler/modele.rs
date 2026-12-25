//! Recherche de l'annuaire « Qui appeler ? » : sans accents, avec les mots associés et une faute tolérée.
//! Logique pure, testée hors navigateur.

use ent_types::annuaire_tel::NumeroDto;

/// Numéros nationaux d'urgence, toujours affichés (le serveur n'y est pour rien).
pub const URGENCES: &[(&str, &str)] = &[
    ("SAMU", "15"),
    ("Police, gendarmerie", "17"),
    ("Pompiers", "18"),
    ("Urgence européenne", "112"),
    ("Urgence par SMS (sourds et malentendants)", "114"),
    ("Enfance en danger", "119"),
    ("Harcèlement et cyberharcèlement", "3018"),
];

/// Minuscules sans accents.
pub fn simplifier(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

/// Nombre de fautes (ajout, oubli, remplacement) entre deux mots, arrêté au-delà de `max`.
fn distance(a: &[char], b: &[char], max: usize) -> usize {
    if a.len().abs_diff(b.len()) > max {
        return max + 1;
    }
    let mut ligne: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut diag = ligne[0];
        ligne[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let haut = ligne[j + 1];
            ligne[j + 1] = (diag + usize::from(ca != cb))
                .min(haut + 1)
                .min(ligne[j] + 1);
            diag = haut;
        }
    }
    ligne[b.len()]
}

/// Score d'un mot cherché face à un mot connu : 0 = début exact, plus = moins bon ; `None` = sans rapport.
fn score_mot(cherche: &str, connu: &str) -> Option<usize> {
    if connu.starts_with(cherche) {
        return Some(0);
    }
    if connu.contains(cherche) {
        return Some(1);
    }
    let a: Vec<char> = cherche.chars().collect();
    let max = match a.len() {
        0..=3 => return None,
        4..=7 => 1,
        _ => 2,
    };
    let b: Vec<char> = connu.chars().collect();
    // La faute peut porter sur un début de mot encore incomplet.
    let debut: Vec<char> = b.iter().take(a.len()).copied().collect();
    let d = distance(&a, &b, max).min(distance(&a, &debut, max));
    (d <= max).then_some(1 + d)
}

/// Les entrées qui répondent à tous les mots saisis, les plus proches d'abord.
pub fn chercher(liste: &[NumeroDto], saisie: &str) -> Vec<NumeroDto> {
    let mots: Vec<String> = simplifier(saisie)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if mots.is_empty() {
        return liste.to_vec();
    }
    let mut trouves: Vec<(usize, NumeroDto)> = liste
        .iter()
        .filter_map(|n| {
            let texte = simplifier(&format!(
                "{} {} {} {}",
                n.libelle,
                n.synonymes.as_deref().unwrap_or(""),
                n.poste.as_deref().unwrap_or(""),
                n.ligne_directe.as_deref().unwrap_or("")
            ));
            let connus: Vec<&str> = texte
                .split(|c: char| !c.is_alphanumeric())
                .filter(|m| !m.is_empty())
                .collect();
            let mut total = 0;
            for m in &mots {
                total += connus.iter().filter_map(|c| score_mot(m, c)).min()?;
            }
            Some((total, n.clone()))
        })
        .collect();
    trouves.sort_by_key(|t| t.0);
    trouves.into_iter().map(|t| t.1).collect()
}

/// Adresse `tel:` d'un numéro affiché. Dans « +33 (0)2 35… », le « (0) » ne se compose pas.
pub fn lien_tel(n: &str) -> String {
    let n = if n.trim_start().starts_with('+') {
        n.replace("(0)", "")
    } else {
        n.to_string()
    };
    let chiffres: String = n
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '+')
        .collect();
    format!("tel:{chiffres}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn n(libelle: &str, mots: &str) -> NumeroDto {
        NumeroDto {
            id: Uuid::nil(),
            libelle: libelle.into(),
            categorie: "service".into(),
            poste: Some("214".into()),
            ligne_directe: None,
            portable: None,
            synonymes: Some(mots.into()),
            agent_id: None,
        }
    }

    #[test]
    fn trouve_sans_accent_par_mot_associe_et_avec_une_faute() {
        let l = vec![
            n("Vie scolaire", "CPE, absences"),
            n("Secrétariat", "certificat"),
            n("Infirmerie", "santé"),
        ];
        let noms = |q: &str| {
            chercher(&l, q)
                .into_iter()
                .map(|x| x.libelle)
                .collect::<Vec<_>>()
        };
        assert_eq!(noms("secretariat"), vec!["Secrétariat"]);
        assert_eq!(noms("absence"), vec!["Vie scolaire"]);
        assert_eq!(noms("infirmrie"), vec!["Infirmerie"]);
        assert_eq!(noms("vie cpe"), vec!["Vie scolaire"]);
        assert!(noms("comptabilite").is_empty());
        assert_eq!(noms("").len(), 3);
        assert_eq!(noms("214").len(), 3);
    }

    #[test]
    fn le_lien_d_appel_ne_garde_que_les_chiffres() {
        assert_eq!(lien_tel("02 35.12 (34)"), "tel:02351234");
        assert_eq!(lien_tel("+33 6 00"), "tel:+33600");
        assert_eq!(lien_tel("+33 (0)2 35 00"), "tel:+3323500");
    }
}
