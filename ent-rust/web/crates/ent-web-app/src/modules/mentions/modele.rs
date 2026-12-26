//! Mise en page des mentions, sans Leptos : seules les informations saisies sont affichées.

use ent_types::mentions::{MentionsPubliquesDto, MentionsSaisieDto};

/// Ligne « libellé : valeur » affichée seulement quand la valeur existe.
pub fn lignes(paires: &[(&'static str, &Option<String>)]) -> Vec<(&'static str, String)> {
    paires
        .iter()
        .filter_map(|(l, v)| {
            v.as_deref()
                .map(str::trim)
                .filter(|t| !t.is_empty())
                .map(|t| (*l, t.to_string()))
        })
        .collect()
}

pub fn lignes_editeur(m: &MentionsPubliquesDto) -> Vec<(&'static str, String)> {
    lignes(&[
        ("Éditeur", &m.editeur_nom),
        ("Forme juridique", &m.forme_juridique),
        ("SIRET", &m.siret),
        ("UAI", &m.uai),
        ("Adresse", &m.adresse),
        ("Téléphone", &m.telephone),
        ("Courriel", &m.courriel),
        ("Directeur de la publication", &m.directeur_publication),
    ])
}

pub fn lignes_hebergeur(m: &MentionsPubliquesDto) -> Vec<(&'static str, String)> {
    lignes(&[
        ("Hébergeur", &m.hebergeur_nom),
        ("Adresse", &m.hebergeur_adresse),
        ("Téléphone", &m.hebergeur_telephone),
    ])
}

/// Paragraphes d'un texte libre : une ligne vide sépare deux paragraphes.
pub fn paragraphes(texte: &str) -> Vec<String> {
    texte
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string)
        .collect()
}

/// Saisie envoyée au serveur : les champs vides deviennent absents.
pub fn saisie(champs: [String; 9], version: i32) -> MentionsSaisieDto {
    let mut v = champs.into_iter().map(|t| {
        let t = t.trim().to_string();
        (!t.is_empty()).then_some(t)
    });
    let mut suivant = || v.next().flatten();
    MentionsSaisieDto {
        editeur_nom: suivant(),
        forme_juridique: suivant(),
        siret: suivant(),
        directeur_publication: suivant(),
        hebergeur_nom: suivant(),
        hebergeur_adresse: suivant(),
        hebergeur_telephone: suivant(),
        complement_mentions: suivant(),
        complement_confidentialite: suivant(),
        version_attendue: (version > 0).then_some(version),
    }
}

/// Contrôle de confort : le SIRET, s'il est saisi, compte quatorze chiffres.
pub fn siret_correct(saisie: &str) -> bool {
    let c: String = saisie.chars().filter(|c| !c.is_whitespace()).collect();
    c.is_empty() || (c.len() == 14 && c.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_information_absente_n_est_pas_affichee() {
        let m = MentionsPubliquesDto {
            editeur_nom: Some("Lycée de test".into()),
            siret: Some("   ".into()),
            ..Default::default()
        };
        assert_eq!(
            lignes_editeur(&m),
            vec![("Éditeur", "Lycée de test".to_string())]
        );
        assert!(lignes_hebergeur(&m).is_empty());
    }

    #[test]
    fn les_paragraphes_suivent_les_lignes_vides() {
        assert_eq!(paragraphes("Un.\n\n\n Deux. \n"), vec!["Un.", "Deux."]);
        assert!(paragraphes("  ").is_empty());
    }

    #[test]
    fn la_saisie_garde_l_ordre_des_champs() {
        let mut champs: [String; 9] = Default::default();
        champs[3] = " Camille Martin ".into();
        champs[8] = "Texte".into();
        let s = saisie(champs, 0);
        assert_eq!(s.directeur_publication.as_deref(), Some("Camille Martin"));
        assert_eq!(s.complement_confidentialite.as_deref(), Some("Texte"));
        assert!(s.editeur_nom.is_none() && s.version_attendue.is_none());
        assert_eq!(saisie(Default::default(), 3).version_attendue, Some(3));
    }

    #[test]
    fn siret() {
        assert!(siret_correct(""));
        assert!(siret_correct("123 456 789 00012"));
        assert!(!siret_correct("123"));
    }
}
