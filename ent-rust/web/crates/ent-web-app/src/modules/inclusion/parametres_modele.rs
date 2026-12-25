//! Logique d'écran pure des réglages d'inclusion (sans Leptos ni réseau). Contrôles alignés sur le serveur
//! (`ent-db::inclusion_in1::inclusion_parametres_modifier_for_actor`) ; le serveur reste l'autorité.

use ent_types::inclusion::{ModifierParametresInclusionDto, ParametresInclusionDto};

pub const RAPPEL_MIN: i32 = 1;
pub const RAPPEL_MAX: i32 = 365;
pub const DELAI_MIN: i32 = 0;
pub const DELAI_MAX: i32 = 90;
pub const LIBELLE_MAX: usize = 120;

/// Mode de production du document : (code, libellé).
pub fn modes() -> Vec<(String, String)> {
    vec![
        ("scolia".into(), "Rédigé et signé dans ScolIA".into()),
        (
            "lpi".into(),
            "Rédigé dans le livret de parcours inclusif (LPI)".into(),
        ),
    ]
}

/// Organisation des AESH : (code, libellé) ; `""` = non renseigné.
pub fn organisations() -> Vec<(String, String)> {
    vec![
        (String::new(), "Non renseignée".into()),
        (
            "pial".into(),
            "PIAL (pôle inclusif d'accompagnement localisé)".into(),
        ),
        ("pas".into(), "PAS (pôle d'appui à la scolarité)".into()),
        ("autre".into(), "Autre".into()),
    ]
}

/// Valeurs saisies (toutes en texte, comme dans les champs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saisie {
    pub mode: String,
    pub rappel: String,
    pub delai: String,
    pub organisation: String,
    pub libelle: String,
}

