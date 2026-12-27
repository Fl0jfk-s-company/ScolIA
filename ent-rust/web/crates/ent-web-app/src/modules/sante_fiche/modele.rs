//! Logique d'écran pure de la fiche d'urgence : contextes proposés et libellés. Le serveur décide de ce que
//! chacun lit ; l'écran n'ajoute ni ne retire rien.

use ent_web_api::{ApiError, Joignable, TrousseConsigne};

/// Contextes acceptés par le serveur : (code, libellé).
pub const CONTEXTES: [(&str, &str); 4] = [
    ("classe", "En classe"),
    ("sortie", "En sortie ou en voyage"),
    ("nuit", "La nuit à l'internat"),
    ("accompagnement", "Accompagnement de l'élève"),
];

pub fn options_contextes() -> Vec<(String, String)> {
    CONTEXTES
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle_contexte(code: &str) -> &'static str {
    CONTEXTES
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Contexte inconnu", |(_, l)| *l)
}

pub fn libelle_niveau(niveau: &str) -> &'static str {
    match niveau {
        "cercle" => "cercle de soins (toutes les consignes)",
        "minimale" => "minimal (consignes utiles au contexte)",
        _ => "niveau inconnu",
    }
}

/// Numéros d'une personne joignable, sans les vides.
pub fn telephones(j: &Joignable) -> String {
    [&j.telephone, &j.telephone_2]
        .into_iter()
        .flatten()
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

pub fn libelle_etat_trousse(etat: &str) -> &'static str {
    match etat {
        "presente" => "à sa place",
        "sortie" => "sortie",
        "manquante" => "MANQUANTE",
        "retiree" => "retirée",
        _ => "état inconnu",
    }
}

/// « Infirmerie, armoire 2 · à sa place · portée par l'élève ».
pub fn ligne_trousse(t: &TrousseConsigne) -> String {
    let mut s = format!("{} · {}", t.lieu, libelle_etat_trousse(&t.etat));
    if t.portee_par_eleve {
        s.push_str(" · portée par l'élève");
    }
    if t.conservation == "refrigeree" {
        s.push_str(" · au réfrigérateur");
    }
    if let Some(p) = t.peremption {
        s.push_str(&format!(" · péremption {}", p.format("%d/%m/%Y")));
    }
    s
}

/// L'ancienne fiche n'est proposée que lorsque le serveur refuse la nouvelle (droits ou niveau du module
/// différents), jamais pour une panne ou une session expirée.
pub fn ancienne_fiche_proposable(e: &ApiError) -> bool {
    matches!(
        e,
        ApiError::Interdit(_) | ApiError::Conflit(_) | ApiError::Invalide(_)
    ) && !e.est_enrolement_requis()
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn contextes_du_serveur() {
        let codes: Vec<_> = CONTEXTES.iter().map(|(c, _)| *c).collect();
        assert_eq!(codes, ["classe", "sortie", "nuit", "accompagnement"]);
        assert_eq!(options_contextes().len(), 4);
        assert_eq!(libelle_contexte("nuit"), "La nuit à l'internat");
        assert_eq!(libelle_contexte("x"), "Contexte inconnu");
    }

    #[test]
    fn telephones_et_trousse() {
        let j = Joignable {
            personne_id: Uuid::nil(),
            nom: "A".into(),
            relation: "mère".into(),
            titulaire: true,
            telephone: Some("0600".into()),
            telephone_2: Some(" ".into()),
            peut_recuperer: true,
        };
        assert_eq!(telephones(&j), "0600");
        let t = TrousseConsigne {
            id: Uuid::nil(),
            eleve_id: None,
            lieu: "Accueil".into(),
            portee_par_eleve: true,
            conservation: "ambiante".into(),
            etat: "manquante".into(),
            peremption: None,
        };
        assert_eq!(
            ligne_trousse(&t),
            "Accueil · MANQUANTE · portée par l'élève"
        );
    }

    #[test]
    fn ancienne_fiche_seulement_sur_refus() {
        assert!(ancienne_fiche_proposable(&ApiError::Interdit("x".into())));
        assert!(!ancienne_fiche_proposable(&ApiError::NonConnecte));
        assert!(!ancienne_fiche_proposable(&ApiError::Reseau("x".into())));
    }
}
