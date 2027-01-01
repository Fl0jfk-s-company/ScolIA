//! E7, E11, A14 — élève protégé, photos et coordonnées (`/web/eleves/{id}/protection`), suivi de l'établissement
//! (`/web/fiches/protection`) et exports nominatifs (`/web/fiches/exports`). Le serveur décide de tout : chaque
//! section ne s'affiche qu'à qui détient le droit, et chaque geste est rejugé.

mod exports;
mod fiche;
mod suivi;

pub use exports::PageExportsEleves;
pub use fiche::PageProtectionEleve;
pub use suivi::PageSuiviProtection;

use chrono::NaiveDate;

/// Motifs d'écart d'une photo (catalogue du serveur).
pub(crate) const MOTIFS_PHOTO: [(&str, &str); 8] = [
    ("non_conforme", "Non conforme"),
    ("illisible", "Illisible"),
    ("autre_personne", "Ce n'est pas l'élève"),
    ("refus_famille", "Refus de la famille"),
    ("remplacee", "Remplacée"),
    ("erreur_de_saisie", "Erreur de saisie"),
    ("demande_famille", "Demande de la famille"),
    ("autre", "Autre"),
];

pub(crate) const MOTIFS_LEVEE: [(&str, &str); 4] = [
    ("fin_de_mesure", "Fin de la mesure"),
    ("decision_levee", "Décision de levée"),
    ("erreur_de_saisie", "Erreur de saisie"),
    ("autre", "Autre"),
];

pub(crate) fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// Date facultative d'un champ de type date (vide = aucune).
pub(crate) fn date_facultative(texte: &str) -> Result<Option<NaiveDate>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date invalide.".to_string())
}

/// Usages après bascule de l'un d'eux ; les autres (dont « compte », réservé à l'élève) restent.
pub(crate) fn basculer_usage(usages: &[String], usage: &str) -> Vec<String> {
    let mut v: Vec<String> = usages.iter().filter(|u| *u != usage).cloned().collect();
    if v.len() == usages.len() {
        v.push(usage.to_string());
    }
    v
}

/// « Notifications, urgence » ; « aucun usage » sinon.
pub(crate) fn libelle_usages(usages: &[String]) -> String {
    if usages.is_empty() {
        "aucun usage".to_string()
    } else {
        format!("usages : {}", usages.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_usage_s_ajoute_ou_se_retire_sans_toucher_aux_autres() {
        let u = vec!["compte".to_string(), "notifications".to_string()];
        assert_eq!(basculer_usage(&u, "notifications"), ["compte"]);
        assert_eq!(
            basculer_usage(&u, "urgence"),
            ["compte", "notifications", "urgence"]
        );
        assert_eq!(libelle_usages(&[]), "aucun usage");
    }
}
