//! Logique d'affichage pure des attestations (testée hors navigateur). Le serveur reste la référence pour toute règle.

use chrono::NaiveDate;
use ent_types::paiements_attestation::LigneAttestationDto;

use crate::modules::finances::modele::euros;

pub const TYPES: [(&str, &str); 4] = [
    (
        "paiement",
        "Attestation de paiement (par élève et catégorie)",
    ),
    (
        "frais_garde",
        "Attestation de frais de garde (enfants de moins de 6 ans)",
    ),
    ("quitus", "Situation de compte (aucune somme due)"),
    ("releve", "Relevé de compte"),
];

pub fn libelle_type(t: &str) -> &'static str {
    match t {
        "paiement" => "Attestation de paiement",
        "frais_garde" => "Attestation de frais de garde",
        "quitus" => "Situation de compte",
        "releve" => "Relevé de compte",
        _ => "Attestation",
    }
}

/// `JJ/MM/AAAA` (ou `AAAA-MM-JJ`) → date ; vide → `None`.
pub fn analyser_date(s: &str) -> Result<Option<NaiveDate>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(s, "%d/%m/%Y")
        .or_else(|_| NaiveDate::parse_from_str(s, "%Y-%m-%d"))
        .map(Some)
        .map_err(|_| format!("Date illisible : « {s} » (attendu JJ/MM/AAAA)."))
}

/// Le nom lisible d'une catégorie d'article ; une catégorie inconnue s'affiche telle quelle.
fn libelle_categorie(c: &str) -> &str {
    match c {
        "scolarite" => "Scolarité",
        "restauration" => "Restauration",
        "internat" => "Internat",
        "activite" => "Activités",
        "frais" => "Frais",
        "bourse" => "Bourse",
        "reduction" => "Réduction",
        "autre" => "Autre",
        autre => autre,
    }
}

/// Une ligne de détail : élève, catégorie, jour éventuel, montant.
pub fn titre_ligne(l: &LigneAttestationDto) -> String {
    let mut p = Vec::new();
    if let Some(e) = &l.eleve_libelle {
        p.push(e.clone());
    }
    p.push(libelle_categorie(&l.categorie).to_string());
    if let Some(j) = l.jour {
        p.push(j.format("%d/%m/%Y").to_string());
    }
    format!("{} : {}", p.join(" — "), euros(l.montant_centimes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_dates_se_lisent_dans_les_deux_formats() {
        assert_eq!(
            analyser_date("01/09/2026"),
            Ok(NaiveDate::from_ymd_opt(2026, 9, 1))
        );
        assert_eq!(
            analyser_date("2026-09-01"),
            Ok(NaiveDate::from_ymd_opt(2026, 9, 1))
        );
        assert_eq!(analyser_date("  "), Ok(None));
        assert!(analyser_date("31/02/2026").is_err());
    }

    #[test]
    fn une_ligne_ne_montre_que_des_montants() {
        let l = LigneAttestationDto {
            rang: 1,
            eleve_id: None,
            eleve_libelle: Some("Léa Martin".into()),
            categorie: "garderie".into(),
            jour: None,
            montant_centimes: 12_345,
        };
        assert!(titre_ligne(&l).starts_with("Léa Martin — garderie : "));
        assert_eq!(libelle_type("quitus"), "Situation de compte");
    }
}
