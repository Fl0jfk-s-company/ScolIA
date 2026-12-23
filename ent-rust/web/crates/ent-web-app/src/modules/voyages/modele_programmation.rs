//! Programmation annuelle (lot V10a) : libellés et composition des saisies. **Aucune règle métier** : combinaisons
//! forme/destination, droits, vote du conseil (public) et budget global sont ceux du serveur. Aucune donnée d'élève.

use chrono::NaiveDate;
use ent_types::voyages::{
    IndicateursDto, ProgrammationDecisionDto, ProgrammationDto, ProgrammationSaisieDto,
};

use super::budget::modele::euros;

pub const FORMES: [(&str, &str); 2] = [
    ("sans_nuitee", "Sortie sans nuitée"),
    ("voyage", "Voyage avec nuitées"),
];

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "proposee" => "Proposé",
        "validee" => "Validé",
        "refusee" => "Refusé",
        "retiree" => "Retiré",
        "realisee" => "Réalisé",
        _ => "—",
    }
}

pub fn libelle_forme(forme: &str) -> &'static str {
    FORMES
        .iter()
        .find(|(c, _)| *c == forme)
        .map(|(_, l)| *l)
        .unwrap_or("Forme inconnue")
}

/// Un projet qui attend une décision ou peut encore être retiré.
pub fn en_attente(p: &ProgrammationDto) -> bool {
    p.etat == "proposee"
}

pub fn retirable(p: &ProgrammationDto) -> bool {
    matches!(p.etat.as_str(), "proposee" | "validee")
}

pub fn ligne(p: &ProgrammationDto, destination: &str) -> String {
    let mut s = format!(
        "{} · {} · {} · {}",
        p.titre,
        libelle_forme(&p.forme),
        destination,
        euros(p.budget_previsionnel_centimes)
    );
    if let Some(n) = p.effectif_prevu {
        s.push_str(&format!(" · {n} élèves prévus"));
    }
    s.push_str(&format!(" · {}", libelle_etat(&p.etat)));
    if let Some(m) = p.decision_motif.as_deref().filter(|m| !m.is_empty()) {
        s.push_str(&format!(" ({m})"));
    }
    s
}

fn opt(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

pub fn composer_projet(
    titre: &str,
    forme: &str,
    destination: &str,
    effectif: &str,
    budget: &str,
) -> Result<ProgrammationSaisieDto, String> {
    if titre.trim().is_empty() {
        return Err("Donnez un titre au projet.".into());
    }
    let effectif_prevu = match effectif.trim() {
        "" => None,
        t => Some(
            t.parse::<i32>()
                .map_err(|_| "L'effectif prévu doit être un nombre entier.".to_string())?,
        ),
    };
    Ok(ProgrammationSaisieDto {
        titre: titre.trim().to_string(),
        forme: forme.to_string(),
        destination: destination.to_string(),
        public_vise: None,
        objectifs: None,
        effectif_prevu,
        budget_previsionnel: opt(budget),
    })
}

/// Décision : un refus se motive ; la date de délibération (public) est lue telle quelle, le serveur décide si elle est exigée.
pub fn composer_decision(
    decision: &str,
    motif: &str,
    date: &str,
    reference: &str,
    version: i32,
) -> Result<ProgrammationDecisionDto, String> {
    if decision == "refuser" && motif.trim().is_empty() {
        return Err("Un refus doit être motivé.".into());
    }
    let deliberation_le = match date.trim() {
        "" => None,
        t => Some(
            NaiveDate::parse_from_str(t, "%Y-%m-%d")
                .map_err(|_| "Date de délibération invalide.".to_string())?,
        ),
    };
    Ok(ProgrammationDecisionDto {
        decision: decision.to_string(),
        motif: opt(motif),
        deliberation_le,
        reference: opt(reference),
        version,
    })
}

/// Taux de départ en points de base → « 92,5 % ».
pub fn pourcent(bps: i64) -> String {
    format!("{},{} %", bps / 100, (bps % 100) / 10)
}

pub fn resume_indicateurs(i: &IndicateursDto) -> Vec<String> {
    let mut v = vec![
        format!(
            "{} participant(s), dont {} parti(s)",
            i.participants, i.partis
        ),
        format!(
            "{} projet(s) proposé(s), {} validé(s)",
            i.programmation_proposee, i.programmation_validee
        ),
        format!(
            "Budget validé : {}",
            euros(i.programmation_budget_valide_centimes)
        ),
    ];
    if let Some(t) = i.taux_depart_bps {
        v.push(format!("Taux de départ : {}", pourcent(t)));
    }
    if let Some(c) = i.cout_moyen_centimes {
        v.push(format!("Coût moyen par participant : {}", euros(c)));
    }
    if let Some(a) = i.aides_centimes {
        v.push(format!("Aides accordées : {}", euros(a)));
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projet_valide_et_invalide() {
        assert!(composer_projet(" ", "voyage", "france", "", "").is_err());
        assert!(composer_projet("Rome", "voyage", "etranger", "x", "").is_err());
        let s = composer_projet(" Rome ", "voyage", "etranger", "30", " 12500,50 ").unwrap();
        assert_eq!(
            (
                s.titre.as_str(),
                s.effectif_prevu,
                s.budget_previsionnel.as_deref()
            ),
            ("Rome", Some(30), Some("12500,50"))
        );
    }

    #[test]
    fn decision() {
        assert!(composer_decision("refuser", " ", "", "", 1).is_err());
        assert!(composer_decision("valider", "", "pas une date", "", 1).is_err());
        let d = composer_decision("valider", "", "2026-12-01", "CA-12", 2).unwrap();
        assert_eq!((d.version, d.reference.as_deref()), (2, Some("CA-12")));
        assert!(d.deliberation_le.is_some());
    }

    #[test]
    fn pourcentages() {
        assert_eq!(pourcent(9250), "92,5 %");
        assert_eq!(pourcent(10000), "100,0 %");
    }

    #[test]
    fn etats() {
        assert_eq!(libelle_etat("validee"), "Validé");
        assert_eq!(libelle_etat("zzz"), "—");
    }
}
