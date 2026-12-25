//! Logique pure de l'écran des paniers-repas : une ligne par personne (élèves qui partent, adultes), le panier
//! voulu, et la demande de calcul envoyée au serveur. Les règles (droits, quantités, états) sont au serveur.

use ent_web_api::{PanierDto, SansPanierDto};
use serde_json::{json, Value};
use uuid::Uuid;

/// Choix « pas de panier ».
pub const SANS: &str = "aucun";

pub const VARIANTES: [(&str, &str); 7] = [
    ("standard", "Standard"),
    ("sans_porc", "Sans porc"),
    ("vegetarien", "Végétarien"),
    ("sans_arachide", "Sans arachide"),
    ("sans_gluten", "Sans gluten"),
    ("sans_lactose", "Sans lactose"),
    (SANS, "Pas de panier"),
];

#[derive(Debug, Clone, PartialEq)]
pub struct Personne {
    pub participant_id: Option<Uuid>,
    pub encadrant_id: Option<Uuid>,
    pub nom: String,
}

/// Personne sans attribution ni refus alors que la commande existe : ajoutée après le dernier calcul.
pub fn non_calcule(
    p: &Personne,
    paniers: &[PanierDto],
    refus: &[SansPanierDto],
    commande: bool,
) -> bool {
    commande
        && !paniers
            .iter()
            .any(|x| x.participant_id == p.participant_id && x.encadrant_id == p.encadrant_id)
        && !refus
            .iter()
            .any(|x| x.participant_id == p.participant_id && x.encadrant_id == p.encadrant_id)
}

/// Panier affiché d'une personne : celui attribué ; « pas de panier » si c'est un refus ; sinon standard (celui
/// que le prochain calcul lui donnera).
pub fn choix_actuel(p: &Personne, paniers: &[PanierDto], refus: &[SansPanierDto]) -> String {
    if let Some(x) = paniers
        .iter()
        .find(|x| x.participant_id == p.participant_id && x.encadrant_id == p.encadrant_id)
    {
        return x.variante.clone();
    }
    let refuse = refus
        .iter()
        .any(|x| x.participant_id == p.participant_id && x.encadrant_id == p.encadrant_id);
    if refuse {
        SANS.into()
    } else {
        "standard".into()
    }
}

/// Demande de calcul : le choix affiché de chaque personne.
pub fn demande(rev: Option<i32>, heure: &str, lieu: &str, choix: &[(Personne, String)]) -> Value {
    let heure = heure.trim();
    let heure = match heure.len() {
        0 => None,
        5 => Some(format!("{heure}:00")),
        _ => Some(heure.to_string()),
    };
    let personnes: Vec<Value> = choix
        .iter()
        .map(|(p, v)| {
            json!({
                "participant_id": p.participant_id,
                "encadrant_id": p.encadrant_id,
                "variante": (v != SANS).then_some(v),
                // Un régime particulier est étiqueté au nom de la personne, pour éviter l'erreur au service.
                "etiquette_nominative": v != SANS && v != "standard",
            })
        })
        .collect();
    let lieu = lieu.trim();
    json!({ "rev": rev, "livraison_heure": heure, "livraison_lieu": (!lieu.is_empty()).then_some(lieu), "personnes": personnes })
}

/// Résumé « 24 standard, 3 végétarien » pour un jour de sortie (les paniers des absents ne comptent pas).
pub fn resume(paniers: &[PanierDto]) -> Vec<String> {
    let mut jours: Vec<&str> = paniers.iter().map(|p| p.jour.as_str()).collect();
    jours.sort_unstable();
    jours.dedup();
    jours
        .into_iter()
        .map(|j| {
            let detail: Vec<String> = VARIANTES
                .iter()
                .filter_map(|(code, libelle)| {
                    let n = paniers
                        .iter()
                        .filter(|p| !p.ignoree && p.jour == j && p.variante == *code)
                        .count();
                    (n > 0).then(|| format!("{n} {}", libelle.to_lowercase()))
                })
                .collect();
            let date = j.split('-').rev().collect::<Vec<_>>().join("/");
            format!(
                "{date} : {}",
                if detail.is_empty() {
                    "aucun panier".into()
                } else {
                    detail.join(", ")
                }
            )
        })
        .collect()
}

pub fn libelle_statut_avis(s: &str) -> &'static str {
    match s {
        "envoye" => "envoyé",
        "echec" => "en échec : prévenez la cuisine directement",
        "annule" => "annulé",
        "sans_destinataire" => "en attente : adresse de la cuisine non réglée",
        _ => "en cours d'envoi",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panier(p: Uuid, v: &str, ignoree: bool) -> PanierDto {
        PanierDto {
            jour: "2027-05-10".into(),
            participant_id: Some(p),
            encadrant_id: None,
            variante: v.into(),
            etiquette_nominative: false,
            ignoree,
        }
    }

    #[test]
    fn choix_demande_et_resume() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let p = |id| Personne {
            participant_id: Some(id),
            encadrant_id: None,
            nom: "X".into(),
        };
        let refus = [SansPanierDto {
            participant_id: Some(b),
            encadrant_id: None,
        }];
        assert_eq!(choix_actuel(&p(a), &[], &refus), "standard");
        assert_eq!(choix_actuel(&p(b), &[], &refus), SANS);
        assert_eq!(
            choix_actuel(&p(a), &[panier(a, "vegetarien", false)], &refus),
            "vegetarien"
        );
        // Ajoutée après le calcul : « pas encore calculé », pas « sans panier ».
        assert!(non_calcule(&p(a), &[], &refus, true));
        assert!(!non_calcule(&p(b), &[], &refus, true));
        assert!(!non_calcule(
            &p(a),
            &[panier(a, "standard", false)],
            &refus,
            true
        ));
        assert!(!non_calcule(&p(a), &[], &refus, false));
        let d = demande(
            Some(3),
            "08:30",
            " ",
            &[(p(a), "sans_porc".into()), (p(b), SANS.into())],
        );
        assert_eq!(d["livraison_heure"], "08:30:00");
        assert!(d["livraison_lieu"].is_null());
        assert_eq!(d["personnes"][0]["etiquette_nominative"], true);
        assert!(d["personnes"][1]["variante"].is_null());
        let r = resume(&[panier(a, "standard", false), panier(b, "standard", true)]);
        assert_eq!(r, ["10/05/2027 : 1 standard"]);
    }
}
