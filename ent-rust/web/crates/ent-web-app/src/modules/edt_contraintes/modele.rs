//! Modèle d'écran des contraintes et du diagnostic (pur, testé en natif).

use chrono::NaiveTime;
use ent_types::edt_t6::{ContrainteEdtDto, NouvelleContrainteEdtBody, ProblemeDiagnosticDto};
use uuid::Uuid;

use crate::modules::edt_atelier::modele::JOURS;

/// Natures proposées à la saisie : (code, libellé).
pub const NATURES: [(&str, &str); 8] = [
    ("plage_interdite", "Plage sans cours"),
    ("reunion_reguliere", "Réunion régulière"),
    ("lieu_indisponible", "Salle indisponible"),
    ("verrou_lieu", "Salle réservée à une plage"),
    ("pause_minimale", "Pause minimale (minutes)"),
    (
        "amplitude_max",
        "Amplitude maximale d'une journée (minutes)",
    ),
    ("trous_max", "Trous au plus dans la journée (créneaux)"),
    (
        "deplacement_sites",
        "Temps de trajet entre deux sites (minutes)",
    ),
];

pub fn a_une_plage(nature: &str) -> bool {
    matches!(
        nature,
        "plage_interdite" | "reunion_reguliere" | "lieu_indisponible" | "verrou_lieu"
    )
}

pub fn a_une_valeur(nature: &str) -> bool {
    matches!(
        nature,
        "pause_minimale" | "amplitude_max" | "trous_max" | "deplacement_sites"
    )
}

pub fn a_une_salle(nature: &str) -> bool {
    matches!(nature, "lieu_indisponible" | "verrou_lieu")
}

/// Certaines natures sont toujours impératives.
pub fn toujours_dure(nature: &str) -> bool {
    matches!(
        nature,
        "deplacement_sites" | "verrou_lieu" | "lieu_indisponible"
    )
}

/// Saisie de l'écran, telle que tapée.
#[derive(Clone, Debug, Default)]
pub struct Saisie {
    pub nature: String,
    pub libelle: String,
    pub classe: String,
    pub salle: String,
    pub site: String,
    pub site2: String,
    pub jour: String,
    pub debut: String,
    pub fin: String,
    pub valeur: String,
    pub souple: bool,
}

/// Ne garde que les champs qui ont un sens pour la nature choisie ; le serveur contrôle le reste.
pub fn corps(annee: Uuid, s: &Saisie) -> NouvelleContrainteEdtBody {
    let n = s.nature.as_str();
    let heure = |t: &str| NaiveTime::parse_from_str(t, "%H:%M").ok();
    let id = |t: &str| Uuid::parse_str(t).ok();
    let salle = if a_une_salle(n) { id(&s.salle) } else { None };
    let sites = n == "deplacement_sites";
    NouvelleContrainteEdtBody {
        annee_id: annee,
        nature: n.to_string(),
        libelle: s.libelle.trim().to_string(),
        classe_id: if salle.is_none() && !sites {
            id(&s.classe)
        } else {
            None
        },
        lieu_id: salle,
        site_id: if sites { id(&s.site) } else { None },
        site2_id: if sites { id(&s.site2) } else { None },
        jour_semaine: if a_une_plage(n) {
            s.jour.parse().ok()
        } else {
            None
        },
        heure_debut: if a_une_plage(n) {
            heure(&s.debut)
        } else {
            None
        },
        heure_fin: if a_une_plage(n) { heure(&s.fin) } else { None },
        valeur: if a_une_valeur(n) {
            s.valeur.trim().parse().ok()
        } else {
            None
        },
        force: (s.souple && !toujours_dure(n)).then(|| "souple".to_string()),
    }
}

