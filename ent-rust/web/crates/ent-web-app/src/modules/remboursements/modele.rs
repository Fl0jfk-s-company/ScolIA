//! Logique pure de l'écran « remboursements et crédits » (aucune dépendance au navigateur).

use ent_web_ui::TonEtat;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "propose" => "À choisir",
        "accepte" => "Accepté",
        "en_lot" => "En cours de versement",
        "verse" => "Versé",
        "impute" => "Imputé sur une facture",
        "annule" => "Annulé",
        "refuse" => "Refusé",
        _ => "Inconnu",
    }
}

pub fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "verse" | "impute" => TonEtat::Ok,
        "propose" | "accepte" | "en_lot" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_motif(motif: &str) -> &'static str {
    match motif {
        "excedent_bourse" => "Excédent de bourse",
        "excedent_voyage" => "Excédent de voyage",
        "caution" => "Caution",
        "depart" => "Départ de l'élève",
        "trop_percu" => "Trop-perçu",
        "avoir" => "Avoir",
        _ => "Crédit",
    }
}

pub fn libelle_etat_lot(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "Brouillon",
        "a_valider" => "À valider",
        "valide" => "Validé",
        "genere" => "Fichier généré",
        "remis" => "Remis à la banque",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

/// Le payeur peut encore répondre à ce crédit.
pub fn peut_choisir(etat: &str) -> bool {
    etat == "propose"
}

/// Un IBAN saisi doit avoir une forme plausible avant l'envoi ; le serveur contrôle encore la clé modulo 97.
pub fn iban_plausible(iban: &str) -> bool {
    let net: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    (15..=34).contains(&net.len()) && net.chars().all(|c| c.is_ascii_alphanumeric())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seul_un_credit_propose_se_choisit() {
        assert!(peut_choisir("propose"));
        assert!(!peut_choisir("verse"));
    }

    #[test]
    fn iban_plausible_refuse_le_vide_et_les_symboles() {
        assert!(iban_plausible("FR14 2004 1010 0505 0001 3M02 606"));
        assert!(!iban_plausible(""));
        assert!(!iban_plausible("FR14-2004"));
    }

    #[test]
    fn libelles_connus() {
        assert_eq!(libelle_etat("en_lot"), "En cours de versement");
        assert_eq!(libelle_motif("depart"), "Départ de l'élève");
        assert_eq!(libelle_etat_lot("a_valider"), "À valider");
    }
}
