//! Logique pure de l'écran des incidents de prélèvement (aucune dépendance au navigateur).

use chrono::NaiveDate;
use ent_types::paiements_rtransactions::{MotifReferentielDto, ReferentielMotifsDto};
use ent_web_ui::TonEtat;

pub fn libelle_nature(n: &str) -> &'static str {
    match n {
        "reject" => "Rejet (avant règlement)",
        "return" => "Retour (après règlement)",
        "refund" => "Remboursement demandé par le payeur",
        "reversal" => "Annulation par l'établissement (après règlement)",
        "revocation" => "Révocation (avant règlement)",
        _ => "Inconnu",
    }
}

pub fn ton_nature(n: &str) -> TonEtat {
    match n {
        "reject" | "return" => TonEtat::Mal,
        "refund" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_suite(s: &str) -> &'static str {
    match s {
        "representation" => "À représenter (nouvelle pré-notification)",
        "paiement_manuel" => "Retour au paiement manuel",
        "echeance_rouverte" => "Échéance rouverte",
        _ => "Inconnu",
    }
}

pub fn libelle_enquete(s: &str) -> &'static str {
    match s {
        "ouverte" => "Enquête ouverte : preuve à joindre",
        "preuve_jointe" => "Preuve jointe : à conclure",
        "close_fondee" => "Close : réclamation fondée (mandat révoqué)",
        "close_non_fondee" => "Close : non fondée (mandat réactivé)",
        _ => "Inconnu",
    }
}

pub fn libelle_fenetre(f: &str) -> &'static str {
    match f {
        "8_semaines" => "8 semaines (sans condition)",
        "13_mois" => "13 mois (prélèvement non autorisé)",
        _ => "",
    }
}

/// Les natures que la comptabilité enregistre, dans l'ordre d'affichage.
pub const NATURES: [(&str, &str); 5] = [
    ("reject", "Rejet (avant règlement)"),
    ("return", "Retour (jusqu'à 5 jours ouvrés après règlement)"),
    ("refund", "Remboursement (8 semaines ou 13 mois)"),
    ("reversal", "Annulation par l'établissement (N3)"),
    ("revocation", "Révocation avant règlement (N3)"),
];

pub fn est_geste_etablissement(nature: &str) -> bool {
    matches!(nature, "reversal" | "revocation")
}

/// Motifs du référentiel applicables à la nature choisie.
pub fn motifs_pour<'a>(r: &'a ReferentielMotifsDto, nature: &str) -> Vec<&'a MotifReferentielDto> {
    r.motifs
        .iter()
        .filter(|m| m.types.iter().any(|t| t == nature))
        .collect()
}

/// Jour saisi `AAAA-MM-JJ` (vide = aujourd'hui côté serveur).
pub fn jour_recevable(s: &str) -> Result<Option<NaiveDate>, &'static str> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(t, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "Date au format AAAA-MM-JJ.")
}

/// Contrôle de saisie avant l'envoi (le serveur juge de nouveau).
pub fn avis_recevable(
    nature: &str,
    code: &str,
    motif: &str,
    date: &str,
) -> Result<(), &'static str> {
    if nature.is_empty() || code.is_empty() {
        return Err("Choisissez la nature et le motif.");
    }
    if est_geste_etablissement(nature) && motif.trim().is_empty() {
        return Err("Un geste de l'établissement demande un motif.");
    }
    jour_recevable(date).map(|_| ())
}

pub fn euros(centimes: i64) -> String {
    format!("{},{:02}\u{a0}€", centimes / 100, (centimes % 100).abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn referentiel() -> ReferentielMotifsDto {
        ReferentielMotifsDto {
            version: "t".into(),
            motifs: vec![
                MotifReferentielDto {
                    code: "AM04".into(),
                    libelle: "Provision".into(),
                    definitif: false,
                    cause_etablissement: false,
                    types: vec!["reject".into(), "return".into()],
                },
                MotifReferentielDto {
                    code: "DUPL".into(),
                    libelle: "Double".into(),
                    definitif: false,
                    cause_etablissement: true,
                    types: vec!["reversal".into(), "revocation".into()],
                },
            ],
        }
    }

    #[test]
    fn motifs_filtres_par_nature() {
        let r = referentiel();
        assert_eq!(motifs_pour(&r, "reject").len(), 1);
        assert_eq!(motifs_pour(&r, "reversal")[0].code, "DUPL");
        assert!(motifs_pour(&r, "refund").is_empty());
    }

    #[test]
    fn saisie_controlee() {
        assert!(avis_recevable("", "AM04", "", "").is_err());
        assert!(avis_recevable("reject", "AM04", "", "").is_ok());
        assert!(avis_recevable("reversal", "DUPL", " ", "").is_err());
        assert!(avis_recevable("reversal", "DUPL", "double", "2030-03-05").is_ok());
        assert!(avis_recevable("reject", "AM04", "", "05/03/2030").is_err());
        assert_eq!(jour_recevable("").unwrap(), None);
    }

    #[test]
    fn libelles_connus() {
        for (n, _) in NATURES {
            assert_ne!(libelle_nature(n), "Inconnu");
        }
        assert_eq!(euros(12_005), "120,05\u{a0}€");
    }
}