impl Saisie {
    pub fn depuis(p: &ParametresInclusionDto) -> Self {
        Self {
            mode: p.mode_document.clone(),
            rappel: p.rappel_jours.to_string(),
            delai: p.delai_convocation_jours.to_string(),
            organisation: p.organisation_aesh_code.clone().unwrap_or_default(),
            libelle: p.organisation_aesh_libelle.clone().unwrap_or_default(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Erreurs {
    pub rappel: Option<String>,
    pub delai: Option<String>,
    pub libelle: Option<String>,
    pub mode: Option<String>,
}

impl Erreurs {
    pub fn vide(&self) -> bool {
        self.rappel.is_none()
            && self.delai.is_none()
            && self.libelle.is_none()
            && self.mode.is_none()
    }
}

fn entier(t: &str, min: i32, max: i32, nom: &str) -> Result<i32, String> {
    match t.trim().parse::<i32>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(format!("{nom} : un nombre entier de {min} à {max}.")),
    }
}

/// Contrôle local ; en cas de succès, le corps à envoyer. `direction` : seule la direction change le mode du
/// document (le référent le voit, ne le modifie pas) ; `lu` : valeurs lues, dont la version.
pub fn verifier(
    s: &Saisie,
    lu: &ParametresInclusionDto,
    direction: bool,
) -> Result<ModifierParametresInclusionDto, Erreurs> {
    let mut e = Erreurs::default();
    if !matches!(s.mode.as_str(), "scolia" | "lpi") {
        e.mode = Some("Choisissez un mode.".into());
    } else if !direction && s.mode != lu.mode_document {
        e.mode = Some("Seule la direction change le mode du document.".into());
    }
    let rappel = entier(&s.rappel, RAPPEL_MIN, RAPPEL_MAX, "Rappel (jours)");
    let delai = entier(
        &s.delai,
        DELAI_MIN,
        DELAI_MAX,
        "Délai de convocation (jours)",
    );
    if let Err(m) = &rappel {
        e.rappel = Some(m.clone());
    }
    if let Err(m) = &delai {
        e.delai = Some(m.clone());
    }
    let libelle = s.libelle.trim();
    let code = (!s.organisation.is_empty()).then(|| s.organisation.clone());
    if let Some(c) = &code {
        if !matches!(c.as_str(), "pial" | "pas" | "autre") {
            e.libelle = Some("Type d'organisation inconnu.".into());
        }
    }
    if !libelle.is_empty() {
        if code.is_none() {
            e.libelle = Some("Un nom d'organisation suppose son type : choisissez-le.".into());
        } else if libelle.chars().count() > LIBELLE_MAX || s.libelle.contains(['\r', '\n']) {
            e.libelle = Some(format!(
                "Nom de l'organisation : {LIBELLE_MAX} caractères au plus, sur une seule ligne."
            ));
        }
    }
    if !e.vide() {
        return Err(e);
    }
    Ok(ModifierParametresInclusionDto {
        version_lue: lu.version,
        mode_document: s.mode.clone(),
        rappel_jours: rappel.unwrap_or_default(),
        delai_convocation_jours: delai.unwrap_or_default(),
        organisation_aesh_code: code,
        organisation_aesh_libelle: (!libelle.is_empty()).then(|| libelle.to_string()),
    })
}

/// Le mode du document engage l'établissement : changer de mode demande une confirmation.
pub fn change_le_mode(s: &Saisie, lu: &ParametresInclusionDto) -> bool {
    s.mode != lu.mode_document
}

/// Vrai tant que l'établissement n'a rien enregistré (les valeurs affichées sont les défauts du serveur).
pub fn est_par_defaut(lu: &ParametresInclusionDto) -> bool {
    lu.version == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lu() -> ParametresInclusionDto {
        ParametresInclusionDto {
            mode_document: "scolia".into(),
            rappel_jours: 30,
            delai_convocation_jours: 15,
            organisation_aesh_code: None,
            organisation_aesh_libelle: None,
            version: 4,
        }
    }

    #[test]
    fn la_saisie_relue_se_renvoie_telle_quelle_avec_la_version() {
        let l = lu();
        let c = verifier(&Saisie::depuis(&l), &l, true).unwrap();
        assert_eq!(
            (c.version_lue, c.rappel_jours, c.delai_convocation_jours),
            (4, 30, 15)
        );
        assert_eq!(
            (c.organisation_aesh_code, c.organisation_aesh_libelle),
            (None, None)
        );
    }

    #[test]
    fn bornes_comme_le_serveur() {
        let l = lu();
        let mut s = Saisie::depuis(&l);
        for (r, d, ok) in [
            ("1", "0", true),
            ("365", "90", true),
            ("0", "15", false),
            ("366", "15", false),
            ("30", "-1", false),
            ("30", "91", false),
            ("abc", "15", false),
            ("", "15", false),
            ("3.5", "15", false),
        ] {
            s.rappel = r.into();
            s.delai = d.into();
            assert_eq!(verifier(&s, &l, true).is_ok(), ok, "{r}/{d}");
        }
    }

    #[test]
    fn un_referent_ne_change_pas_le_mode_mais_peut_regler_le_reste() {
        let l = lu();
        let mut s = Saisie::depuis(&l);
        s.mode = "lpi".into();
        assert!(verifier(&s, &l, false).unwrap_err().mode.is_some());
        assert!(verifier(&s, &l, true).is_ok());
        s.mode = "scolia".into();
        s.rappel = "60".into();
        assert!(verifier(&s, &l, false).is_ok());
    }

    #[test]
    fn libelle_d_organisation_suppose_un_type_et_tient_sur_une_ligne() {
        let l = lu();
        let mut s = Saisie::depuis(&l);
        s.libelle = "PIAL Nord".into();
        assert!(
            verifier(&s, &l, true).unwrap_err().libelle.is_some(),
            "sans type"
        );
        s.organisation = "pial".into();
        let c = verifier(&s, &l, true).unwrap();
        assert_eq!(c.organisation_aesh_code.as_deref(), Some("pial"));
        assert_eq!(c.organisation_aesh_libelle.as_deref(), Some("PIAL Nord"));
        s.libelle = "a\nb".into();
        assert!(verifier(&s, &l, true).is_err());
        s.libelle = "x".repeat(LIBELLE_MAX + 1);
        assert!(verifier(&s, &l, true).is_err());
        s.libelle = "x".repeat(LIBELLE_MAX);
        assert!(verifier(&s, &l, true).is_ok());
        // Un libellé blanc vaut « aucun ».
        s.libelle = "   ".into();
        assert_eq!(
            verifier(&s, &l, true).unwrap().organisation_aesh_libelle,
            None
        );
    }

    #[test]
    fn changer_de_mode_se_confirme() {
        let l = lu();
        let mut s = Saisie::depuis(&l);
        assert!(!change_le_mode(&s, &l));
        s.mode = "lpi".into();
        assert!(change_le_mode(&s, &l));
    }

    #[test]
    fn version_zero_dit_defauts() {
        let mut l = lu();
        assert!(!est_par_defaut(&l));
        l.version = 0;
        assert!(est_par_defaut(&l));
    }
}
