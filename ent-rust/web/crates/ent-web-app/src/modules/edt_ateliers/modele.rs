//! Modèle d'écran des ateliers à inscription (pur, testé en natif).

use ent_types::edt_ateliers::{AtelierDto, CampagneAtelierDto};
use uuid::Uuid;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "brouillon" => "En préparation",
        "ouverte" => "Choix ouverts",
        "close" => "Choix clos",
        "repartie" => "Répartie, à vérifier",
        "publiee" => "Publiée",
        _ => "État inconnu",
    }
}

pub fn periode(c: &CampagneAtelierDto) -> String {
    format!(
        "du {} au {}",
        c.du.format("%d/%m/%Y"),
        c.au.format("%d/%m/%Y")
    )
}

/// « Théâtre · mardi 12:00-13:00 · salle B12 ».
pub fn titre_atelier(a: &AtelierDto) -> String {
    const JOURS: [&str; 7] = [
        "lundi", "mardi", "mercredi", "jeudi", "vendredi", "samedi", "dimanche",
    ];
    let mut t = a.libelle.clone();
    let jour = a
        .jour_semaine
        .and_then(|j| usize::try_from(j - 1).ok())
        .and_then(|j| JOURS.get(j));
    let heures = a
        .heure_debut
        .zip(a.heure_fin)
        .map(|(d, f)| format!("{}-{}", d.format("%H:%M"), f.format("%H:%M")));
    match (jour, heures) {
        (Some(j), Some(h)) => t.push_str(&format!(" · {j} {h}")),
        (Some(j), None) => t.push_str(&format!(" · {j}")),
        (None, Some(h)) => t.push_str(&format!(" · {h}")),
        (None, None) => {}
    }
    if let Some(s) = &a.salle {
        t.push_str(&format!(" · {s}"));
    }
    t
}

/// Vœux saisis (un champ par rang, vide = aucun) : les vides sont ignorés, un atelier ne se demande qu'une fois.
pub fn voeux_saisis(champs: &[String]) -> Result<Vec<Uuid>, &'static str> {
    let mut v: Vec<Uuid> = Vec::new();
    for c in champs.iter().filter_map(|c| Uuid::parse_str(c).ok()) {
        if v.contains(&c) {
            return Err("Le même atelier est choisi deux fois.");
        }
        v.push(c);
    }
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voeux_sans_doublon_et_vides_ignores() {
        let a = Uuid::from_u128(1).to_string();
        let b = Uuid::from_u128(2).to_string();
        assert_eq!(
            voeux_saisis(&[b.clone(), String::new(), a.clone()]).unwrap(),
            vec![Uuid::from_u128(2), Uuid::from_u128(1)]
        );
        assert!(voeux_saisis(&[a.clone(), a]).is_err());
        assert!(voeux_saisis(&[]).unwrap().is_empty());
    }
}