pub fn detail(c: &ContrainteEdtDto, noms: &[(Uuid, String)]) -> String {
    let mut v = vec![NATURES
        .iter()
        .find(|(n, _)| *n == c.nature)
        .map_or_else(|| c.nature.clone(), |(_, l)| (*l).to_string())];
    let cible = c.classe_id.or(c.lieu_id).or(c.site_id);
    if let Some((_, n)) = noms.iter().find(|(i, _)| Some(*i) == cible) {
        v.push(n.clone());
    }
    if let Some(j) = c
        .jour_semaine
        .and_then(|j| usize::try_from(j - 1).ok())
        .and_then(|i| JOURS.get(i))
    {
        v.push((*j).to_string());
    }
    if let (Some(d), Some(f)) = (c.heure_debut, c.heure_fin) {
        v.push(format!("{}-{}", d.format("%H:%M"), f.format("%H:%M")));
    }
    if let Some(x) = c.valeur {
        v.push(x.to_string());
    }
    if c.force == "souple" {
        v.push("souhait".to_string());
    }
    v.join(" · ")
}

/// Un problème du diagnostic en clair : ce qui ne va pas, sur quoi, et où corriger.
pub fn libelle_probleme(p: &ProblemeDiagnosticDto, noms: &[(Uuid, String)]) -> String {
    let quoi = match p.code.as_str() {
        "cours_sans_volume" => "Cours sans volume horaire",
        "cours_vacant" => "Cours sans professeur",
        "cours_sans_public" => "Cours sans élèves",
        "barrette_meme_professeur" => "Barrette avec deux fois le même professeur",
        "barrette_volumes_differents" => "Barrette aux séances différentes",
        "intervenant_surcharge" => "Professeur avec plus d'heures que de créneaux libres",
        "service_charge_elevee" => "Service très chargé",
        "public_surcharge" => "Classe avec plus d'heures que la grille n'en contient",
        "lieu_specialise_insuffisant" => "Pas assez de salles spécialisées",
        "piece_impossible" => "Cours impossible à placer",
        "lieu_impose_indisponible" => "Salle imposée indisponible",
        "verrous_contradictoires" => "Cours verrouillés qui se chevauchent",
        _ => "Problème à vérifier",
    };
    let sur: Vec<&str> = p
        .objets
        .iter()
        .filter_map(|o| {
            o.id.and_then(|id| noms.iter().find(|(i, _)| *i == id))
                .map(|(_, n)| n.as_str())
                .or(o.code.as_deref())
        })
        .collect();
    let ou = match p.correction.as_str() {
        "service" => "les services des professeurs",
        "indisponibilite" => "les indisponibilités",
        "lieu" => "les salles",
        "verrou" => "les cours verrouillés",
        "grille" => "la grille horaire",
        _ => "la structure",
    };
    let mut s = quoi.to_string();
    if !sur.is_empty() {
        s.push_str(&format!(" : {}", sur.join(", ")));
    }
    if let (Some(d), Some(c)) = (p.demande, p.capacite) {
        s.push_str(&format!(" ({d} demandés pour {c})"));
    }
    format!("{s}. À corriger dans {ou}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_saisie_ne_garde_que_les_champs_de_la_nature() {
        let s = Saisie {
            nature: "trous_max".into(),
            libelle: " Peu de trous ".into(),
            debut: "08:00".into(),
            fin: "09:00".into(),
            jour: "1".into(),
            valeur: "2".into(),
            souple: true,
            ..Default::default()
        };
        let c = corps(Uuid::nil(), &s);
        assert_eq!(
            (c.heure_debut, c.jour_semaine, c.valeur),
            (None, None, Some(2))
        );
        assert_eq!(
            (c.libelle.as_str(), c.force.as_deref()),
            ("Peu de trous", Some("souple"))
        );
        let salle = Saisie {
            nature: "lieu_indisponible".into(),
            souple: true,
            salle: Uuid::from_u128(3).to_string(),
            classe: Uuid::from_u128(4).to_string(),
            ..Default::default()
        };
        let c = corps(Uuid::nil(), &salle);
        assert_eq!(
            (c.lieu_id, c.classe_id, c.force),
            (Some(Uuid::from_u128(3)), None, None)
        );
    }

    #[test]
    fn un_probleme_dit_quoi_et_ou_corriger() {
        let p = ProblemeDiagnosticDto {
            code: "cours_vacant".into(),
            gravite: "avertissement".into(),
            objets: vec![],
            demande: None,
            capacite: None,
            correction: "service".into(),
        };
        assert_eq!(
            libelle_probleme(&p, &[]),
            "Cours sans professeur. À corriger dans les services des professeurs."
        );
    }
}
