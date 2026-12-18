//! Logique d'écran pure du calendrier d'alternance : lecture du texte saisi, rythme régulier proposé, lecture par semaine.
//! Aucune règle métier : le serveur (`ent-db`, PBA6) revalide tout (lieux, doublons, durée, publication).

use chrono::{Datelike, Duration, NaiveDate, Weekday};
use ent_web_api::JourAlternanceApi;

/// Au plus 400 jours par envoi (limite du serveur).
pub const JOURS_MAX: usize = 400;

/// Longueur maximale d'un bloc du rythme proposé (aide de saisie).
pub const SEMAINES_MAX: u32 = 52;

pub const LIEUX: [&str; 3] = ["centre", "entreprise", "conge"];

pub fn libelle_lieu(lieu: &str) -> &'static str {
    match lieu {
        "centre" => "En centre",
        "entreprise" => "En entreprise",
        _ => "Congé",
    }
}

/// Code de lieu depuis la saisie (« centre », « entreprise », « congé » ou « conge », sans tenir compte de la casse).
pub fn lieu_saisi(texte: &str) -> Option<&'static str> {
    match texte.trim().to_lowercase().as_str() {
        "centre" => Some("centre"),
        "entreprise" => Some("entreprise"),
        "conge" | "congé" => Some("conge"),
        _ => None,
    }
}

/// Lit une ligne par jour : `AAAA-MM-JJ;lieu`. Les lignes vides sont ignorées. Erreurs lisibles avec le numéro de ligne.
pub fn lire_jours(texte: &str) -> Result<Vec<JourAlternanceApi>, String> {
    let mut jours: Vec<JourAlternanceApi> = Vec::new();
    for (i, ligne) in texte.lines().enumerate() {
        if ligne.trim().is_empty() {
            continue;
        }
        let n = i + 1;
        let (d, l) = ligne
            .split_once(';')
            .ok_or_else(|| format!("Ligne {n} : « date;lieu » attendu."))?;
        let jour = NaiveDate::parse_from_str(d.trim(), "%Y-%m-%d")
            .map_err(|_| format!("Ligne {n} : date au format AAAA-MM-JJ attendue."))?;
        let lieu = lieu_saisi(l).ok_or_else(|| {
            format!("Ligne {n} : lieu « centre », « entreprise » ou « congé » attendu.")
        })?;
        if jours.iter().any(|j| j.jour == jour) {
            return Err(format!("Ligne {n} : le jour {jour} est déjà listé."));
        }
        jours.push(JourAlternanceApi {
            jour,
            lieu: lieu.to_string(),
        });
        if jours.len() > JOURS_MAX {
            return Err(format!("Un envoi compte {JOURS_MAX} jours au plus."));
        }
    }
    if jours.is_empty() {
        return Err("Saisissez au moins un jour.".to_string());
    }
    Ok(jours)
}

/// Texte éditable d'une liste de jours, triée par date.
pub fn jours_en_texte(jours: &[JourAlternanceApi]) -> String {
    let mut v: Vec<&JourAlternanceApi> = jours.iter().collect();
    v.sort_by_key(|j| j.jour);
    v.iter()
        .map(|j| format!("{};{}", j.jour, j.lieu))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Rythme régulier proposé pour remplir la saisie : des semaines (lundi à vendredi) alternées en centre et en entreprise,
/// de `du` à `au` inclus. C'est une aide de saisie : la personne relit et corrige, le serveur contrôle à l'envoi.
pub fn rythme_en_semaines(
    du: NaiveDate,
    au: NaiveDate,
    semaines_centre: u32,
    semaines_entreprise: u32,
    depart_centre: bool,
) -> Result<Vec<JourAlternanceApi>, String> {
    if semaines_centre == 0 || semaines_entreprise == 0 {
        return Err(
            "Un rythme compte au moins une semaine en centre et une en entreprise.".to_string(),
        );
    }
    if au < du {
        return Err("La fin précède le début.".to_string());
    }
    if (au - du).num_days() as usize > JOURS_MAX {
        return Err("Période trop longue (400 jours au plus) : la couper en deux.".to_string());
    }
    if semaines_centre > SEMAINES_MAX || semaines_entreprise > SEMAINES_MAX {
        return Err(format!("Un bloc compte {SEMAINES_MAX} semaines au plus."));
    }
    let cycle = i64::from(semaines_centre + semaines_entreprise);
    let lundi0 = du - Duration::days(i64::from(du.weekday().num_days_from_monday()));
    let mut v = Vec::new();
    let mut j = du;
    while j <= au {
        if !matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
            let rang = ((j - lundi0).num_days() / 7).rem_euclid(cycle) as u32;
            let en_centre = if depart_centre {
                rang < semaines_centre
            } else {
                rang >= semaines_entreprise
            };
            v.push(JourAlternanceApi {
                jour: j,
                lieu: if en_centre { "centre" } else { "entreprise" }.to_string(),
            });
        }
        j += Duration::days(1);
    }
    if v.is_empty() {
        return Err("La période ne contient aucun jour ouvré.".to_string());
    }
    Ok(v)
}

