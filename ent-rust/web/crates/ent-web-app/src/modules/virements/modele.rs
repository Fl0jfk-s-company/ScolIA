//! Logique pure de l'écran « comptes de remboursement et lots de virements » (aucune dépendance au navigateur).

use ent_types::paiements_recouvrement::RemboursementDto;
use ent_web_ui::TonEtat;
use uuid::Uuid;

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

pub fn ton_etat_lot(etat: &str) -> TonEtat {
    match etat {
        "remis" | "valide" | "genere" => TonEtat::Ok,
        "a_valider" | "brouillon" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Un IBAN saisi doit avoir une forme plausible avant l'envoi ; le serveur contrôle encore la clé modulo 97.
pub fn iban_plausible(iban: &str) -> bool {
    let net: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    (15..=34).contains(&net.len()) && net.chars().all(|c| c.is_ascii_alphanumeric())
}

/// Remboursements que la comptabilité peut mettre dans un lot : virements validés, libres de tout lot.
pub fn candidats_au_lot(remboursements: &[RemboursementDto]) -> Vec<&RemboursementDto> {
    remboursements
        .iter()
        .filter(|r| r.mode == "virement" && r.statut == "valide" && !r.en_lot)
        .collect()
}

/// Identifiants cochés, dans l'ordre de la liste, sans doublon.
pub fn identifiants_coches(candidats: &[&RemboursementDto], coches: &[Uuid]) -> Vec<Uuid> {
    candidats
        .iter()
        .map(|r| r.id)
        .filter(|id| coches.contains(id))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    fn remb(mode: &str, statut: &str, en_lot: bool) -> RemboursementDto {
        RemboursementDto {
            id: Uuid::from_u128(1),
            numero: 1,
            credit_id: Uuid::from_u128(2),
            foyer_id: Uuid::from_u128(3),
            montant_centimes: 1000,
            mode: mode.into(),
            statut: statut.into(),
            iban_masque: None,
            en_lot,
            titulaire_mandat: None,
            seconde_validation_requise: false,
            second_regard_motif: None,
            remise_possible_le: None,
            demande_le: Utc::now(),
            valide_1_le: None,
            valide_2_le: None,
            remis_le: None,
            reference_remise: None,
            execute_le: None,
            execute_mention: None,
            motif_annulation: None,
        }
    }

    #[test]
    fn seuls_les_virements_valides_hors_lot_sont_candidats() {
        let l = vec![
            remb("virement", "valide", false),
            remb("virement", "valide", true),
            remb("cheque", "valide", false),
            remb("virement", "a_valider", false),
        ];
        let autre = Uuid::from_u128(99);
        let c = candidats_au_lot(&l);
        assert_eq!(c.len(), 1);
        assert_eq!(identifiants_coches(&c, &[c[0].id, autre]), vec![c[0].id]);
    }

    #[test]
    fn iban_plausible_refuse_le_vide_et_les_symboles() {
        assert!(iban_plausible("FR14 2004 1010 0505 0001 3M02 606"));
        assert!(!iban_plausible(""));
        assert!(!iban_plausible("FR14-2004"));
    }

    #[test]
    fn libelles_des_lots() {
        assert_eq!(libelle_etat_lot("a_valider"), "À valider");
        assert_eq!(libelle_etat_lot("x"), "Inconnu");
    }
}
