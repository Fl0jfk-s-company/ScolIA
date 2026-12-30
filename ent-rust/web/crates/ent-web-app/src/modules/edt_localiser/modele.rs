//! Phrases et regroupements de la page « Où est… ? » (logique pure, testée).

use std::collections::BTreeMap;

use ent_types::edt_t4::{EleveSansCoursDto, LigneHallDto, MaintenantDto, ReleveLocalisationDto};

pub fn usages() -> Vec<(String, String)> {
    [
        ("recherche", "Recherche"),
        ("remise", "Remise à un adulte"),
        ("urgence", "Urgence"),
        ("infirmerie", "Infirmerie"),
    ]
    .iter()
    .map(|(c, n)| (c.to_string(), n.to_string()))
    .collect()
}

pub fn phrase_maintenant(m: &MaintenantDto) -> String {
    match m {
        MaintenantDto::EnCours {
            matiere,
            classe,
            heure_debut,
            heure_fin,
        } => format!(
            "en {matiere} ({classe}), de {} à {}.",
            heure_debut.format("%H:%M"),
            heure_fin.format("%H:%M")
        ),
        MaintenantDto::PasDeCours => {
            "pas de cours en ce moment (permanence ou sortie selon son régime).".to_string()
        }
        MaintenantDto::Indisponible => "information indisponible.".to_string(),
    }
}

/// R-E37 : jamais « absent ».
pub fn phrase_presence(present: bool) -> &'static str {
    if present {
        "disponible dans l'établissement."
    } else {
        "non disponible."
    }
}

/// Élèves regroupés par plage horaire : « 08:00 – 09:00 (2 élèves) » puis « Nom Prénom · classe ».
pub fn plages(eleves: &[EleveSansCoursDto]) -> Vec<(String, Vec<String>)> {
    let mut groupes: BTreeMap<(chrono::NaiveTime, chrono::NaiveTime), Vec<String>> =
        BTreeMap::new();
    for e in eleves {
        let nom = match &e.classe {
            Some(c) => format!("{} · {c}", e.eleve_nom),
            None => e.eleve_nom.clone(),
        };
        groupes
            .entry((e.heure_debut, e.heure_fin))
            .or_default()
            .push(nom);
    }
    groupes
        .into_iter()
        .map(|((d, f), mut noms)| {
            noms.sort();
            noms.dedup();
            let n = noms.len();
            let s = if n > 1 { "s" } else { "" };
            (
                format!(
                    "{} – {} ({n} élève{s})",
                    d.format("%H:%M"),
                    f.format("%H:%M")
                ),
                noms,
            )
        })
        .collect()
}

pub fn ligne_releve(r: &ReleveLocalisationDto) -> String {
    let qui = r
        .lecteur_nom
        .clone()
        .unwrap_or_else(|| "Un personnel".to_string());
    let refus = if r.indisponibles > 0 {
        format!(", dont {} sans réponse", r.indisponibles)
    } else {
        String::new()
    };
    format!(
        "{qui} a cherché {} {} fois{refus} (dernière le {}).",
        r.eleve_nom,
        r.lectures,
        r.derniere.format("%d/%m/%Y")
    )
}

pub fn ligne_hall(l: &LigneHallDto) -> String {
    let etat = match l.etat.as_str() {
        "annulee" | "non_assuree" => "cours annulé".to_string(),
        "deplacee" => "cours déplacé".to_string(),
        "ajoutee" => format!("cours ajouté{}", salle(l)),
        "remplacee" => format!("cours assuré par un autre enseignant{}", salle(l)),
        _ => format!("changement de salle{}", salle(l)),
    };
    format!(
        "{} – {} · {} · {} : {etat}",
        l.heure_debut.format("%H:%M"),
        l.heure_fin.format("%H:%M"),
        l.classe,
        l.matiere_libelle
    )
}

fn salle(l: &LigneHallDto) -> String {
    l.salle
        .as_deref()
        .map(|s| format!(", salle {s}"))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveTime;

    fn h(a: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(a, 0, 0).unwrap()
    }

    #[test]
    fn les_eleves_sont_groupes_par_heure_sans_doublon() {
        let e = |n: &str, d: u32| EleveSansCoursDto {
            eleve_id: uuid::Uuid::nil(),
            eleve_nom: n.into(),
            classe: Some("4B".into()),
            heure_debut: h(d),
            heure_fin: h(d + 1),
        };
        let g = plages(&[
            e("Potter Harry", 10),
            e("Granger Hermione", 10),
            e("Potter Harry", 10),
            e("Weasley Ron", 8),
        ]);
        assert_eq!(g[0].0, "08:00 – 09:00 (1 élève)");
        assert_eq!(
            g[1].1,
            vec![
                "Granger Hermione · 4B".to_string(),
                "Potter Harry · 4B".to_string()
            ]
        );
    }

    #[test]
    fn la_presence_ne_dit_jamais_absent_et_le_hall_ne_nomme_personne() {
        assert!(!phrase_presence(false).contains("absent"));
        let l = LigneHallDto {
            classe: "4B".into(),
            matiere_libelle: "Potions".into(),
            heure_debut: h(8),
            heure_fin: h(9),
            etat: "salle".into(),
            salle: Some("B12".into()),
        };
        assert_eq!(
            ligne_hall(&l),
            "08:00 – 09:00 · 4B · Potions : changement de salle, salle B12"
        );
    }
}