/// Une semaine du calendrier : nombre de jours par lieu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LigneSemaine {
    pub lundi: NaiveDate,
    pub centre: u32,
    pub entreprise: u32,
    pub conge: u32,
}

/// Lecture par semaine (lundi), dans l'ordre des dates.
pub fn par_semaine(jours: &[JourAlternanceApi]) -> Vec<LigneSemaine> {
    let mut v: Vec<LigneSemaine> = Vec::new();
    let mut tries: Vec<&JourAlternanceApi> = jours.iter().collect();
    tries.sort_by_key(|j| j.jour);
    for j in tries {
        let lundi = j.jour - Duration::days(i64::from(j.jour.weekday().num_days_from_monday()));
        if v.last().is_none_or(|s| s.lundi != lundi) {
            v.push(LigneSemaine {
                lundi,
                centre: 0,
                entreprise: 0,
                conge: 0,
            });
        }
        let s = v.last_mut().expect("semaine ouverte");
        match j.lieu.as_str() {
            "centre" => s.centre += 1,
            "entreprise" => s.entreprise += 1,
            _ => s.conge += 1,
        }
    }
    v
}

/// Résumé de la ligne d'une semaine, pour la lecture.
pub fn texte_semaine(s: &LigneSemaine) -> String {
    let mut p = Vec::new();
    if s.centre > 0 {
        p.push(format!("{} j en centre", s.centre));
    }
    if s.entreprise > 0 {
        p.push(format!("{} j en entreprise", s.entreprise));
    }
    if s.conge > 0 {
        p.push(format!("{} j de congé", s.conge));
    }
    p.join(", ")
}

/// Nombre de jours listés, jour de début et de fin.
pub fn etendue(jours: &[JourAlternanceApi]) -> Option<(NaiveDate, NaiveDate)> {
    let a = jours.iter().map(|j| j.jour).min()?;
    let b = jours.iter().map(|j| j.jour).max()?;
    Some((a, b))
}

