//! Libellés et saisies des pertes et dégradations. Aucune règle métier.

use ent_types::materiel_pertes::DossierPerteDto;

pub const NATURES: [(&str, &str); 3] = [
    ("perte", "Perte"),
    ("vol", "Vol"),
    ("degradation", "Dégradation"),
];

pub const GRAVITES: [(&str, &str); 3] =
    [("leger", "Légère"), ("moyen", "Moyenne"), ("fort", "Forte")];

pub const CATEGORIES: [(&str, &str); 8] = [
    ("manuel", "Manuels"),
    ("informatique", "Informatique"),
    ("audiovisuel", "Audiovisuel"),
    ("sport", "Sport"),
    ("laboratoire", "Laboratoire"),
    ("cle", "Clés"),
    ("mobilier", "Mobilier"),
    ("autre", "Autre"),
];

pub fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn euros(c: i64) -> String {
    format!("{},{:02}", c / 100, c % 100)
}

/// « 12 », « 12,5 » ou « 12.50 » en centimes.
pub fn centimes(s: &str) -> Option<i64> {
    let s = s.trim().replace(',', ".");
    let (e, d) = s.split_once('.').unwrap_or((&s, ""));
    if e.is_empty() || d.len() > 2 || !e.chars().chain(d.chars()).all(|c| c.is_ascii_digit()) {
        return None;
    }
    let cents: i64 = format!("{d:0<2}").parse().ok()?;
    e.parse::<i64>().ok()?.checked_mul(100)?.checked_add(cents)
}

pub fn ligne_dossier(d: &DossierPerteDto) -> String {
    let nature = NATURES
        .iter()
        .find(|(c, _)| *c == d.nature)
        .map_or(d.nature.as_str(), |(_, l)| l);
    let mut t = format!(
        "{} · {} · {} · {nature} le {}",
        d.etiquette,
        d.libelle,
        d.personne,
        d.declare_le.format("%d/%m/%Y")
    );
    if let Some(x) = &d.description {
        t.push_str(&format!(" · {x}"));
    }
    if d.nature == "degradation" && !d.constat_remise {
        t.push_str(" · sans constat de remise : non facturable");
    }
    match d.decision.as_deref() {
        Some("facturer") => t.push_str(&format!(
            " · à facturer : {} €",
            euros(d.montant_centimes.unwrap_or_default())
        )),
        Some("remise_gracieuse") => t.push_str(" · remise gracieuse"),
        Some("recherche") => t.push_str(" · recherche en cours"),
        Some("retrouve") => t.push_str(" · retrouvé"),
        _ => t.push_str(" · en attente de décision"),
    }
    if d.transmis_le.is_some() {
        t.push_str(" · transmis");
    }
    match d.issue.as_deref() {
        Some("maintenue") => t.push_str(" · contestation : somme maintenue"),
        Some("reduite") => t.push_str(" · contestation : somme réduite"),
        Some("annulee") => t.push_str(" · contestation : somme annulée"),
        _ if d.contestation.is_some() => t.push_str(" · contesté"),
        _ => {}
    }
    if let Some(x) = &d.reponse {
        t.push_str(&format!(" · {x}"));
    }
    if d.avoir_a_emettre {
        t.push_str(" · avoir à émettre");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants() {
        assert_eq!(centimes(" 12,5 "), Some(1250));
        assert_eq!(centimes("7"), Some(700));
        assert_eq!(centimes("1,234"), None);
        assert_eq!(centimes("-1"), None);
        assert_eq!(euros(1205), "12,05");
    }
}
