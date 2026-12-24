//! Délibération du conseil d'administration (V8a) et déclaration Ariane (V9a) : libellés et saisies. **Aucune règle
//! métier** : circuit public, caractère exécutoire, obligation de déclarer et garde « prête » sont ceux du serveur.
//! Aucune donnée d'élève.

use chrono::NaiveDate;
use ent_types::voyages::{
    ArianeLigneDto, ArianeSaisieDto, DeliberationLigneDto, DeliberationSaisieDto,
};

pub const DECISIONS: [(&str, &str); 2] =
    [("favorable", "Favorable"), ("defavorable", "Défavorable")];

fn opt(t: &str) -> Option<String> {
    let t = t.trim();
    (!t.is_empty()).then(|| t.to_string())
}

fn date(t: &str, nom: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| format!("{nom} : date invalide."))
}

fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn composer_deliberation(
    decision: &str,
    le: &str,
    reference: &str,
    transmise: &str,
) -> Result<DeliberationSaisieDto, String> {
    if !DECISIONS.iter().any(|(c, _)| *c == decision) {
        return Err("Choisissez la décision du conseil.".into());
    }
    let transmise_le = match transmise.trim() {
        "" => None,
        t => Some(date(t, "Transmission")?),
    };
    Ok(DeliberationSaisieDto {
        decision: decision.to_string(),
        deliberation_le: date(le, "Délibération")?,
        reference: opt(reference),
        transmise_le,
    })
}

pub fn ligne_deliberation(l: &DeliberationLigneDto) -> String {
    let decision = if l.decision == "favorable" {
        "Favorable"
    } else {
        "Défavorable"
    };
    let mut s = format!("{decision} · délibération du {}", jour(l.deliberation_le));
    if let Some(r) = l.reference.as_deref() {
        s.push_str(&format!(" · {r}"));
    }
    match (l.transmise_le, l.executoire_le) {
        (_, Some(e)) => s.push_str(&format!(" · exécutoire depuis le {}", jour(e))),
        (Some(t), None) => s.push_str(&format!(" · transmise le {}", jour(t))),
        (None, None) => s.push_str(" · pas encore transmise"),
    }
    s
}

pub fn composer_ariane(le: &str, reference: &str) -> Result<ArianeSaisieDto, String> {
    Ok(ArianeSaisieDto {
        declaree_le: date(le, "Déclaration")?,
        reference: opt(reference),
    })
}

pub fn ligne_ariane(l: &ArianeLigneDto) -> String {
    match l.action.as_str() {
        "declaree" => {
            let mut s = format!(
                "Déclarée le {}",
                l.declaree_le.map(jour).unwrap_or_else(|| "—".into())
            );
            if let Some(r) = l.reference.as_deref() {
                s.push_str(&format!(" · {r}"));
            }
            s
        }
        _ => format!("Retirée · {}", l.motif.as_deref().unwrap_or("sans motif")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deliberation() {
        assert!(composer_deliberation("", "2026-12-01", "", "").is_err());
        assert!(composer_deliberation("favorable", "01/12", "", "").is_err());
        assert!(composer_deliberation("favorable", "2026-12-01", "", "x").is_err());
        let s = composer_deliberation("favorable", "2026-12-01", " CA-3 ", "").unwrap();
        assert_eq!(
            (s.reference.as_deref(), s.transmise_le),
            (Some("CA-3"), None)
        );
    }

    #[test]
    fn ariane() {
        assert!(composer_ariane("", "").is_err());
        assert_eq!(composer_ariane("2026-12-01", "").unwrap().reference, None);
    }

    #[test]
    fn lignes() {
        let l = DeliberationLigneDto {
            id: uuid::Uuid::nil(),
            decision: "favorable".into(),
            deliberation_le: NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
            reference: None,
            transmise_le: None,
            executoire_le: None,
            cree_le: chrono::Utc::now(),
        };
        assert!(
            ligne_deliberation(&l).contains("01/12/2026")
                && ligne_deliberation(&l).contains("pas encore transmise")
        );
    }
}