/// Texte du taux de présence en centre (le serveur calcule, l'écran formate).
pub fn texte_taux(centre: i64, total: i64, pourcent: f64, sous_le_seuil: bool) -> String {
    format!(
        "{centre} jour(s) en centre sur {total} ({pourcent:.1} %){}",
        if sous_le_seuil {
            " : sous le seuil attendu"
        } else {
            ""
        }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn lecture_des_jours() {
        let j =
            lire_jours("2027-01-04;centre\n\n2027-01-05; Congé \n2027-01-06;ENTREPRISE").unwrap();
        assert_eq!(j.len(), 3);
        assert_eq!(j[1].lieu, "conge");
        assert_eq!(j[2].lieu, "entreprise");
    }

    #[test]
    fn erreurs_lisibles_avec_numero_de_ligne() {
        assert!(lire_jours("  \n").unwrap_err().contains("au moins un jour"));
        assert!(lire_jours("2027-01-04").unwrap_err().starts_with("Ligne 1"));
        assert!(lire_jours("2027-01-04;centre\n04/01/2027;centre")
            .unwrap_err()
            .starts_with("Ligne 2"));
        assert!(lire_jours("2027-01-04;ailleurs")
            .unwrap_err()
            .contains("lieu"));
        let e = lire_jours("2027-01-04;centre\n2027-01-04;entreprise").unwrap_err();
        assert!(e.starts_with("Ligne 2") && e.contains("déjà listé"));
    }

    #[test]
    fn trop_de_jours_refuse() {
        let t = (0..401)
            .map(|i| format!("{};centre", d("2027-01-01") + Duration::days(i)))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(lire_jours(&t).unwrap_err().contains("400"));
    }

    #[test]
    fn aller_retour_texte() {
        let j = lire_jours("2027-01-05;entreprise\n2027-01-04;centre").unwrap();
        let t = jours_en_texte(&j);
        assert_eq!(t, "2027-01-04;centre\n2027-01-05;entreprise");
        assert_eq!(lire_jours(&t).unwrap().len(), 2);
    }

    #[test]
    fn rythme_deux_semaines_centre_trois_entreprise() {
        // 2027-01-04 est un lundi.
        let v = rythme_en_semaines(d("2027-01-04"), d("2027-02-05"), 1, 2, true).unwrap();
        assert_eq!(v.len(), 25, "cinq semaines ouvrées sans week-end");
        let s = par_semaine(&v);
        assert_eq!(s.len(), 5);
        let lieux: Vec<bool> = s.iter().map(|x| x.centre == 5).collect();
        assert_eq!(lieux, vec![true, false, false, true, false]);
        assert!(v
            .iter()
            .all(|j| !matches!(j.jour.weekday(), Weekday::Sat | Weekday::Sun)));
    }

    #[test]
    fn rythme_commencant_en_milieu_de_semaine() {
        // 2027-01-06 est un mercredi : la semaine du 4 est en centre, la suivante en entreprise.
        let v = rythme_en_semaines(d("2027-01-06"), d("2027-01-13"), 1, 1, true).unwrap();
        assert_eq!(v.len(), 6);
        assert!(v[..3].iter().all(|j| j.lieu == "centre"));
        assert!(v[3..].iter().all(|j| j.lieu == "entreprise"));
    }

    #[test]
    fn rythme_depart_en_entreprise() {
        let v = rythme_en_semaines(d("2027-01-04"), d("2027-01-15"), 1, 1, false).unwrap();
        assert_eq!(v[0].lieu, "entreprise");
        assert_eq!(v[5].lieu, "centre");
    }

    #[test]
    fn rythme_refuse_les_entrees_invalides() {
        assert!(rythme_en_semaines(d("2027-01-04"), d("2027-02-01"), 0, 1, true).is_err());
        assert!(rythme_en_semaines(d("2027-02-01"), d("2027-01-04"), 1, 1, true).is_err());
        assert!(rythme_en_semaines(d("2027-01-04"), d("2028-06-01"), 1, 1, true).is_err());
        assert!(rythme_en_semaines(d("2027-01-04"), d("2027-02-01"), u32::MAX, 1, true).is_err());
        assert!(rythme_en_semaines(d("2027-01-04"), d("2027-02-01"), 53, 1, true).is_err());
        assert!(
            rythme_en_semaines(d("2027-01-09"), d("2027-01-10"), 1, 1, true)
                .unwrap_err()
                .contains("jour ouvré")
        );
    }

    #[test]
    fn lecture_par_semaine_et_textes() {
        let j = lire_jours(
            "2027-01-04;centre\n2027-01-05;centre\n2027-01-06;conge\n2027-01-11;entreprise",
        )
        .unwrap();
        let s = par_semaine(&j);
        assert_eq!(s.len(), 2);
        assert_eq!(texte_semaine(&s[0]), "2 j en centre, 1 j de congé");
        assert_eq!(texte_semaine(&s[1]), "1 j en entreprise");
        assert_eq!(etendue(&j), Some((d("2027-01-04"), d("2027-01-11"))));
        assert_eq!(etendue(&[]), None);
    }

    #[test]
    fn taux_et_codes() {
        assert_eq!(
            texte_taux(40, 100, 40.0, true),
            "40 jour(s) en centre sur 100 (40.0 %) : sous le seuil attendu"
        );
        assert_eq!(
            texte_taux(60, 100, 60.0, false),
            "60 jour(s) en centre sur 100 (60.0 %)"
        );
        assert_eq!(libelle_lieu("conge"), "Congé");
    }
}
