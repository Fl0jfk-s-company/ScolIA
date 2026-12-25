//! Logique d'écran pure de la fiche de rentrée (sans Leptos ni réseau), testée en natif.
//! Le serveur décide de tout (états, droits, cloisonnement) ; ces fonctions préparent libellés, ordre et contrôles de saisie.

use ent_types::fiche_rentree::{
    EnfantFicheDto, FicheRentreeDto, SectionFicheDto, SECTIONS_FICHE_RENTREE,
};

/// Libellé d'une section pour la famille.
pub fn libelle_section(code: &str) -> &'static str {
    match code {
        "coordonnees" => "Vos coordonnées (téléphone, e-mail)",
        "adresse" => "Votre adresse",
        "responsables" => "Les responsables de l'enfant",
        "urgence" => "Les personnes à prévenir en cas d'urgence",
        "remise" => "Les personnes autorisées à venir chercher l'enfant",
        "preferences" => "Vos préférences de contact",
        "consentements" => "Vos autorisations et consentements",
        "assurance" => "L'assurance scolaire",
        _ => "Autre information",
    }
}

/// Libellé d'un état de fiche pour la famille.
pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "a_faire" => "À faire",
        "en_cours" => "En cours",
        "envoyee" => "Envoyée à l'établissement",
        "traitee" => "Prise en compte par l'établissement",
        "dispensee" => "Dispensée",
        _ => "État inconnu",
    }
}

/// La famille peut encore répondre et envoyer.
pub fn modifiable(fiche: &FicheRentreeDto) -> bool {
    matches!(fiche.etat.as_str(), "a_faire" | "en_cours")
}

/// Nombre de sections sans réponse.
pub fn sections_restantes(fiche: &FicheRentreeDto) -> usize {
    fiche
        .sections
        .iter()
        .filter(|s| s.etat == "a_faire")
        .count()
}

/// L'envoi est proposé quand toutes les sections ont une réponse (le serveur revérifie).
pub fn peut_envoyer(fiche: &FicheRentreeDto) -> bool {
    modifiable(fiche) && !fiche.sections.is_empty() && sections_restantes(fiche) == 0
}

/// « Il reste 2 sections à confirmer » / « Toutes les sections sont confirmées ».
pub fn resume_restant(fiche: &FicheRentreeDto) -> String {
    match sections_restantes(fiche) {
        0 => "Toutes les sections sont confirmées : vous pouvez envoyer la fiche.".to_string(),
        1 => "Il reste 1 section à confirmer.".to_string(),
        n => format!("Il reste {n} sections à confirmer."),
    }
}

/// « Léa », « Léa et Tom », « Léa, Tom et Zoé » (ordre du serveur).
pub fn libelle_enfants(enfants: &[EnfantFicheDto]) -> String {
    let noms: Vec<&str> = enfants
        .iter()
        .map(|e| e.prenom.trim())
        .filter(|p| !p.is_empty())
        .collect();
    match noms.as_slice() {
        [] => "vos enfants".to_string(),
        [un] => (*un).to_string(),
        [debut @ .., dernier] => format!("{} et {}", debut.join(", "), dernier),
    }
}

/// Réponse à envoyer pour une section : `Err(message)` si la saisie est incomplète.
pub fn reponse_a_envoyer(
    choix: &str,
    remarque: &str,
) -> Result<(&'static str, Option<String>), &'static str> {
    match choix {
        "inchange" => Ok(("inchange", None)),
        "modifie" => {
            let r = remarque.trim();
            if r.is_empty() {
                Err("Décrivez ce qui a changé.")
            } else if r.chars().count() > 1000 {
                Err("Votre texte est trop long (1 000 caractères au plus).")
            } else {
                Ok(("modifie", Some(r.to_string())))
            }
        }
        _ => Err("Choisissez « Rien n'a changé » ou « Ça a changé »."),
    }
}

/// Valeur initiale du choix d'une section déjà répondue (vide si à faire).
pub fn choix_initial(s: &SectionFicheDto) -> &'static str {
    match s.etat.as_str() {
        "inchange" => "inchange",
        "modifie" => "modifie",
        _ => "",
    }
}

/// La saisie d'une section diffère-t-elle de la réponse connue du serveur ? (choix, et texte si « ça a changé »)
pub fn saisie_non_enregistree(s: &SectionFicheDto, choix: &str, remarque: &str) -> bool {
    choix != choix_initial(s)
        || (choix == "modifie" && remarque.trim() != s.remarque.as_deref().unwrap_or("").trim())
}

/// Année scolaire « AAAA-AAAA », deux années qui se suivent (même contrôle que le serveur).
pub fn annee_scolaire_valide(annee: &str) -> bool {
    let chiffres = |a: &str| a.len() == 4 && a.bytes().all(|b| b.is_ascii_digit());
    annee.split_once('-').is_some_and(|(d, f)| {
        chiffres(d) && chiffres(f) && d.parse::<u32>().ok().map(|a| a + 1) == f.parse::<u32>().ok()
    })
}

/// Sections cochables à l'ouverture d'une campagne, dans l'ordre du serveur.
pub fn sections_proposees() -> Vec<(&'static str, &'static str)> {
    SECTIONS_FICHE_RENTREE
        .iter()
        .map(|c| (*c, libelle_section(c)))
        .collect()
}

