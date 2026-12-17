//! Logique d'écran pure des rapports collectifs RH (socle 49, RH9) : libellés et phrases. Le serveur reste l'autorité :
//! il masque lui-même tout effectif sous le seuil de diffusion ; l'écran n'affiche jamais un nombre qu'il a masqué.

use chrono::{Datelike, NaiveDate};
use ent_types::paie_rh::SeuilObligationDto;

pub fn libelle_categorie(code: &str) -> String {
    match code {
        "cdi" => "CDI".to_string(),
        "cdd" => "CDD".to_string(),
        "alternance" => "Alternance".to_string(),
        "vacation" => "Vacation".to_string(),
        "autre" => "Autres contrats".to_string(),
        autre => autre.to_string(),
    }
}

/// « Atteint » ou « Non atteint » : seul le fait est publié, jamais l'écart (RHP-232).
pub fn phrase_seuil(s: &SeuilObligationDto) -> String {
    format!(
        "{} (seuil : {} salariés) — {}",
        s.libelle,
        s.seuil,
        if s.atteint { "atteint" } else { "non atteint" }
    )
}

/// Début de la période des entrées et sorties : un an avant la date du rapport.
pub fn un_an_avant(au: NaiveDate) -> NaiveDate {
    au.with_year(au.year() - 1)
        .or_else(|| au.pred_opt().and_then(|v| v.with_year(au.year() - 1)))
        .unwrap_or(au)
}

/// Phrase du total d'effectifs : jamais de nombre quand le serveur le masque.
pub fn phrase_total(total: Option<i64>, masque: bool) -> String {
    crate::noyau::phrases_rh::phrase_effectif(total, masque)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn categories_et_seuils() {
        assert_eq!(libelle_categorie("cdi"), "CDI");
        assert_eq!(libelle_categorie("inconnu"), "inconnu");
        let s = SeuilObligationDto {
            code: "cse".into(),
            libelle: "Comité social".into(),
            seuil: 11,
            atteint: true,
        };
        assert_eq!(
            phrase_seuil(&s),
            "Comité social (seuil : 11 salariés) — atteint"
        );
        let s = SeuilObligationDto {
            atteint: false,
            ..s
        };
        assert!(phrase_seuil(&s).ends_with("non atteint"));
    }

    #[test]
    fn periode_d_un_an() {
        assert_eq!(un_an_avant(d(2026, 12, 17)), d(2025, 12, 17));
        // 29 février : la veille, un an plus tôt.
        assert_eq!(un_an_avant(d(2028, 2, 29)), d(2027, 2, 28));
    }

    #[test]
    fn total_masque() {
        assert_eq!(
            phrase_total(Some(4), true),
            crate::noyau::phrases_rh::MASQUE
        );
        assert_eq!(phrase_total(Some(4), false), "4 personnes");
    }
}
