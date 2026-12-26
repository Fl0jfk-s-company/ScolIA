//! Logique pure de l'écran du recouvrement (situations, crédits, remboursements) : aucune dépendance au navigateur.

use ent_web_ui::TonEtat;

pub const SITUATIONS: [(&str, &str); 7] = [
    ("oubli", "Oubli (les relances continuent)"),
    ("contestation", "Contestation (relances suspendues)"),
    ("plan", "Plan d'apurement (relances suspendues)"),
    (
        "difficulte",
        "Difficulté de la famille (relances suspendues)",
    ),
    ("deuil", "Deuil (relances suspendues)"),
    ("conflit_parental", "Conflit parental (relances suspendues)"),
    ("procedure", "Procédure en cours (relances suspendues)"),
];

pub const ORIGINES: [(&str, &str); 4] = [
    ("excedent_bourse", "Excédent de bourse"),
    ("excedent_voyage", "Excédent de voyage"),
    ("caution", "Caution"),
    ("depart", "Départ de l'établissement"),
];

pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    format!(
        "{signe}{},{:02}\u{a0}€",
        centimes.abs() / 100,
        centimes.abs() % 100
    )
}

/// « 12,5 », « 12.50 », « 1 200,00 » → centimes. Refuse zéro, le négatif et plus de deux décimales.
pub fn montant_en_centimes(s: &str) -> Result<i64, &'static str> {
    let t: String = s
        .trim()
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}')
        .collect::<String>()
        .replace(',', ".");
    if t.is_empty() {
        return Err("Indiquez un montant en euros.");
    }
    let (entier, decimales) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if entier.is_empty() && decimales.is_empty()
        || decimales.len() > 2
        || !entier.chars().all(|c| c.is_ascii_digit())
        || !decimales.chars().all(|c| c.is_ascii_digit())
    {
        return Err("Montant invalide : euros et au plus deux décimales.");
    }
    let e: i64 = if entier.is_empty() {
        0
    } else {
        entier.parse().map_err(|_| "Montant trop grand.")?
    };
    let d: i64 = format!("{decimales:0<2}")
        .parse()
        .map_err(|_| "Montant invalide.")?;
    let total = e
        .checked_mul(100)
        .and_then(|x| x.checked_add(d))
        .ok_or("Montant trop grand.")?;
    if total <= 0 {
        return Err("Le montant doit être positif.");
    }
    if total > 100_000_000 {
        return Err("Montant trop grand (1 000 000 € au plus).");
    }
    Ok(total)
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "a_valider" => "À valider (N3)",
        "attente_seconde_validation" => "En attente de la seconde validation",
        "valide" => "Validé : à remettre",
        "remis" => "Remis : exécution à constater",
        "execute" => "Exécuté",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

pub fn ton_statut(s: &str) -> TonEtat {
    match s {
        "execute" => TonEtat::Ok,
        "annule" => TonEtat::Neutre,
        "a_valider" | "attente_seconde_validation" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_mode(m: &str) -> &'static str {
    match m {
        "virement" => "Virement vers l'IBAN du mandat",
        "cheque" => "Chèque",
        _ => "Inconnu",
    }
}

/// Ce que la famille lit d'un remboursement (sans le vocabulaire interne).
pub fn libelle_statut_famille(s: &str) -> &'static str {
    match s {
        "a_valider" | "attente_seconde_validation" => "Demande reçue, en cours de validation",
        "valide" => "Validé, en cours d'envoi",
        "remis" => "Envoyé à la banque, en attente d'exécution",
        "execute" => "Effectué",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

pub fn jour_valide(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_en_euros() {
        assert_eq!(montant_en_centimes("12,5"), Ok(1250));
        assert_eq!(montant_en_centimes("12.50"), Ok(1250));
        assert_eq!(montant_en_centimes("1 200,00"), Ok(120_000));
        assert_eq!(montant_en_centimes("0,01"), Ok(1));
        assert!(montant_en_centimes("0").is_err());
        assert!(montant_en_centimes("-3").is_err());
        assert!(montant_en_centimes("1,234").is_err());
        assert!(montant_en_centimes("abc").is_err());
        assert!(montant_en_centimes("").is_err());
        assert!(montant_en_centimes("2000000").is_err());
    }

    #[test]
    fn affichage_en_euros() {
        assert_eq!(euros(1250), "12,50\u{a0}€");
        assert_eq!(euros(5), "0,05\u{a0}€");
        assert_eq!(euros(-1250), "-12,50\u{a0}€");
    }

    #[test]
    fn libelles_connus() {
        for s in [
            "a_valider",
            "attente_seconde_validation",
            "valide",
            "remis",
            "execute",
            "annule",
        ] {
            assert_ne!(libelle_statut(s), "Inconnu");
            assert_ne!(libelle_statut_famille(s), "Inconnu");
        }
        assert_eq!(libelle_mode("paypal"), "Inconnu");
        assert!(jour_valide("2026-12-13"));
        assert!(!jour_valide("13/12/2026"));
    }

    #[test]
    fn la_famille_ne_lit_aucun_vocabulaire_interne() {
        for s in ["a_valider", "attente_seconde_validation", "valide", "remis"] {
            let l = libelle_statut_famille(s);
            assert!(!l.contains("N3") && !l.contains("seconde"), "{l}");
        }
    }
}
