//! Logique d'écran pure du calendrier de l'année : frise par mois, bandeau « À dater », filtre « Mes échéances ».

use chrono::{Datelike, NaiveDate};
use ent_types::annee_jalons::JalonDto;

const MOIS: [&str; 12] = [
    "Janvier",
    "Février",
    "Mars",
    "Avril",
    "Mai",
    "Juin",
    "Juillet",
    "Août",
    "Septembre",
    "Octobre",
    "Novembre",
    "Décembre",
];

pub fn jour(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn visibles(l: &[JalonDto], miennes: bool) -> impl Iterator<Item = &JalonDto> {
    l.iter().filter(move |j| !miennes || j.mienne)
}

/// Jalons sans date, à dater directement ; les désactivés viennent après, et seulement sur demande.
pub fn a_dater(l: &[JalonDto], miennes: bool, desactives: bool) -> Vec<JalonDto> {
    let mut v: Vec<JalonDto> = visibles(l, miennes)
        .filter(|j| (j.actif || desactives) && j.date_echeance.is_none())
        .cloned()
        .collect();
    v.sort_by_key(|j| !j.actif);
    v
}

/// Jalons datés groupés par mois, dans l'ordre chronologique (de la rentrée à l'été).
pub fn frise(l: &[JalonDto], miennes: bool) -> Vec<(String, Vec<JalonDto>)> {
    let mut dates: Vec<&JalonDto> = visibles(l, miennes)
        .filter(|j| j.date_echeance.is_some())
        .collect();
    dates.sort_by_key(|j| (j.date_echeance, j.libelle.clone()));
    let mut out: Vec<(String, Vec<JalonDto>)> = Vec::new();
    for j in dates {
        let d = j.date_echeance.unwrap_or_default();
        let titre = format!("{} {}", MOIS[d.month0() as usize], d.year());
        match out.last_mut() {
            Some((t, v)) if *t == titre => v.push(j.clone()),
            _ => out.push((titre, vec![j.clone()])),
        }
    }
    out
}

/// Ligne sous le libellé : date, qui, état.
pub fn resume(j: &JalonDto, fonction: &str) -> String {
    let mut s = Vec::new();
    if let Some(d) = j.date_echeance {
        s.push(jour(d));
    }
    s.push(match &j.responsable_nom {
        Some(n) => format!("{fonction} : {n}"),
        None => fonction.to_string(),
    });
    if let Some(f) = j.fait_le {
        s.push(format!("fait le {}", jour(f)));
    } else if j.en_retard {
        s.push("en retard".into());
    }
    if !j.actif {
        s.push("désactivé".into());
    }
    if let Some(a) = j.ancienne_date {
        s.push(format!("l'an passé : {}", jour(a)));
    }
    s.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(libelle: &str, date: Option<NaiveDate>, mienne: bool) -> JalonDto {
        JalonDto {
            id: Default::default(),
            modele_code: None,
            libelle: libelle.into(),
            consigne: None,
            lien: None,
            date_echeance: date,
            date_origine: "saisie".into(),
            date_calculee: None,
            ancienne_date: None,
            avance_jours: 14,
            fonction: "direction".into(),
            responsable_user_id: None,
            responsable_nom: None,
            actif: true,
            fait_le: None,
            en_retard: false,
            peut_cocher: false,
            mienne,
            version: 1,
            etapes: vec![],
        }
    }

    #[test]
    fn frise_de_la_rentree_a_l_ete_et_bandeau_a_dater() {
        let d = |a, m, jj| NaiveDate::from_ymd_opt(a, m, jj);
        let l = vec![
            j("juin", d(2027, 6, 1), false),
            j("sept", d(2026, 9, 2), true),
            j("sans", None, false),
        ];
        let f: Vec<_> = frise(&l, false).into_iter().map(|g| g.0).collect();
        assert_eq!(f, ["Septembre 2026", "Juin 2027"]);
        assert_eq!(a_dater(&l, false, false).len(), 1);
        assert_eq!(frise(&l, true).len(), 1);
        assert!(a_dater(&l, true, true).is_empty());
        let mut eteint = j("éteint", None, false);
        eteint.actif = false;
        let l = vec![eteint, j("sans", None, false)];
        assert_eq!(a_dater(&l, false, false).len(), 1);
        let tous: Vec<_> = a_dater(&l, false, true)
            .into_iter()
            .map(|j| j.libelle)
            .collect();
        assert_eq!(tous, ["sans", "éteint"]);
    }
}
