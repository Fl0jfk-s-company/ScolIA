//! Clés et casiers : libellés et saisies. Aucune règle métier : le serveur décide.

use ent_types::materiel_cles::{CasierDto, CleDto};
use uuid::Uuid;

pub const TYPES_CLE: [(&str, &str); 4] = [
    ("salle", "Clé de salle"),
    ("passe_partiel", "Passe partiel"),
    ("passe_general", "Passe général"),
    ("autre", "Autre"),
];

pub const CONSTATS: [(&str, &str); 3] = [
    ("bon", "Bon état"),
    ("abime", "Abîmé"),
    ("degrade", "Dégradé"),
];

pub fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

/// « B12, B13 » → identifiants, dans l'ordre ; le premier code inconnu est rendu en erreur.
pub fn resoudre(saisie: &str, connus: &[(String, Uuid)]) -> Result<Vec<Uuid>, String> {
    saisie
        .split([',', ';'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            connus
                .iter()
                .find(|(c, _)| c.eq_ignore_ascii_case(s))
                .map(|(_, id)| *id)
                .ok_or_else(|| format!("Référence inconnue : {s}"))
        })
        .collect()
}

pub fn ligne_cle(c: &CleDto) -> String {
    let mut t = format!("{} · {}", c.etiquette, c.libelle);
    if !c.serrures.is_empty() {
        t.push_str(&format!(" · ouvre {}", c.serrures.join(", ")));
    }
    if let Some(tr) = &c.trousseau {
        t.push_str(&format!(" · trousseau {tr}"));
    }
    match (&c.pret_id, &c.detenteur) {
        (Some(_), d) => {
            t.push_str(&format!(
                " · remise à {}",
                d.as_deref().unwrap_or("un agent")
            ));
            if let Some(x) = &c.detenteur_externe {
                t.push_str(&format!(" (pour {x})"));
            }
            if let Some(r) = c.retour_prevu {
                t.push_str(&format!(" · retour le {}", r.format("%d/%m/%Y")));
            }
            if !c.recue {
                t.push_str(" · réception non confirmée");
            }
            if c.en_retard {
                t.push_str(" · en retard");
            }
        }
        _ => t.push_str(match c.etat.as_str() {
            "en_service" => " · au tableau",
            "perdu" => " · perdue",
            "en_reparation" => " · en réparation",
            _ => " · réformée",
        }),
    }
    t
}

pub fn ligne_casier(c: &CasierDto) -> String {
    let mut t = format!("Casier {}", c.numero);
    if let Some(l) = &c.lieu_libelle {
        t.push_str(&format!(" · {l}"));
    }
    match &c.occupant {
        Some(o) => t.push_str(&format!(" · {o}")),
        None if c.attribution_id.is_some() => t.push_str(" · occupé"),
        None => t.push_str(" · libre"),
    }
    if c.occupant_parti {
        t.push_str(" (parti : à libérer)");
    }
    if c.etat != "actif" {
        t.push_str(" · hors service");
    }
    if c.code_a_changer {
        t.push_str(" · code à changer");
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn references() {
        let id = Uuid::nil();
        let connus = vec![("B12".to_string(), id)];
        assert_eq!(resoudre(" b12 ; ", &connus), Ok(vec![id]));
        assert!(resoudre("B13", &connus).is_err());
    }
}
