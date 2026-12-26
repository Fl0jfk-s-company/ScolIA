//! Logique d'écran pure des attestations (socle 22, C5), testée en natif.

use chrono::NaiveDate;
use ent_web_api::competences_c5::{Attestation, LigneSaisie, NouveauType};
use uuid::Uuid;

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "obtenue" => "Obtenue",
        "non_obtenue" => "Non obtenue",
        "dispense" => "Dispensé",
        "annulee" => "Annulée",
        _ => "Statut inconnu",
    }
}

pub fn options_statuts() -> Vec<(String, String)> {
    ["obtenue", "non_obtenue", "dispense"]
        .iter()
        .map(|s| (s.to_string(), libelle_statut(s).to_string()))
        .collect()
}

pub fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn ligne(a: &Attestation) -> String {
    let mut t = format!("{} — {}", a.type_libelle, libelle_statut(&a.statut));
    if let Some(d) = a.obtenue_le {
        t.push_str(&format!(", le {}", jour(d)));
    }
    if let Some(d) = a.valable_au {
        t.push_str(&format!(", valable jusqu'au {}", jour(d)));
    }
    if let Some(r) = a.reference_externe.as_deref() {
        t.push_str(&format!(" (réf. {r})"));
    }
    t
}

/// La date est exigée pour « obtenue » et interdite sinon.
pub fn date_obtention(statut: &str, texte: &str) -> Result<Option<NaiveDate>, String> {
    if statut != "obtenue" {
        return Ok(None);
    }
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Indiquez la date d'obtention.".to_string())
}

pub fn lignes_saisie(
    eleves: &[Uuid],
    statut: &str,
    date: &str,
    reference: &str,
) -> Result<Vec<LigneSaisie>, String> {
    if eleves.is_empty() {
        return Err("Cochez au moins un élève.".to_string());
    }
    let obtenue_le = date_obtention(statut, date)?;
    let reference_externe = Some(reference.trim().to_string()).filter(|r| !r.is_empty());
    Ok(eleves
        .iter()
        .map(|e| LigneSaisie {
            eleve_id: *e,
            statut: statut.to_string(),
            obtenue_le,
            reference_externe: reference_externe.clone(),
        })
        .collect())
}

pub fn nouveau_type(code: &str, libelle: &str, mois: &str) -> Result<NouveauType, String> {
    let code = code.trim().to_string();
    let libelle = libelle.trim().to_string();
    if code.is_empty() || libelle.is_empty() {
        return Err("Indiquez un code court et un libellé.".to_string());
    }
    let duree_validite_mois = match mois.trim() {
        "" => None,
        m => Some(
            m.parse::<i16>()
                .ok()
                .filter(|v| *v > 0)
                .ok_or_else(|| "La durée de validité est un nombre de mois.".to_string())?,
        ),
    };
    Ok(NouveauType {
        code,
        libelle,
        duree_validite_mois,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_date_est_exigee_pour_obtenue_et_ignoree_sinon() {
        assert!(lignes_saisie(&[Uuid::from_u128(1)], "obtenue", "", "").is_err());
        let l = lignes_saisie(&[Uuid::from_u128(1)], "dispense", "2026-10-01", " ").unwrap();
        assert_eq!(l[0].obtenue_le, None);
        assert_eq!(l[0].reference_externe, None);
        assert!(lignes_saisie(&[], "obtenue", "2026-10-01", "").is_err());
    }

    #[test]
    fn un_type_exige_code_libelle_et_une_duree_positive() {
        assert!(nouveau_type("", "X", "").is_err());
        assert!(nouveau_type("psc1", "PSC1", "0").is_err());
        assert_eq!(
            nouveau_type("psc1", "PSC1", "48")
                .unwrap()
                .duree_validite_mois,
            Some(48)
        );
    }
}
