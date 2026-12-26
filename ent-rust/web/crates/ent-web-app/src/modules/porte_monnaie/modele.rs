//! Logique d'affichage pure du porte-monnaie (testée hors navigateur). Le serveur reste la référence pour toute règle.

use ent_types::paiements_porte_monnaie::{EtatSolde, MouvementDto};
use ent_web_ui::TonEtat;

/// Types de service proposés pour le prix du repas.
pub const KINDS: [(&str, &str); 5] = [
    ("midi", "Repas du midi"),
    ("soir", "Repas du soir"),
    ("etude", "Étude"),
    ("garderie", "Garderie"),
    ("autre", "Autre"),
];

pub fn libelle_tarif(kind: &str) -> &'static str {
    KINDS
        .iter()
        .find(|k| k.0 == kind)
        .map(|k| k.1)
        .unwrap_or("Autre")
}

pub fn texte_etat(e: EtatSolde) -> &'static str {
    match e {
        EtatSolde::Ok => "Solde suffisant",
        EtatSolde::Bas => "Solde bas : à recharger",
        EtatSolde::SousPlancher => "Solde négatif : à régulariser",
    }
}

/// Jamais « Mal » pour un repas : un solde négatif est une alerte, pas un blocage (R-F20).
pub fn ton_etat(e: EtatSolde) -> TonEtat {
    match e {
        EtatSolde::Ok => TonEtat::Ok,
        EtatSolde::Bas | EtatSolde::SousPlancher => TonEtat::Avertissement,
    }
}

pub fn libelle_mouvement(m: &MouvementDto) -> String {
    let base = match m.nature.as_str() {
        "recharge" => match m.moyen.as_deref() {
            Some("especes") => "Recharge (espèces)".to_string(),
            Some("cheque") => "Recharge (chèque)".to_string(),
            Some("virement") => "Recharge (virement)".to_string(),
            Some("cb") => "Recharge (carte)".to_string(),
            _ => "Recharge".to_string(),
        },
        "debit" => "Repas".to_string(),
        "contre_passation" => "Annulation".to_string(),
        _ => "Mouvement".to_string(),
    };
    if m.annule {
        format!("{base} (annulée)")
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use uuid::Uuid;

    fn mvt(nature: &str, moyen: Option<&str>, annule: bool) -> MouvementDto {
        MouvementDto {
            id: Uuid::nil(),
            numero: "M000001".into(),
            nature: nature.into(),
            montant_centimes: 100,
            jour: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            moyen: moyen.map(str::to_string),
            reference: None,
            motif: None,
            annule,
            solde_apres_centimes: 100,
        }
    }

    #[test]
    fn un_solde_negatif_n_est_jamais_une_erreur_bloquante() {
        assert_eq!(ton_etat(EtatSolde::SousPlancher), TonEtat::Avertissement);
        assert_eq!(ton_etat(EtatSolde::Ok), TonEtat::Ok);
        assert!(texte_etat(EtatSolde::SousPlancher).contains("régulariser"));
    }

    #[test]
    fn les_mouvements_se_lisent() {
        assert_eq!(
            libelle_mouvement(&mvt("recharge", Some("cheque"), false)),
            "Recharge (chèque)"
        );
        assert_eq!(
            libelle_mouvement(&mvt("recharge", Some("cheque"), true)),
            "Recharge (chèque) (annulée)"
        );
        assert_eq!(libelle_mouvement(&mvt("debit", None, false)), "Repas");
        assert_eq!(libelle_tarif("midi"), "Repas du midi");
        assert_eq!(libelle_tarif("inconnu"), "Autre");
    }
}
