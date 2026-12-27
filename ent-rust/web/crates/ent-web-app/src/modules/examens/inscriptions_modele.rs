//! Libellés et règles d'affichage des inscriptions aux examens nationaux. Le serveur décide ; ces fonctions n'ouvrent
//! que les gestes compatibles avec l'état affiché.

pub const EXAMENS_NATIONAUX: [(&str, &str); 7] = [
    ("dnb", "Diplôme national du brevet"),
    ("bac_general", "Baccalauréat général"),
    ("bac_techno", "Baccalauréat technologique"),
    ("bac_pro", "Baccalauréat professionnel"),
    ("eam", "Épreuve anticipée de mathématiques"),
    ("cap", "CAP"),
    ("autre", "Autre examen"),
];

pub const NATURES_OPTION: [(&str, &str); 6] = [
    ("specialite", "Spécialité"),
    ("option", "Option"),
    ("lv1", "Langue vivante A"),
    ("lv2", "Langue vivante B"),
    ("lv3", "Langue vivante C"),
    ("eps", "EPS"),
];

pub const NATURES_CORRECTION: [(&str, &str); 4] = [
    ("etat_civil", "État civil"),
    ("option", "Option ou spécialité"),
    ("serie", "Série ou spécialité de diplôme"),
    ("autre", "Autre"),
];

fn libelle_dans<'a>(table: &[(&str, &'a str)], code: &'a str) -> &'a str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

pub fn libelle_examen(code: &str) -> String {
    libelle_dans(&EXAMENS_NATIONAUX, code).to_string()
}

pub fn libelle_correction(code: &str) -> String {
    libelle_dans(&NATURES_CORRECTION, code).to_string()
}

/// `nature:code` rendu lisible.
pub fn libelle_option(brut: &str) -> String {
    match brut.split_once(':') {
        Some((n, c)) => format!("{} : {c}", libelle_dans(&NATURES_OPTION, n)),
        None => brut.to_string(),
    }
}

pub fn libelle_anomalie(code: &str) -> &'static str {
    match code {
        "ine_absent" => "INE manquant",
        "naissance_absente" => "Date de naissance manquante",
        "serie_absente" => "Série manquante",
        "aucune_option" => "Aucune spécialité ni option",
        _ => "Information manquante",
    }
}

pub fn libelle_etat(etat: &str, signee: bool) -> &'static str {
    match etat {
        "preparee" => "À saisir dans Cyclades",
        "saisie" => "Saisie déclarée, confirmation attendue",
        "confirmee" if signee => "Confirmation signée",
        "confirmee" => "Confirmation à signer",
        "deposee" => "Déposée dans Cyclades (déclaré)",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

pub fn options_selection(table: &[(&str, &str)]) -> Vec<(String, String)> {
    table
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_option_se_lit_sans_son_code_technique() {
        assert_eq!(libelle_option("lv1:anglais"), "Langue vivante A : anglais");
        assert_eq!(libelle_option("x:y"), "x : y");
    }

    #[test]
    fn l_etat_confirme_dit_s_il_reste_a_signer() {
        assert_eq!(libelle_etat("confirmee", false), "Confirmation à signer");
        assert_eq!(libelle_etat("confirmee", true), "Confirmation signée");
    }
}
