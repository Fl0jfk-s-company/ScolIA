//! Présentation des bourses : textes et tons, sans accès réseau (testés ci-dessous).

use ent_web_ui::TonEtat;

pub fn euros(centimes: i64) -> String {
    crate::modules::finances::modele::euros(centimes)
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "accordee" => TonEtat::Ok,
        "instruction" | "demande" => TonEtat::Info,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_mode(mode: &str) -> &'static str {
    match mode {
        "deduction" => "Déduite de la facture de l'établissement",
        "famille" => "Versée à la famille",
        _ => "Mode de versement à préciser",
    }
}

/// Montant saisi en euros (« 450 », « 450,5 », « 450.50 ») vers des centimes entiers, jamais de flottant. 0,01 € à 5 000 €.
pub fn centimes_depuis(saisie: &str) -> Result<i64, String> {
    let t = saisie.trim().replace(',', ".").replace(' ', "");
    let (entier, frac) = t.split_once('.').unwrap_or((t.as_str(), ""));
    let valide = !entier.is_empty()
        && entier.chars().all(|c| c.is_ascii_digit())
        && frac.len() <= 2
        && frac.chars().all(|c| c.is_ascii_digit());
    if !valide {
        return Err("Montant en euros, par exemple 450 ou 450,50.".to_string());
    }
    let centimes = entier
        .parse::<i64>()
        .map_err(|_| "Montant trop grand.".to_string())?
        * 100
        + format!("{frac:0<2}").parse::<i64>().unwrap_or(0);
    if (1..=500_000).contains(&centimes) {
        Ok(centimes)
    } else {
        Err("Le montant annuel est compris entre 0,01 € et 5 000 €.".to_string())
    }
}

/// Motifs codés proposés pour un refus ou une annulation (mêmes codes que le serveur).
pub const MOTIFS_CODES: [(&str, &str); 8] = [
    ("", "Aucun (texte libre seul)"),
    ("plafond_depasse", "Ressources au-dessus du plafond"),
    ("depot_tardif", "Dépôt après la date limite"),
    ("pieces_manquantes", "Pièces manquantes"),
    ("hors_conditions", "Conditions non remplies"),
    ("doublon", "Dossier en double"),
    ("changement_de_situation", "Changement de situation"),
    ("erreur_de_saisie", "Erreur de saisie"),
];

pub fn libelle_statut_personnel(statut: &str) -> &'static str {
    match statut {
        "demande" => "Demande",
        "instruction" => "En instruction",
        "accordee" => "Accordée",
        "refusee" => "Refusée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn libelle_statut_echeance(statut: &str) -> &'static str {
    match statut {
        "prevue" => "À verser",
        "versee" => "Versée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn ton_echeance(statut: &str) -> TonEtat {
    match statut {
        "versee" => TonEtat::Ok,
        "prevue" => TonEtat::Info,
        _ => TonEtat::Neutre,
    }
}

pub const NOMS_TRIMESTRES: [&str; 3] = ["1er trimestre", "2e trimestre", "3e trimestre"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_montants_en_euros_deviennent_des_centimes_exacts() {
        assert_eq!(centimes_depuis("450"), Ok(45_000));
        assert_eq!(centimes_depuis("450,5"), Ok(45_050));
        assert_eq!(centimes_depuis(" 1 234.56 "), Ok(123_456));
        assert_eq!(centimes_depuis("5000"), Ok(500_000));
        for mauvais in [
            "", "0", "0,00", "5000,01", "12,345", "-3", "abc", "1,2,3", ",5",
        ] {
            assert!(centimes_depuis(mauvais).is_err(), "{mauvais}");
        }
    }

    #[test]
    fn le_ton_suit_le_statut() {
        assert_eq!(ton_statut("accordee"), TonEtat::Ok);
        assert_eq!(ton_statut("refusee"), TonEtat::Mal);
        assert_eq!(ton_statut("autre"), TonEtat::Neutre);
    }

    #[test]
    fn une_echeance_se_lit_en_toutes_lettres() {
        assert_eq!(libelle_statut_echeance("prevue"), "À verser");
        assert_eq!(libelle_statut_echeance("versee"), "Versée");
        assert_eq!(ton_echeance("versee"), TonEtat::Ok);
        assert_eq!(ton_echeance("annulee"), TonEtat::Neutre);
    }

    #[test]
    fn le_mode_de_versement_est_en_toutes_lettres() {
        assert!(libelle_mode("deduction").contains("facture"));
        assert!(libelle_mode("famille").contains("famille"));
        assert!(libelle_mode("?").contains("préciser"));
    }
}
