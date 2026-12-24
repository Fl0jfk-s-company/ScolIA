//! Logique d'écran des vigilances de l'internat (socle 41, lot I4) : codes, état de revue,
//! composition de la pose. Pure : ni Leptos ni réseau. Aucune vigilance n'a de texte libre : elle
//! est codée, pour qu'aucune information de santé ne s'y glisse.

use chrono::NaiveDate;
use ent_types::internat_vie::{VigilanceDto, VigilanceSaisieDto};
use uuid::Uuid;

use super::modele_commun::ErreurChamp;

pub const CODES_VIGILANCE: [(&str, &str); 3] = [
    ("suivi_rapproche", "Suivi rapproché"),
    ("premier_mois", "Premier mois à l'internat"),
    ("accompagner_coucher", "Accompagner le coucher"),
];

pub fn libelle_code(code: &str) -> String {
    CODES_VIGILANCE
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| (*l).to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

/// État affiché : levée (hors vigueur), à réviser (revue hebdomadaire due), en vigueur.
pub fn etat_vigilance(v: &VigilanceDto) -> &'static str {
    if !v.active {
        "Levée"
    } else if v.a_reviser {
        "Revue hebdomadaire due"
    } else {
        "En vigueur"
    }
}

/// Seule une vigilance en vigueur se révise ou se lève.
pub fn peut_agir(v: &VigilanceDto) -> bool {
    v.active
}

/// Vigilances en vigueur d'abord, celles dont la revue est due en tête.
pub fn triees(liste: &[VigilanceDto]) -> Vec<VigilanceDto> {
    let mut v = liste.to_vec();
    v.sort_by_key(|x| (!x.active, !x.a_reviser, x.du));
    v
}

pub fn composer_vigilance(
    eleve: Option<Uuid>,
    code: &str,
    au: &str,
) -> Result<VigilanceSaisieDto, Vec<ErreurChamp>> {
    let err = |champ: &str, m: &str| Err(vec![(champ.to_string(), m.to_string())]);
    let Some(eleve) = eleve else {
        return err("vig-eleve", "Choisissez l'élève.");
    };
    if !CODES_VIGILANCE.iter().any(|(c, _)| *c == code) {
        return err("vig-code", "Choisissez le type de vigilance.");
    }
    let au = match au.trim() {
        "" => None,
        t => match NaiveDate::parse_from_str(t, "%Y-%m-%d") {
            Ok(d) => Some(d),
            Err(_) => return err("vig-au", "Date de fin invalide."),
        },
    };
    Ok(VigilanceSaisieDto {
        eleve_id: eleve,
        code: code.to_string(),
        referent_user_id: None,
        du: None,
        au,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{DateTime, Utc};

    fn v(active: bool, a_reviser: bool, jour: u32) -> VigilanceDto {
        VigilanceDto {
            id: Uuid::from_u128(u128::from(jour)),
            eleve_id: Uuid::from_u128(1),
            code: "premier_mois".into(),
            referent_user_id: None,
            du: NaiveDate::from_ymd_opt(2026, 12, jour).unwrap(),
            au: None,
            revue_le: DateTime::<Utc>::default(),
            a_reviser,
            active,
        }
    }

    #[test]
    fn etats_et_actions() {
        assert_eq!(etat_vigilance(&v(false, true, 1)), "Levée");
        assert_eq!(etat_vigilance(&v(true, true, 1)), "Revue hebdomadaire due");
        assert_eq!(etat_vigilance(&v(true, false, 1)), "En vigueur");
        assert!(peut_agir(&v(true, false, 1)) && !peut_agir(&v(false, false, 1)));
    }

    #[test]
    fn tri_en_vigueur_et_revue_due_d_abord() {
        let t = triees(&[v(false, false, 1), v(true, false, 2), v(true, true, 3)]);
        assert_eq!(t[0].id, Uuid::from_u128(3));
        assert_eq!(t[1].id, Uuid::from_u128(2));
        assert!(!t[2].active);
    }

    #[test]
    fn pose_codee_sans_texte_libre() {
        let e = Uuid::from_u128(5);
        assert_eq!(
            composer_vigilance(None, "premier_mois", "").unwrap_err()[0].0,
            "vig-eleve"
        );
        assert_eq!(
            composer_vigilance(Some(e), "depression", "").unwrap_err()[0].0,
            "vig-code"
        );
        assert_eq!(
            composer_vigilance(Some(e), "premier_mois", "bientôt").unwrap_err()[0].0,
            "vig-au"
        );
        let ok = composer_vigilance(Some(e), "accompagner_coucher", "2027-01-15").unwrap();
        assert_eq!(ok.au, NaiveDate::from_ymd_opt(2027, 1, 15));
        assert!(composer_vigilance(Some(e), "suivi_rapproche", "")
            .unwrap()
            .au
            .is_none());
        assert_eq!(libelle_code("premier_mois"), "Premier mois à l'internat");
    }
}
