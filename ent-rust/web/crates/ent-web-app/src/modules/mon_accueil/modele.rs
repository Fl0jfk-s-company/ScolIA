//! Logique pure de « Mon accueil » (testée sans navigateur).

use chrono::NaiveDate;
use ent_types::portail_perso::{EcrireRappel, RappelPersonnel, TuilePreference};

/// Déplace un élément d'une place ; hors des bornes, rien ne bouge.
pub fn deplacer<T>(liste: &mut [T], i: usize, vers_le_haut: bool) {
    let j = if vers_le_haut {
        i.checked_sub(1)
    } else {
        i.checked_add(1).filter(|j| *j < liste.len())
    };
    if let Some(j) = j {
        if i < liste.len() {
            liste.swap(i, j);
        }
    }
}

/// Masque ou remontre une tuile ; une tuile que l'établissement tient à montrer reste.
pub fn basculer(liste: &mut [TuilePreference], i: usize) {
    if let Some(t) = liste.get_mut(i) {
        if t.masquable {
            t.masquee = !t.masquee;
        }
    }
}

/// Épingler (POR-218) : la tuile passe en tête et reste affichée ; désépingler la laisse à sa place.
pub fn epingler(liste: &mut Vec<TuilePreference>, i: usize) {
    if i >= liste.len() {
        return;
    }
    if liste[i].epinglee {
        liste[i].epinglee = false;
        return;
    }
    let mut t = liste.remove(i);
    (t.epinglee, t.masquee) = (true, false);
    let place = liste.iter().take_while(|t| t.epinglee).count();
    liste.insert(place, t);
}

pub fn libelle_echeance(r: &RappelPersonnel) -> Option<String> {
    let d = r.echeance_le?;
    let jour = d.format("%d/%m/%Y");
    Some(if r.en_retard {
        format!("En retard depuis le {jour}")
    } else {
        format!("Pour le {jour}")
    })
}

/// Le rappel tel qu'il est, avec sa case cochée ou décochée.
pub fn bascule_fait(r: &RappelPersonnel) -> EcrireRappel {
    EcrireRappel {
        texte: r.texte.clone(),
        echeance_le: r.echeance_le,
        eleve_id: r.eleve_id,
        fait: !r.fait,
    }
}

/// Date d'un champ « date » ; vide : pas d'échéance ; illisible : message.
pub fn lire_date(s: &str) -> Result<Option<NaiveDate>, &'static str> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| "La date n'est pas valable.")
}

pub fn libelle(liste: &[(&str, &str)], code: &str) -> String {
    liste
        .iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn options(liste: &[(&str, &str)]) -> Vec<(String, String)> {
    liste
        .iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn nombre_audience(n: Option<i64>) -> String {
    n.map_or_else(|| "moins de 5".to_string(), |n| n.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(code: &str, masquable: bool) -> TuilePreference {
        TuilePreference {
            code: code.into(),
            titre: code.into(),
            epinglee: false,
            masquee: false,
            masquable,
        }
    }

    #[test]
    fn monter_et_descendre_sans_sortir_de_la_liste() {
        let mut l = vec!["a", "b", "c"];
        deplacer(&mut l, 0, true);
        deplacer(&mut l, 2, false);
        assert_eq!(l, ["a", "b", "c"]);
        deplacer(&mut l, 2, true);
        assert_eq!(l, ["a", "c", "b"]);
        deplacer(&mut l, 9, true);
        assert_eq!(l, ["a", "c", "b"]);
    }

    #[test]
    fn une_tuile_essentielle_ne_se_masque_pas() {
        let mut l = vec![t("a", true), t("b", false)];
        basculer(&mut l, 0);
        basculer(&mut l, 1);
        assert!(l[0].masquee && !l[1].masquee);
    }

    #[test]
    fn epingler_met_en_tete_et_reaffiche() {
        let t = |code: &str, masquee: bool| TuilePreference {
            code: code.into(),
            titre: code.into(),
            masquable: true,
            epinglee: false,
            masquee,
        };
        let mut l = vec![t("a", false), t("b", false), t("c", true)];
        epingler(&mut l, 2);
        epingler(&mut l, 2);
        let codes: Vec<&str> = l.iter().map(|t| t.code.as_str()).collect();
        assert_eq!(codes, ["c", "b", "a"]);
        assert!(l[0].epinglee && !l[0].masquee && l[1].epinglee && !l[2].epinglee);
        epingler(&mut l, 0);
        assert!(!l[0].epinglee);
    }

    #[test]
    fn dates_et_nombres() {
        assert_eq!(lire_date(" "), Ok(None));
        assert!(lire_date("demain").is_err());
        assert!(lire_date("2026-12-26").unwrap().is_some());
        assert_eq!(nombre_audience(None), "moins de 5");
        assert_eq!(libelle(&[("a", "Un")], "z"), "z");
    }
}
