//! Logique d'écran des gestes sur un élève : construction des envois à partir des saisies. Aucune
//! règle métier : le serveur valide les dates, les droits et les incompatibilités.

use chrono::NaiveDate;
use ent_types::identite::ChampsIdentiteBody;
use ent_web_api::JoursGrille;

/// Régimes proposés, code puis libellé.
pub const REGIMES: [(&str, &str); 4] = [
    ("externe", "Externe"),
    ("demi_pension", "Demi-pensionnaire"),
    ("interne", "Interne"),
    ("interne_externe", "Interne externé"),
];

pub const DEROGATIONS: [(&str, &str); 4] = [
    ("demenagement", "Déménagement"),
    ("raison_medicale", "Raison médicale"),
    ("situation_familiale", "Situation familiale"),
    ("decision_etablissement", "Décision de l'établissement"),
];

pub const MOTIFS_CORRECTION: [(&str, &str); 6] = [
    ("faute_de_frappe", "Faute de frappe"),
    ("casse_accents", "Majuscules ou accents"),
    ("erreur_de_transcription", "Erreur de transcription"),
    ("d_apres_piece", "D'après une pièce justificative"),
    ("erreur_d_import", "Erreur d'import"),
    ("autre", "Autre (à préciser)"),
];

pub const MOTIFS_CHAMBRE: [(&str, &str); 7] = [
    ("rentree", "Rentrée"),
    ("demande_eleve", "Demande de l'élève"),
    ("conflit", "Conflit entre élèves"),
    ("travaux", "Travaux"),
    ("sante", "Autre raison personnelle"),
    ("relogement", "Relogement"),
    ("autre", "Autre"),
];

/// Libellé d'un régime, y compris l'ancienne écriture « demi_pensionnaire » ; un code inconnu
/// (régime propre à l'établissement) est rendu tel quel.
pub fn libelle_regime(code: &str) -> &str {
    match code {
        "demi_pensionnaire" => "Demi-pensionnaire",
        _ => REGIMES
            .iter()
            .find(|(c, _)| *c == code)
            .map_or(code, |(_, l)| l),
    }
}

/// Choix pour une liste déroulante, avec une première ligne vide.
pub fn options(vide: &str, liste: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut o = vec![(String::new(), vide.to_string())];
    o.extend(liste.iter().map(|(c, l)| (c.to_string(), l.to_string())));
    o
}

/// Saisie d'une date `AAAA-MM-JJ` (champ de type date).
pub fn date(texte: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").map_err(|_| format!("Indiquez {quoi}."))
}

/// Saisies d'une correction d'identité : un champ laissé vide n'est pas modifié.
#[derive(Clone, Debug, Default)]
pub struct SaisieIdentite {
    pub nom_naissance: String,
    pub nom_usage: String,
    /// Prénoms séparés par des virgules.
    pub prenoms: String,
    pub sexe: String,
    pub date_naissance: String,
    pub commune: String,
}

fn non_vide(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

pub fn champs_identite(s: &SaisieIdentite) -> Result<ChampsIdentiteBody, String> {
    let prenoms: Vec<String> = s.prenoms.split(',').filter_map(non_vide).collect();
    let date_naissance = match non_vide(&s.date_naissance) {
        Some(d) => Some(Some(date(&d, "une date de naissance valide")?)),
        None => None,
    };
    let champs = ChampsIdentiteBody {
        nom_naissance: non_vide(&s.nom_naissance),
        nom_usage: non_vide(&s.nom_usage).map(Some),
        prenoms: (!prenoms.is_empty()).then_some(prenoms),
        sexe: non_vide(&s.sexe).map(Some),
        date_naissance,
        naissance_commune: non_vide(&s.commune).map(Some),
        ..Default::default()
    };
    if champs == ChampsIdentiteBody::default() {
        return Err("Remplissez au moins un champ à corriger.".into());
    }
    Ok(champs)
}

/// Résumé lisible d'une grille : « lun, mar, jeu » ou « aucun jour ».
pub fn jours_lisibles(j: &JoursGrille) -> String {
    let l: Vec<&str> = [
        (j.lun, "lundi"),
        (j.mar, "mardi"),
        (j.mer, "mercredi"),
        (j.jeu, "jeudi"),
        (j.ven, "vendredi"),
        (j.sam, "samedi"),
        (j.dim, "dimanche"),
    ]
    .into_iter()
    .filter_map(|(oui, n)| oui.then_some(n))
    .collect();
    if l.is_empty() {
        "aucun jour".to_string()
    } else {
        l.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_champ_vide_nest_pas_envoye() {
        let s = SaisieIdentite {
            prenoms: " Harry , James ".into(),
            ..Default::default()
        };
        let c = champs_identite(&s).unwrap();
        assert_eq!(c.prenoms, Some(vec!["Harry".into(), "James".into()]));
        assert_eq!(c.nom_usage, None);
        assert_eq!(c.sexe, None);
    }

    #[test]
    fn rien_a_corriger_est_refuse() {
        assert!(champs_identite(&SaisieIdentite::default()).is_err());
    }

    #[test]
    fn regimes_en_clair() {
        assert_eq!(libelle_regime("demi_pensionnaire"), "Demi-pensionnaire");
        assert_eq!(libelle_regime("demi_pension"), "Demi-pensionnaire");
        assert_eq!(libelle_regime("autre_regime"), "autre_regime");
    }

    #[test]
    fn date_invalide_refusee() {
        let s = SaisieIdentite {
            date_naissance: "31/12/2012".into(),
            ..Default::default()
        };
        assert!(champs_identite(&s).is_err());
    }

    #[test]
    fn jours_en_clair() {
        let j = JoursGrille {
            lun: true,
            jeu: true,
            ..Default::default()
        };
        assert_eq!(jours_lisibles(&j), "lundi, jeudi");
        assert_eq!(jours_lisibles(&JoursGrille::default()), "aucun jour");
    }
}
