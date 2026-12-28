//! Premier degré (taux d'encadrement, délais, suivi de l'IEN, note d'organisation DSDEN) : libellés et saisie.
//! **Aucune règle métier** : taux, délais, écarts, caractère bloquant : serveur. L'écran ne fait que dire ce que le serveur calcule.

use chrono::NaiveDate;
use ent_web_api::{
    DelaiDirecteurDto, EncadrementDto, EvaluationIenDto, IenLigneDto, TransmissionDsdenDto,
};

pub const APPLICATIONS: [(&str, &str); 3] = [
    ("auto", "Selon le profil de l'établissement"),
    ("oui", "Toujours appliquer"),
    ("non", "Ne jamais appliquer"),
];

pub const EVENEMENTS_IEN: [(&str, &str); 3] = [
    ("depose", "Dossier déposé auprès de l'IEN"),
    ("reponse_favorable", "Réponse favorable de l'IEN"),
    ("reponse_defavorable", "Réponse défavorable de l'IEN"),
];

/// Date saisie dans un champ `date` natif (`AAAA-MM-JJ`).
pub fn lire_date(t: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d")
        .map_err(|_| "Indiquez une date valide.".to_string())
}

/// Référence facultative : vide = absente.
pub fn lire_reference(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn libelle_taux(t: Option<&str>) -> &'static str {
    match t {
        Some("maternelle") => "taux de la maternelle",
        Some("elementaire") => "taux de l'élémentaire",
        _ => "niveau des élèves inconnu",
    }
}

pub fn libelle_ecart_encadrement(code: &str) -> &'static str {
    match code {
        "taux_incalculable" => {
            "Le niveau des élèves est inconnu : le taux d'encadrement ne peut pas être calculé."
        }
        "adultes_insuffisants" => "Le nombre d'adultes est inférieur au taux d'encadrement.",
        "aucun_enseignant" => "Au moins un enseignant doit encadrer la sortie.",
        _ => "Écart d'encadrement.",
    }
}

pub fn libelle_ecart_ien(code: &str) -> &'static str {
    match code {
        "depot_en_retard" => "Le dossier n'a pas été déposé dans le délai.",
        "reponse_attendue" => "La réponse de l'IEN n'est pas enregistrée.",
        "reponse_en_retard" => "La réponse est arrivée après l'échéance.",
        "reponse_defavorable" => "La dernière réponse de l'IEN est défavorable.",
        _ => "Écart dans le suivi de l'IEN.",
    }
}

/// « 3 adultes présents sur 4 requis (taux de la maternelle), 12 élèves ».
pub fn phrase_encadrement(e: &EncadrementDto) -> String {
    let mut s = if e.taux.is_none() {
        format!(
            "{} adulte(s) présent(s), taux non calculable (niveau des élèves inconnu), pour {} élève(s) ; {} enseignant(s).",
            e.adultes, e.eleves, e.enseignants
        )
    } else {
        format!(
            "{} adulte(s) présent(s), {} requis ({}), pour {} élève(s) ; {} enseignant(s).",
            e.adultes,
            e.adultes_requis,
            libelle_taux(e.taux.as_deref()),
            e.eleves,
            e.enseignants
        )
    };
    if e.exception_proximite {
        s.push_str(" Sortie de proximité d'une demi-journée : le taux n'est qu'un avertissement.");
    }
    s
}

pub fn phrase_delai(d: &DelaiDirecteurDto) -> String {
    if d.conforme {
        format!(
            "Délai respecté : {} jour(s) avant le départ, {} exigé(s).",
            d.jours_restants, d.minimum_jours
        )
    } else {
        format!(
            "Délai insuffisant : {} jour(s) avant le départ, {} exigé(s).",
            d.jours_restants, d.minimum_jours
        )
    }
}

pub fn phrase_echeances_ien(i: &EvaluationIenDto) -> String {
    format!(
        "Dépôt du dossier au plus tard le {} ; réponse attendue au plus tard le {}.",
        date_fr(i.depot_limite),
        date_fr(i.reponse_limite)
    )
}

pub fn libelle_evenement_ien(code: &str) -> &'static str {
    EVENEMENTS_IEN
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Événement", |(_, l)| *l)
}

pub fn ligne_ien(l: &IenLigneDto) -> String {
    let mut s = format!(
        "{} le {}",
        libelle_evenement_ien(&l.evenement),
        date_fr(l.le)
    );
    if let Some(r) = &l.reference {
        s.push_str(&format!(" (réf. {r})"));
    }
    s
}

pub fn ligne_transmission(t: &TransmissionDsdenDto) -> String {
    let mut s = format!("Note transmise à la DSDEN le {}", date_fr(t.transmise_le));
    if let Some(r) = &t.reference {
        s.push_str(&format!(" (réf. {r})"));
    }
    s
}

pub const DESTINATION_A_CORRIGER: &str =
    "Le pays saisi borde la France : la destination devrait être « Zone frontalière ».";

#[cfg(test)]
mod tests {
    use super::*;

    fn enc() -> EncadrementDto {
        EncadrementDto {
            taux: Some("maternelle".into()),
            eleves: 12,
            adultes: 3,
            enseignants: 1,
            adultes_requis: 4,
            exception_proximite: false,
            ecarts: vec!["adultes_insuffisants".into()],
        }
    }

    #[test]
    fn dates_et_references() {
        assert!(lire_date("2026-13-40").is_err());
        assert_eq!(
            lire_date(" 2026-03-02 ").unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 2).unwrap()
        );
        assert_eq!(lire_reference("  "), None);
        assert_eq!(lire_reference(" X1 "), Some("X1".to_string()));
    }

    #[test]
    fn encadrement_dit_present_et_requis() {
        let s = phrase_encadrement(&enc());
        assert!(s.contains("3 adulte(s) présent(s), 4 requis"));
        assert!(s.contains("taux de la maternelle"));
        assert!(!s.contains("proximité"));
        let mut e = enc();
        e.exception_proximite = true;
        e.taux = None;
        let s = phrase_encadrement(&e);
        assert!(s.contains("proximité") && s.contains("taux non calculable"));
        assert!(!s.contains("requis"));
    }

    #[test]
    fn ecarts_connus_et_inconnus() {
        assert!(libelle_ecart_encadrement("aucun_enseignant").contains("enseignant"));
        assert_eq!(libelle_ecart_encadrement("x"), "Écart d'encadrement.");
        assert!(libelle_ecart_ien("reponse_defavorable").contains("défavorable"));
    }

    #[test]
    fn delai() {
        let ok = DelaiDirecteurDto {
            minimum_jours: 3,
            jours_restants: 5,
            conforme: true,
        };
        assert!(phrase_delai(&ok).starts_with("Délai respecté"));
        let ko = DelaiDirecteurDto {
            conforme: false,
            ..ok
        };
        assert!(phrase_delai(&ko).starts_with("Délai insuffisant"));
    }

    #[test]
    fn historique_ien() {
        let l = IenLigneDto {
            id: uuid::Uuid::nil(),
            evenement: "reponse_favorable".into(),
            le: NaiveDate::from_ymd_opt(2026, 3, 2).unwrap(),
            reference: Some("A-12".into()),
            cree_le: chrono::Utc::now(),
        };
        assert_eq!(
            ligne_ien(&l),
            "Réponse favorable de l'IEN le 02/03/2026 (réf. A-12)"
        );
    }
}