/// Corps de l'ouverture : `Err` si l'année n'est pas « AAAA-AAAA » ou si aucune section n'est cochée.
pub fn validation_ouverture(annee: &str, cochees: &[&str]) -> Result<(), &'static str> {
    if !annee_scolaire_valide(annee.trim()) {
        return Err("Indiquez l'année scolaire sous la forme AAAA-AAAA (par exemple 2026-2027).");
    }
    if cochees.is_empty() {
        return Err("Cochez au moins une section à demander aux familles.");
    }
    Ok(())
}

/// Libellé d'un état de fiche pour le secrétariat.
pub fn libelle_etat_secretariat(etat: &str) -> &'static str {
    match etat {
        "a_faire" => "Pas commencée",
        "en_cours" => "En cours de remplissage",
        "envoyee" => "Reçue, à traiter",
        "traitee" => "Traitée",
        "dispensee" => "Dispensée",
        _ => "État inconnu",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn section(code: &str, etat: &str) -> SectionFicheDto {
        SectionFicheDto {
            section: code.into(),
            etat: etat.into(),
            remarque: None,
            repondue_le: None,
        }
    }

    fn fiche(etat: &str, sections: Vec<SectionFicheDto>) -> FicheRentreeDto {
        FicheRentreeDto {
            id: Uuid::nil(),
            annee_scolaire: "2026-2027".into(),
            message: None,
            cloture_prevue_le: None,
            etat: etat.into(),
            enfants: vec![],
            sections,
            envoyee_le: None,
        }
    }

    #[test]
    fn envoi_seulement_quand_tout_est_repondu() {
        let f = fiche(
            "en_cours",
            vec![
                section("coordonnees", "inchange"),
                section("urgence", "a_faire"),
            ],
        );
        assert!(!peut_envoyer(&f));
        assert_eq!(sections_restantes(&f), 1);
        assert_eq!(resume_restant(&f), "Il reste 1 section à confirmer.");
        let f = fiche(
            "en_cours",
            vec![
                section("coordonnees", "inchange"),
                section("urgence", "modifie"),
            ],
        );
        assert!(peut_envoyer(&f));
        assert!(resume_restant(&f).contains("envoyer la fiche"));
        // Une fiche envoyée ne se modifie plus ; une fiche sans section ne s'envoie pas.
        assert!(!peut_envoyer(&fiche(
            "envoyee",
            vec![section("coordonnees", "inchange")]
        )));
        assert!(!peut_envoyer(&fiche("a_faire", vec![])));
    }

    #[test]
    fn reponse_controlee_avant_envoi() {
        assert_eq!(
            reponse_a_envoyer("inchange", "ignoré"),
            Ok(("inchange", None))
        );
        assert!(reponse_a_envoyer("modifie", "   ").is_err());
        assert_eq!(
            reponse_a_envoyer("modifie", "  Nouveau numéro  "),
            Ok(("modifie", Some("Nouveau numéro".to_string())))
        );
        assert!(reponse_a_envoyer("modifie", &"x".repeat(1001)).is_err());
        assert!(reponse_a_envoyer("", "").is_err());
    }

    #[test]
    fn saisie_comparee_a_la_reponse_du_serveur() {
        let vide = section("adresse", "a_faire");
        assert!(!saisie_non_enregistree(&vide, "", ""));
        assert!(saisie_non_enregistree(&vide, "inchange", ""));
        let mut change = section("adresse", "modifie");
        change.remarque = Some("Nouvelle rue".into());
        assert!(!saisie_non_enregistree(
            &change,
            "modifie",
            " Nouvelle rue "
        ));
        assert!(saisie_non_enregistree(&change, "modifie", "Autre rue"));
        assert!(saisie_non_enregistree(&change, "inchange", "Nouvelle rue"));
        // Texte laissé dans le champ puis « rien n'a changé » enregistré : rien à enregistrer.
        assert!(!saisie_non_enregistree(
            &section("adresse", "inchange"),
            "inchange",
            "reste"
        ));
    }

    #[test]
    fn enfants_en_toutes_lettres() {
        let e = |p: &str| EnfantFicheDto {
            eleve_id: Uuid::nil(),
            prenom: p.into(),
        };
        assert_eq!(libelle_enfants(&[]), "vos enfants");
        assert_eq!(libelle_enfants(&[e("Léa")]), "Léa");
        assert_eq!(libelle_enfants(&[e("Léa"), e("Tom")]), "Léa et Tom");
        assert_eq!(
            libelle_enfants(&[e("Léa"), e("Tom"), e("Zoé")]),
            "Léa, Tom et Zoé"
        );
    }

    #[test]
    fn ouverture_exige_annee_et_sections() {
        assert!(validation_ouverture("", &["adresse"]).is_err());
        assert!(validation_ouverture("2026-2027", &[]).is_err());
        assert!(validation_ouverture(" 2026-2027 ", &["adresse"]).is_ok());
        for a in ["2026", "2026/2027", "2026-2028", "26-27", "+026-0027"] {
            assert!(validation_ouverture(a, &["adresse"]).is_err(), "{a}");
        }
        assert_eq!(sections_proposees().len(), SECTIONS_FICHE_RENTREE.len());
    }

    #[test]
    fn libelles_connus() {
        for c in SECTIONS_FICHE_RENTREE {
            assert_ne!(libelle_section(c), "Autre information", "{c}");
        }
        for e in ["a_faire", "en_cours", "envoyee", "traitee", "dispensee"] {
            assert_ne!(libelle_etat(e), "État inconnu");
            assert_ne!(libelle_etat_secretariat(e), "État inconnu");
        }
        assert_eq!(choix_initial(&section("adresse", "a_faire")), "");
        assert_eq!(choix_initial(&section("adresse", "modifie")), "modifie");
    }
}
