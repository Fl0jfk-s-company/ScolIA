//! Logique d'écran pure des types de mission (socle 6, lot P11h, PRS-64) : natures proposées, libellés, corps de
//! création. Le serveur valide le code, les bornes et les droits ; l'écran évite seulement l'envoi d'un formulaire vide.

use ent_types::personnels_missions::{CreerTypeMissionBody, TypeMissionDto};

/// Natures de périmètre admissibles : (code serveur, libellé).
pub const NATURES: [(&str, &str); 8] = [
    ("etablissement", "Établissement"),
    ("site", "Site"),
    ("niveau", "Niveau"),
    ("classe", "Classe"),
    ("groupe", "Groupe"),
    ("eleves", "Élèves"),
    ("agents", "Agents"),
    ("discipline", "Discipline"),
];

pub fn libelle_nature(code: &str) -> &'static str {
    NATURES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Périmètre inconnu")
}

/// « Classe, Niveau » : les natures admises, dans l'ordre du serveur.
pub fn resume_natures(t: &TypeMissionDto) -> String {
    if t.perimetres_admis.is_empty() {
        return "Aucun périmètre".to_string();
    }
    t.perimetres_admis
        .iter()
        .map(|n| libelle_nature(n))
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn origine(t: &TypeMissionDto) -> &'static str {
    if t.fourni {
        "Fourni par ScolIA"
    } else {
        "Propre à l'établissement"
    }
}

/// Proposition de code à partir du libellé : minuscules sans accent, `_` entre les mots (le serveur reste juge).
pub fn code_propose(libelle: &str) -> String {
    let mut code = String::new();
    for c in libelle.trim().chars() {
        let c = match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c.to_ascii_lowercase(),
        };
        if c.is_ascii_alphanumeric() {
            code.push(c);
        } else if !code.ends_with('_') && !code.is_empty() {
            code.push('_');
        }
    }
    code.trim_end_matches('_').to_string()
}

/// Corps de création, ou la raison pour laquelle le formulaire n'est pas prêt.
pub fn corps_type(
    code: &str,
    libelle: &str,
    description: &str,
    natures: &[String],
    annuelle: bool,
    visible_familles: bool,
    visible_eleves: bool,
) -> Result<CreerTypeMissionBody, &'static str> {
    let libelle = libelle.trim();
    if libelle.is_empty() {
        return Err("Donnez un libellé au type de mission.");
    }
    let code = code.trim();
    let code = if code.is_empty() {
        code_propose(libelle)
    } else {
        code.to_string()
    };
    if code.is_empty() {
        return Err("Indiquez un code (lettres, chiffres et _).");
    }
    if natures.is_empty() {
        return Err("Cochez au moins un périmètre admis.");
    }
    let description = description.trim();
    Ok(CreerTypeMissionBody {
        code,
        libelle: libelle.to_string(),
        description: (!description.is_empty()).then(|| description.to_string()),
        perimetres_admis: natures.to_vec(),
        annuelle,
        visible_familles,
        visible_eleves,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn type_mission(fourni: bool, perimetres: &[&str]) -> TypeMissionDto {
        TypeMissionDto {
            id: Uuid::nil(),
            code: "referent".into(),
            libelle: "Référent".into(),
            description: None,
            perimetres_admis: perimetres.iter().map(|s| s.to_string()).collect(),
            cardinalite_max: None,
            annuelle: true,
            porte_un_role: false,
            visible_familles: false,
            visible_eleves: false,
            regle_eligibilite: "aucune".into(),
            effet_regle: "avertir".into(),
            proprietaire_socle: None,
            fourni,
            actif: true,
        }
    }

    #[test]
    fn chaque_nature_a_un_libelle() {
        for (c, _) in NATURES {
            assert_ne!(libelle_nature(c), "Périmètre inconnu", "{c}");
        }
        assert_eq!(libelle_nature("autre"), "Périmètre inconnu");
    }

    #[test]
    fn les_natures_et_l_origine_se_lisent() {
        let t = type_mission(true, &["classe", "niveau"]);
        assert_eq!(resume_natures(&t), "Classe, Niveau");
        assert_eq!(resume_natures(&type_mission(true, &[])), "Aucun périmètre");
        assert_eq!(origine(&t), "Fourni par ScolIA");
        assert_eq!(
            origine(&type_mission(false, &[])),
            "Propre à l'établissement"
        );
    }

    #[test]
    fn le_code_se_propose_depuis_le_libelle() {
        assert_eq!(code_propose("Référent numérique"), "referent_numerique");
        assert_eq!(
            code_propose("  Tuteur d'alternance !"),
            "tuteur_d_alternance"
        );
        assert_eq!(code_propose("!!!"), "");
    }

    #[test]
    fn le_formulaire_exige_libelle_et_perimetre() {
        let n = vec!["classe".to_string()];
        assert!(corps_type("", "", "", &n, true, false, false).is_err());
        assert!(corps_type("", "Référent", "", &[], true, false, false).is_err());
        assert!(corps_type("", "!!!", "", &n, true, false, false).is_err());
        let c = corps_type("", "Référent numérique", " ", &n, true, true, false).unwrap();
        assert_eq!(c.code, "referent_numerique");
        assert_eq!(c.description, None);
        assert!(c.annuelle && c.visible_familles && !c.visible_eleves);
        let c = corps_type("tuteur", "Tuteur", "Suit un élève", &n, false, false, true).unwrap();
        assert_eq!(c.code, "tuteur");
        assert_eq!(c.description.as_deref(), Some("Suit un élève"));
    }
}
