//! Logique pure de l'écran « relances et plans d'apurement » (aucune dépendance au navigateur).

use ent_web_ui::TonEtat;

/// Montant en euros, virgule décimale et espace insécable avant le symbole.
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let a = centimes.unsigned_abs();
    format!("{signe}{},{:02}\u{a0}€", a / 100, a % 100)
}

/// Euros saisis (« 45 », « 45,50 », « 45.5 ») vers des centimes ; `None` si non valide ou nul.
pub fn centimes_saisis(texte: &str) -> Option<i64> {
    let t = texte.trim().replace(',', ".").replace(['\u{a0}', ' '], "");
    let (entier, frac) = match t.split_once('.') {
        Some((e, f)) => (e, f),
        None => (t.as_str(), ""),
    };
    if entier.is_empty() || !entier.chars().all(|c| c.is_ascii_digit()) || frac.len() > 2 || !frac.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let e: i64 = entier.parse().ok()?;
    let f: i64 = format!("{frac:0<2}").parse().ok()?;
    let total = e.checked_mul(100)?.checked_add(f)?;
    (total > 0).then_some(total)
}

pub fn libelle_etat_relance(etat: &str) -> &'static str {
    match etat {
        "proposee" => "Proposée",
        "envoyee" => "Envoyée",
        "annulee" => "Annulée",
        _ => "Inconnu",
    }
}

pub fn ton_etat_relance(etat: &str) -> TonEtat {
    match etat {
        "envoyee" => TonEtat::Ok,
        "proposee" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_plan(etat: &str) -> &'static str {
    match etat {
        "demande" => "Demandé",
        "propose" => "À signer",
        "actif" => "Actif",
        "honore" => "Honoré",
        "revoque" => "Révoqué",
        "refuse" => "Refusé",
        "annule" => "Annulé",
        _ => "Inconnu",
    }
}

pub fn ton_etat_plan(etat: &str) -> TonEtat {
    match etat {
        "actif" | "honore" => TonEtat::Ok,
        "demande" | "propose" => TonEtat::Avertissement,
        "revoque" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_etat_echeance(etat: &str) -> &'static str {
    match etat {
        "payee" => "Payée",
        "manquee" => "Manquée",
        _ => "À venir",
    }
}

/// Situations que la comptabilité peut choisir (code, libellé).
pub const SITUATIONS: [(&str, &str); 8] = [
    ("oubli", "Oubli"),
    ("contestation", "Contestation"),
    ("plan", "Plan en discussion"),
    ("difficulte", "Difficulté financière"),
    ("deuil", "Deuil"),
    ("conflit_parental", "Conflit parental"),
    ("procedure", "Procédure en cours"),
    ("autre", "Autre"),
];

pub fn jour_recevable(jour: &str) -> Option<i16> {
    jour.trim().parse::<i16>().ok().filter(|j| (1..=28).contains(j))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn euros_formate_la_virgule() {
        assert_eq!(euros(4550), "45,50\u{a0}€");
        assert_eq!(euros(5), "0,05\u{a0}€");
        assert_eq!(euros(-120), "-1,20\u{a0}€");
    }

    #[test]
    fn centimes_saisis_accepte_virgule_et_point_refuse_le_reste() {
        assert_eq!(centimes_saisis("45"), Some(4500));
        assert_eq!(centimes_saisis("45,5"), Some(4550));
        assert_eq!(centimes_saisis("45.05"), Some(4505));
        assert_eq!(centimes_saisis("0"), None);
        assert_eq!(centimes_saisis("-3"), None);
        assert_eq!(centimes_saisis("1,234"), None);
        assert_eq!(centimes_saisis("abc"), None);
        assert_eq!(centimes_saisis(""), None);
    }

    #[test]
    fn jour_du_plan_entre_1_et_28() {
        assert_eq!(jour_recevable("5"), Some(5));
        assert_eq!(jour_recevable("0"), None);
        assert_eq!(jour_recevable("29"), None);
        assert_eq!(jour_recevable("x"), None);
    }

    #[test]
    fn libelles_connus() {
        assert_eq!(libelle_etat_plan("propose"), "À signer");
        assert_eq!(libelle_etat_relance("proposee"), "Proposée");
        assert_eq!(libelle_etat_echeance("manquee"), "Manquée");
        assert_eq!(SITUATIONS.len(), 8);
    }
}
