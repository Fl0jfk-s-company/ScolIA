//! Logique d'écran pure des modèles de documents traduits (sans Leptos ni réseau). Les contrôles de création sont
//! alignés **exactement** sur le serveur (`ent-db::inclusion_in8d`) : le serveur reste l'autorité, l'écran évite
//! l'aller-retour et dit le bon message (un texte vide n'est pas « 8000 caractères au plus »).

use ent_types::inclusion::{
    ModeleTraduitDto, NouveauModeleTraduitDto, DOCUMENTS_MODELES, TEXTE_MODELE_MAX,
};

/// Langues écrites de droite à gauche (le texte porte `dir="rtl"` ; sinon `auto`).
const LANGUES_RTL: [&str; 7] = ["ar", "fa", "he", "ur", "ps", "ku", "sd"];

pub fn libelle_document(code: &str) -> &'static str {
    match code {
        "convocation_reunion" => "Convocation à une réunion",
        "invitation_ess" => "Invitation à l'équipe de suivi (ESS)",
        "information_dispositif" => "Information sur un dispositif",
        "accord_famille" => "Accord de la famille",
        "compte_rendu_reunion" => "Compte rendu de réunion",
        _ => "Document",
    }
}

/// Documents proposés, dans l'ordre d'affichage : (code, libellé).
pub fn documents() -> Vec<(String, String)> {
    DOCUMENTS_MODELES
        .iter()
        .map(|c| (c.to_string(), libelle_document(c).to_string()))
        .collect()
}

pub fn sens_texte(langue: &str) -> &'static str {
    if LANGUES_RTL.contains(&langue) {
        "rtl"
    } else {
        "auto"
    }
}

/// Code de langue accepté par le serveur : 2 ou 3 lettres ASCII minuscules, **sans** trim ni mise en minuscules
/// (`FR` et ` fr` sont refusés) ; le format seulement, pas l'appartenance à l'ISO 639.
pub fn langue_valide(l: &str) -> bool {
    (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_lowercase())
}

/// Nombre de points de code du texte tel qu'il sera envoyé (après trim).
pub fn longueur_texte(texte: &str) -> usize {
    texte.trim().chars().count()
}

/// Erreurs par champ d'un formulaire de création.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErreursCreation {
    pub document: Option<String>,
    pub langue: Option<String>,
    pub texte: Option<String>,
}

impl ErreursCreation {
    pub fn vide(&self) -> bool {
        self.document.is_none() && self.langue.is_none() && self.texte.is_none()
    }
}

/// Contrôle local ; en cas de succès, le corps à envoyer (texte trimmé).
pub fn verifier_creation(
    code: &str,
    langue: &str,
    texte: &str,
) -> Result<NouveauModeleTraduitDto, ErreursCreation> {
    let mut e = ErreursCreation::default();
    if !DOCUMENTS_MODELES.contains(&code) {
        e.document = Some("Choisissez un document.".into());
    }
    if !langue_valide(langue) {
        e.langue = Some("Code de langue de 2 ou 3 lettres minuscules, sans espace (par exemple « ar », « uk », « ro »).".into());
    }
    let n = longueur_texte(texte);
    if n == 0 {
        e.texte = Some("Le texte est vide.".into());
    } else if n > TEXTE_MODELE_MAX {
        e.texte = Some(format!(
            "Le texte dépasse {TEXTE_MODELE_MAX} caractères ({n})."
        ));
    }
    if e.vide() {
        Ok(NouveauModeleTraduitDto {
            code: code.into(),
            langue: langue.into(),
            texte: texte.trim().into(),
        })
    } else {
        Err(e)
    }
}

/// Compteur affiché sous le champ : « 12 / 8000 caractères ».
pub fn compteur(texte: &str) -> String {
    format!(
        "{} / {} caractères",
        longueur_texte(texte),
        TEXTE_MODELE_MAX
    )
}

/// Modèles gardés par les filtres locaux (`""` = tous), triés par document (ordre de la liste fermée) puis langue.
pub fn filtrer<'a>(
    modeles: &'a [ModeleTraduitDto],
    document: &str,
    langue: &str,
) -> Vec<&'a ModeleTraduitDto> {
    let rang = |c: &str| {
        DOCUMENTS_MODELES
            .iter()
            .position(|d| *d == c)
            .unwrap_or(usize::MAX)
    };
    let mut v: Vec<&ModeleTraduitDto> = modeles
        .iter()
        .filter(|m| {
            (document.is_empty() || m.code == document) && (langue.is_empty() || m.langue == langue)
        })
        .collect();
    v.sort_by(|a, b| {
        rang(&a.code)
            .cmp(&rang(&b.code))
            .then_with(|| a.langue.cmp(&b.langue))
    });
    v
}

