//! Libellés et règles d'affichage des conseils de classe (sans état ni réseau).

pub const RACINE: &str = "/web/conseils-classe";

pub const PRESENCES: [(&str, &str); 4] = [
    ("present", "Présent"),
    ("distance", "À distance"),
    ("excuse", "Excusé"),
    ("absent", "Absent"),
];
pub const AVIS_EXAMEN: [(&str, &str); 4] = [
    ("", "Sans objet"),
    ("tres_favorable", "Très favorable"),
    ("favorable", "Favorable"),
    ("doit_faire_ses_preuves", "Doit faire ses preuves"),
];
pub const PROPOSITIONS: [(&str, &str); 5] = [
    ("", "Aucune saisie"),
    ("passage", "Passage"),
    ("redoublement", "Redoublement (motif obligatoire)"),
    ("orientation", "Orientation"),
    ("aucune", "Aucune proposition"),
];
pub const MOTIFS: [(&str, &str); 7] = [
    ("difficultes", "Difficultés"),
    ("progres", "Progrès"),
    ("comportement", "Comportement"),
    ("assiduite", "Assiduité"),
    ("orientation", "Orientation"),
    ("famille", "Situation familiale"),
    ("autre", "Autre"),
];
pub const ROLES: [(&str, &str); 4] = [
    ("professeur", "Professeur"),
    ("cpe", "CPE"),
    ("psyen", "Psychologue de l'Éducation nationale"),
    ("pp", "Professeur principal"),
];

pub fn libelle(table: &[(&str, &str)], code: &str) -> String {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.to_string())
}

pub fn libelle_role(code: &str) -> String {
    match code {
        "president" => "Président".into(),
        "secretaire" => "Secrétaire".into(),
        "invite_cas" => "Invité pour un élève".into(),
        _ => libelle(&ROLES, code),
    }
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "planifie" => "Planifié",
        "prepare" => "En préparation",
        "en_seance" => "En séance",
        "tenu" => "Tenu",
        "clos" => "Clos",
        "annule" => "Annulé",
        "reouvert" => "Rouvert",
        _ => "Inconnu",
    }
}

pub fn moyenne(x: Option<f64>) -> String {
    x.map(|v| {
        format!("{v:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    })
    .unwrap_or_else(|| "—".into())
}

/// Code d'une mention, tiré de son libellé (unique par établissement : deux mentions du même nom sont refusées).
pub fn code_de(libelle: &str) -> String {
    let code: String = libelle
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_ascii_alphanumeric() => c,
            _ => '_',
        })
        .take(40)
        .collect();
    code.trim_matches('_').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moyenne_a_la_francaise() {
        assert_eq!(moyenne(Some(14.0)), "14");
        assert_eq!(moyenne(Some(12.5)), "12,5");
        assert_eq!(moyenne(None), "—");
        assert_eq!(code_de("Félicitations du jury !"), "felicitations_du_jury");
    }
}
