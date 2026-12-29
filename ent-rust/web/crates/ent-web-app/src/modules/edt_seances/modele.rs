//! Mise en forme et validation de l'écran « Modifier une séance ».

use chrono::NaiveTime;
use ent_types::edt_t3::{ChangementSeanceDto, EffetsAvalDto, SeanceDuJourDto};
use uuid::Uuid;

use crate::modules::edt_perturbations::modele::date;

/// Changements proposés pour une séance à venir.
pub const ACTIONS: [(&str, &str); 7] = [
    ("annuler", "Annuler le cours"),
    ("salle", "Changer de salle"),
    ("horaire", "Changer d'heure (même jour)"),
    ("deplacer", "Déplacer à un autre jour"),
    ("fusion", "Réunir avec un autre cours"),
    ("autre_cours", "Remplacer par un autre cours"),
    ("ajout", "Ajouter une séance"),
];

pub const CORRECTIONS: [(&str, &str); 4] = [
    ("tenue", "Le cours a bien eu lieu"),
    ("non_tenue", "Le cours n'a pas eu lieu"),
    ("salle", "La salle était différente"),
    ("horaire", "L'horaire était différent"),
];

pub fn heure(s: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(s.trim(), "%H:%M").ok()
}

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "annulee" => "Annulé",
        "deplacee" => "Déplacé ailleurs",
        "neutralisee" => "Supprimé par un événement",
        "non_assuree" => "Non assuré",
        "modifiee" => "Modifié",
        "ajoutee" => "Ajouté",
        _ => "Prévu",
    }
}

pub fn ligne(s: &SeanceDuJourDto) -> String {
    let prof = match (&s.prof_nom, &s.remplacant_nom) {
        (_, Some(r)) => format!("remplacé par {r}"),
        (Some(p), None) => p.clone(),
        (None, None) => String::new(),
    };
    let mut t = format!(
        "{}-{}, {} {}",
        s.heure_debut.format("%H:%M"),
        s.heure_fin.format("%H:%M"),
        s.matiere_libelle,
        s.classe
    );
    if !prof.is_empty() {
        t.push_str(&format!(", {prof}"));
    }
    if let Some(salle) = s.salle.as_deref().filter(|x| !x.is_empty()) {
        t.push_str(&format!(", salle {salle}"));
    }
    t
}

pub fn libelle_modification(type_code: &str) -> &'static str {
    match type_code {
        "annulation" => "l'annulation",
        "neutralisation" => "la suppression",
        "deplacement" => "le déplacement",
        "changement_lieu" => "le changement de salle",
        "changement_horaire" => "le changement d'heure",
        "intervenant" => "le remplacement",
        "fusion" => "le regroupement",
        "ajout" => "l'ajout",
        _ => "la modification",
    }
}

/// Ce qu'une correction du passé touche en aval : on le dit, rien n'est défait en silence.
pub fn effets(e: &EffetsAvalDto) -> String {
    let mut a = Vec::new();
    if e.appel_deja_fait {
        a.push("l'appel".to_string());
    }
    if e.contenus_cahier > 0 {
        a.push(format!(
            "{} contenu(s) du cahier de textes",
            e.contenus_cahier
        ));
    }
    if e.travaux > 0 {
        a.push(format!("{} travail(aux) à faire", e.travaux));
    }
    if a.is_empty() {
        "Séance corrigée.".to_string()
    } else {
        format!("Séance corrigée. À vérifier : {}.", a.join(", "))
    }
}

/// Ce que la personne a saisi.
#[derive(Clone, Debug, Default)]
pub struct Saisie {
    pub action: String,
    pub jour: String,
    pub debut: String,
    pub fin: String,
    pub salle: String,
    pub cours: String,
    pub avec: String,
}

fn horaire(s: &Saisie) -> Result<(NaiveTime, NaiveTime), String> {
    let d = heure(&s.debut).ok_or("Saisissez l'heure de début.")?;
    let f = heure(&s.fin).ok_or("Saisissez l'heure de fin.")?;
    if f <= d {
        return Err("L'heure de fin doit suivre l'heure de début.".to_string());
    }
    Ok((d, f))
}

fn id(s: &str, message: &str) -> Result<Uuid, String> {
    Uuid::parse_str(s).map_err(|_| message.to_string())
}

/// Saisie → changement, ou ce qui manque.
pub fn changement(s: &Saisie) -> Result<ChangementSeanceDto, String> {
    Ok(match s.action.as_str() {
        "annuler" => ChangementSeanceDto::Annulation,
        "salle" => ChangementSeanceDto::ChangementLieu {
            lieu_id: id(&s.salle, "Choisissez la salle.")?,
        },
        "horaire" => {
            let (heure_debut, heure_fin) = horaire(s)?;
            ChangementSeanceDto::ChangementHoraire {
                heure_debut,
                heure_fin,
            }
        }
        "deplacer" => {
            let nouveau_jour = date(&s.jour).ok_or("Choisissez le nouveau jour.")?;
            let (heure_debut, heure_fin) = horaire(s)?;
            ChangementSeanceDto::Deplacement {
                nouveau_jour,
                heure_debut,
                heure_fin,
                lieu_id: Uuid::parse_str(&s.salle).ok(),
            }
        }
        "fusion" => ChangementSeanceDto::Fusion {
            avec_seance_id: id(&s.avec, "Choisissez le cours à réunir.")?,
        },
        "autre_cours" => ChangementSeanceDto::AutreCours {
            cours_id: id(&s.cours, "Choisissez le cours.")?,
        },
        "ajout" => {
            let jour = date(&s.jour).ok_or("Choisissez le jour.")?;
            let (heure_debut, heure_fin) = horaire(s)?;
            ChangementSeanceDto::Ajout {
                cours_id: id(&s.cours, "Choisissez le cours.")?,
                jour,
                heure_debut,
                heure_fin,
                lieu_id: Uuid::parse_str(&s.salle).ok(),
            }
        }
        _ => return Err("Choisissez le changement.".to_string()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_incomplete_et_complete() {
        let mut s = Saisie {
            action: "horaire".into(),
            debut: "10:00".into(),
            fin: "09:00".into(),
            ..Default::default()
        };
        assert!(changement(&s).is_err());
        s.fin = "11:00".into();
        assert!(matches!(
            changement(&s),
            Ok(ChangementSeanceDto::ChangementHoraire { .. })
        ));
        s.action = "deplacer".into();
        assert!(changement(&s).is_err(), "il manque le jour");
        s.action = String::new();
        assert!(changement(&s).is_err());
    }
}
