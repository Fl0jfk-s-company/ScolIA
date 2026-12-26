//! Logique pure de l'écran des mandats (aucune dépendance au navigateur).

use ent_web_ui::TonEtat;

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "en_attente_signature" => "À signer",
        "en_attente_controle" => "Papier à contrôler",
        "actif" => "Actif",
        "suspendu" => "Suspendu",
        "revoke" => "Révoqué",
        "caduc" => "Caduc",
        "remplace" => "Remplacé",
        _ => "Inconnu",
    }
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "actif" => TonEtat::Ok,
        "en_attente_signature" | "en_attente_controle" | "suspendu" => TonEtat::Avertissement,
        "revoke" | "caduc" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_origine(origine: &str) -> &'static str {
    match origine {
        "electronique" => "signé en ligne",
        "papier" => "mandat papier",
        _ => "mandat historique, preuve non conservée",
    }
}

/// Choix de foyer proposés, sans doublon (un foyer peut avoir plusieurs comptes).
pub fn foyers_proposes(
    comptes: impl IntoIterator<Item = (uuid::Uuid, String)>,
) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = Vec::new();
    for (id, nom) in comptes {
        let id = id.to_string();
        if !v.iter().any(|(i, _)| *i == id) {
            v.push((id, nom));
        }
    }
    v
}

/// Contrôle de saisie avant l'envoi (le serveur contrôle encore : format et clé modulo 97).
pub fn saisie_recevable(iban: &str, titulaire: &str) -> Result<(), &'static str> {
    let net: String = iban.chars().filter(|c| !c.is_whitespace()).collect();
    if net.len() < 15 || net.len() > 34 || !net.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err("L'IBAN saisi n'est pas valide.");
    }
    if titulaire.trim().is_empty() {
        return Err("Indiquez le titulaire du compte.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_tons_couvrent_tous_les_statuts() {
        for s in [
            "en_attente_signature",
            "en_attente_controle",
            "actif",
            "suspendu",
            "revoke",
            "caduc",
            "remplace",
        ] {
            assert_ne!(libelle_statut(s), "Inconnu", "{s}");
        }
        assert_eq!(libelle_statut("?"), "Inconnu");
    }

    #[test]
    fn un_foyer_n_est_propose_qu_une_fois() {
        let a = uuid::Uuid::from_u128(1);
        let b = uuid::Uuid::from_u128(2);
        let l = foyers_proposes([
            (a, "Potter".into()),
            (a, "Potter".into()),
            (b, "Black".into()),
        ]);
        assert_eq!(l.len(), 2);
        assert_eq!(l[0], (a.to_string(), "Potter".to_string()));
    }

    #[test]
    fn saisie_refuse_iban_court_et_titulaire_vide() {
        assert!(saisie_recevable("FR14 2004 1010 0505 0001 3M02 606", "L. Potter").is_ok());
        assert!(saisie_recevable("FR14", "L. Potter").is_err());
        assert!(saisie_recevable("FR14 2004 1010 0505 0001 3M02 606", "  ").is_err());
    }
}
