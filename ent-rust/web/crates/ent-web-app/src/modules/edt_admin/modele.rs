//! Logique de l'écran « Cours de l'emploi du temps » (pure, sans Leptos ni réseau) : saisie d'un cours, libellés et
//! conflits. Le serveur reste l'autorité (droits, référentiel, conflits).

use chrono::NaiveTime;
use ent_types::edt_s2::{ConflitEdtDto, CreneauSaisieDto};
use uuid::Uuid;

pub const JOURS: [(i16, &str); 7] = [
    (1, "Lundi"),
    (2, "Mardi"),
    (3, "Mercredi"),
    (4, "Jeudi"),
    (5, "Vendredi"),
    (6, "Samedi"),
    (7, "Dimanche"),
];

pub const SEMAINES: [(&str, &str); 3] = [
    ("toutes", "Toutes les semaines"),
    ("a", "Semaine A"),
    ("b", "Semaine B"),
];

pub fn libelle_jour(jour: i16) -> &'static str {
    JOURS
        .iter()
        .find(|(j, _)| *j == jour)
        .map_or("?", |&(_, l)| l)
}

pub fn libelle_semaine_ab(code: &str) -> &'static str {
    match code {
        "a" => "A",
        "b" => "B",
        _ => "Toutes",
    }
}

pub fn horaire(debut: NaiveTime, fin: NaiveTime) -> String {
    format!("{} – {}", debut.format("%H:%M"), fin.format("%H:%M"))
}

fn heure(texte: &str) -> Option<NaiveTime> {
    let t = texte.trim();
    NaiveTime::parse_from_str(t, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(t, "%H:%M:%S"))
        .ok()
}

/// Valeurs du formulaire, telles que saisies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saisie {
    pub classe: String,
    pub groupe: String,
    pub matiere: String,
    pub prof: String,
    pub jour: String,
    pub debut: String,
    pub fin: String,
    pub salle: String,
    pub semaine: String,
}

/// Contrôle de forme puis composition du corps envoyé au serveur (`site` : conservé à la modification).
pub fn composer(s: &Saisie, site: &str) -> Result<CreneauSaisieDto, String> {
    if s.classe.trim().is_empty() {
        return Err("Choisissez la classe.".into());
    }
    if s.matiere.trim().is_empty() {
        return Err("Indiquez la matière.".into());
    }
    let prof_user_id = s
        .prof
        .parse::<Uuid>()
        .map_err(|_| "Choisissez le professeur.".to_string())?;
    let jour_semaine = s
        .jour
        .parse::<i16>()
        .ok()
        .filter(|j| (1..=7).contains(j))
        .ok_or_else(|| "Choisissez le jour.".to_string())?;
    let heure_debut = heure(&s.debut).ok_or_else(|| "Indiquez l'heure de début.".to_string())?;
    let heure_fin = heure(&s.fin).ok_or_else(|| "Indiquez l'heure de fin.".to_string())?;
    if heure_fin <= heure_debut {
        return Err("L'heure de fin doit suivre l'heure de début.".into());
    }
    let salle = s.salle.trim();
    Ok(CreneauSaisieDto {
        classe: s.classe.trim().to_string(),
        groupe_id: s.groupe.parse::<Uuid>().ok(),
        matiere_libelle: s.matiere.trim().to_string(),
        prof_user_id,
        jour_semaine,
        heure_debut,
        heure_fin,
        salle: (!salle.is_empty()).then(|| salle.to_string()),
        site: site.to_string(),
        semaine_ab: if s.semaine.is_empty() {
            "toutes".to_string()
        } else {
            s.semaine.clone()
        },
    })
}

/// « Salle déjà occupée le mardi de 08:00 – 09:00 : B12 ».
pub fn phrase_conflit(c: &ConflitEdtDto) -> String {
    let nature = match c.nature.as_str() {
        "professeur" => "Le professeur a déjà un cours",
        "salle" => "La salle est déjà occupée",
        "classe" => "La classe ou le groupe a déjà un cours",
        "indisponibilite_professeur" => "Le professeur est indisponible",
        "indisponibilite_salle" => "La salle est indisponible",
        _ => "Conflit",
    };
    let base = format!(
        "{nature} le {} de {}",
        libelle_jour(c.jour_semaine).to_lowercase(),
        horaire(c.heure_debut, c.heure_fin)
    );
    if c.detail.trim().is_empty() {
        base
    } else {
        format!("{base} ({})", c.detail.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> Saisie {
        Saisie {
            classe: "4B".into(),
            matiere: "Français".into(),
            prof: Uuid::nil().to_string(),
            jour: "2".into(),
            debut: "08:00".into(),
            fin: "09:00".into(),
            ..Saisie::default()
        }
    }

    #[test]
    fn un_cours_complet_est_compose() {
        let c = composer(&saisie(), "").expect("saisie valide");
        assert_eq!((c.jour_semaine, c.semaine_ab.as_str()), (2, "toutes"));
        assert!(c.groupe_id.is_none() && c.salle.is_none());
    }

    #[test]
    fn les_heures_inversees_sont_refusees() {
        let mut s = saisie();
        s.fin = "07:00".into();
        assert!(composer(&s, "").is_err());
    }
}