/// Langues présentes dans la liste, triées, sans doublon (choix du filtre).
pub fn langues_presentes(modeles: &[ModeleTraduitDto]) -> Vec<String> {
    let mut v: Vec<String> = modeles.iter().map(|m| m.langue.clone()).collect();
    v.sort();
    v.dedup();
    v
}

/// Erreur après laquelle la version a pu être créée quand même (délai, coupure, 5xx) : la liste est rechargée avant
/// de proposer de réessayer, sinon on créerait un doublon.
pub fn resultat_incertain(e: &ent_web_api::ApiError) -> bool {
    matches!(
        e,
        ent_web_api::ApiError::Reseau(_)
            | ent_web_api::ApiError::Serveur(..)
            | ent_web_api::ApiError::Decodage(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use uuid::Uuid;

    fn m(code: &str, langue: &str, version: i32) -> ModeleTraduitDto {
        ModeleTraduitDto {
            id: Uuid::nil(),
            code: code.into(),
            langue: langue.into(),
            version,
            texte: "x".into(),
            valide_le: Utc.with_ymd_and_hms(2026, 12, 4, 9, 0, 0).unwrap(),
        }
    }

    #[test]
    fn langue_comme_le_serveur() {
        for ok in ["fr", "ar", "uk", "ron"] {
            assert!(langue_valide(ok), "{ok}");
        }
        for ko in [
            "",
            "f",
            "FR",
            " fr",
            "fr ",
            "fra1",
            "français",
            "ab-c",
            "éé",
        ] {
            assert!(!langue_valide(ko), "{ko:?}");
        }
    }

    #[test]
    fn texte_trimme_et_compte_en_points_de_code() {
        assert_eq!(longueur_texte("  salut  "), 5);
        // Un caractère hors plan de base compte pour 1 (pas 2 unités UTF-16).
        assert_eq!(longueur_texte("😀"), 1);
        let ok = "é".repeat(TEXTE_MODELE_MAX);
        assert!(verifier_creation("invitation_ess", "ar", &ok).is_ok());
        let trop = "é".repeat(TEXTE_MODELE_MAX + 1);
        assert!(verifier_creation("invitation_ess", "ar", &trop)
            .unwrap_err()
            .texte
            .unwrap()
            .contains("dépasse"));
    }

    #[test]
    fn texte_vide_dit_vide_pas_8000() {
        let e = verifier_creation("invitation_ess", "ar", "   \n ").unwrap_err();
        assert_eq!(e.texte.as_deref(), Some("Le texte est vide."));
    }

    #[test]
    fn creation_valide_envoie_le_texte_trimme() {
        let n = verifier_creation("accord_famille", "uk", "  Bonjour  ").unwrap();
        assert_eq!(
            (n.code.as_str(), n.langue.as_str(), n.texte.as_str()),
            ("accord_famille", "uk", "Bonjour")
        );
    }

    #[test]
    fn chaque_champ_a_son_erreur() {
        let e = verifier_creation("inconnu", "FR", "").unwrap_err();
        assert!(e.document.is_some() && e.langue.is_some() && e.texte.is_some());
        assert!(!e.vide());
    }

    #[test]
    fn sens_rtl_pour_les_langues_de_droite_a_gauche() {
        for l in ["ar", "fa", "he", "ur", "ps", "ku", "sd"] {
            assert_eq!(sens_texte(l), "rtl", "{l}");
        }
        assert_eq!(sens_texte("uk"), "auto");
    }

    #[test]
    fn filtres_locaux_et_tri_stable() {
        let l = vec![
            m("compte_rendu_reunion", "ar", 1),
            m("convocation_reunion", "uk", 2),
            m("convocation_reunion", "ar", 1),
        ];
        let tout = filtrer(&l, "", "");
        let ordre: Vec<(&str, &str)> = tout
            .iter()
            .map(|x| (x.code.as_str(), x.langue.as_str()))
            .collect();
        assert_eq!(
            ordre,
            vec![
                ("convocation_reunion", "ar"),
                ("convocation_reunion", "uk"),
                ("compte_rendu_reunion", "ar")
            ]
        );
        assert_eq!(filtrer(&l, "convocation_reunion", "ar").len(), 1);
        assert_eq!(filtrer(&l, "", "ar").len(), 2);
        assert_eq!(
            langues_presentes(&l),
            vec!["ar".to_string(), "uk".to_string()]
        );
    }

    #[test]
    fn documents_tous_nommes() {
        for (c, l) in documents() {
            assert_ne!(l, "Document", "{c} sans libellé");
        }
    }

    #[test]
    fn apres_une_erreur_reseau_on_recharge() {
        use ent_web_api::ApiError;
        assert!(resultat_incertain(&ApiError::Reseau("coupure".into())));
        assert!(resultat_incertain(&ApiError::Serveur(502, "x".into())));
        assert!(!resultat_incertain(&ApiError::Invalide("x".into())));
        assert!(!resultat_incertain(&ApiError::Interdit("x".into())));
    }
}
