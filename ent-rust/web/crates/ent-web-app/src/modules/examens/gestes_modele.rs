//! Logique d'écran des gestes d'examen (aménagements, incidents) : pure et testée.

use chrono::NaiveDate;
use ent_types::examens::MesureRefDto;
use ent_web_api::{DecisionAmenagement, MesureDecision, MesureLue};

/// Examens pour lesquels une autorité rend une décision. Le serveur accepte tout code bien formé.
pub const EXAMENS_AMENAGEABLES: [(&str, &str); 8] = [
    ("dnb", "Diplôme national du brevet"),
    ("cfg", "Certificat de formation générale"),
    ("bac_general", "Baccalauréat général"),
    ("bac_techno", "Baccalauréat technologique"),
    ("bac_pro", "Baccalauréat professionnel"),
    ("eaf", "Épreuves anticipées (première)"),
    ("cap", "CAP"),
    ("bts", "BTS"),
];

pub fn libelle_examen(code: &str) -> &str {
    EXAMENS_AMENAGEABLES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| l)
}

fn libelle_mesure(code: &str, refs: &[MesureRefDto]) -> String {
    refs.iter()
        .find(|m| m.code == code)
        .map_or_else(|| code.to_string(), |m| m.libelle.clone())
}

fn valeur_lisible(valeur: f64) -> String {
    if valeur < 1.0 {
        format!("{} %", (valeur * 100.0).round())
    } else {
        format!("{valeur} min")
    }
}

pub fn phrase_mesure(m: &MesureLue, refs: &[MesureRefDto]) -> String {
    let mut t = libelle_mesure(&m.code, refs);
    if let Some(v) = m.valeur {
        t.push_str(&format!(" ({})", valeur_lisible(v)));
    }
    if m.statut == "refusee" {
        t.push_str(" : refusée");
    }
    t
}

pub fn etat_decision(d: &DecisionAmenagement, jour: NaiveDate) -> &'static str {
    if d.remplacee {
        "Remplacée"
    } else if d.recours_issue.as_deref() == Some("annulee") {
        "Annulée en recours"
    } else if d.valable_jusqu_au.is_some_and(|f| f < jour) {
        "Expirée"
    } else if d.recours_depose_le.is_some() && d.recours_issue.is_none() {
        "En vigueur, recours en cours"
    } else {
        "En vigueur"
    }
}

/// Une case cochée avec sa valeur saisie : « 33 » ou « 1/3 » pour une majoration, des minutes pour une pause.
pub fn valeur_de_mesure(unite: &str, saisie: &str) -> Result<Option<f64>, String> {
    let s = saisie.trim().replace(',', ".");
    match unite {
        "aucun" | "" => Ok(None),
        "fraction" => {
            let v = match s.split_once('/') {
                Some((a, b)) => match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
                    (Ok(a), Ok(b)) if b > 0.0 => a / b,
                    _ => return Err("Majoration : un pourcentage ou une fraction (1/3).".into()),
                },
                None => {
                    s.trim_end_matches('%')
                        .trim()
                        .parse::<f64>()
                        .map_err(|_| "Majoration : un pourcentage ou une fraction (1/3).")?
                        / 100.0
                }
            };
            // Un tiers saisi « 33 » ou « 33,33 » reste un tiers.
            let v = if (v - 1.0 / 3.0).abs() < 0.005 {
                1.0 / 3.0
            } else {
                v
            };
            if v > 0.0 && v <= 1.0 / 3.0 + 1e-9 {
                Ok(Some(v))
            } else {
                Err("La majoration de temps ne dépasse pas un tiers.".into())
            }
        }
        _ => s
            .parse::<f64>()
            .ok()
            .filter(|v| *v > 0.0)
            .map(Some)
            .ok_or_else(|| "Indiquez un nombre positif.".to_string()),
    }
}

/// `choix` : (code, unité, cochée, saisie, refusée).
pub fn mesures_saisies(
    choix: &[(String, String, bool, String, bool)],
) -> Result<Vec<MesureDecision>, String> {
    let mut v = Vec::new();
    for (code, unite, cochee, saisie, refusee) in choix {
        if !cochee {
            continue;
        }
        v.push(MesureDecision {
            code: code.clone(),
            valeur: if *refusee && saisie.trim().is_empty() {
                None
            } else {
                valeur_de_mesure(unite, saisie)?
            },
            statut: if *refusee { "refusee" } else { "accordee" }.to_string(),
        });
    }
    if v.is_empty() {
        return Err("Cochez au moins une mesure.".into());
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_majoration_se_saisit_en_pourcentage_ou_en_fraction_et_plafonne_au_tiers() {
        assert_eq!(valeur_de_mesure("fraction", "1/3"), Ok(Some(1.0 / 3.0)));
        assert_eq!(valeur_de_mesure("fraction", "33"), Ok(Some(1.0 / 3.0)));
        assert_eq!(valeur_de_mesure("fraction", "25 %"), Ok(Some(0.25)));
        assert!(valeur_de_mesure("fraction", "50").is_err());
        assert_eq!(valeur_de_mesure("minutes", "10"), Ok(Some(10.0)));
        assert_eq!(valeur_de_mesure("aucun", "n'importe"), Ok(None));
    }

    #[test]
    fn une_decision_porte_au_moins_une_mesure() {
        assert!(mesures_saisies(&[]).is_err());
        let v = mesures_saisies(&[(
            "tiers".into(),
            "fraction".into(),
            true,
            "1/3".into(),
            false,
        )])
        .unwrap();
        assert_eq!(v[0].statut, "accordee");
    }
}
