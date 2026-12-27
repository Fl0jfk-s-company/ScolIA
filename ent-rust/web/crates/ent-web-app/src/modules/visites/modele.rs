//! Logique d'écran pure des visites (socle 6, lot P10, PRS-125) : libellés, tons, phrases. Le serveur décide.

use chrono::NaiveDate;
use ent_types::personnels_temporaires::VisiteDto;
use ent_web_ui::TonEtat;

pub fn options_natures() -> Vec<(String, String)> {
    ["inspection", "formation", "tutelle_externe", "controle"]
        .into_iter()
        .map(|c| (c.to_string(), libelle_nature(c).to_string()))
        .collect()
}

pub fn libelle_nature(code: &str) -> &'static str {
    match code {
        "inspection" => "Inspection",
        "formation" => "Formateur",
        "tutelle_externe" => "Tuteur extérieur",
        "controle" => "Contrôle",
        _ => "Visite",
    }
}

/// Lectures possibles, avec ce que le visiteur verra vraiment.
pub const LECTURES: [(&str, &str); 4] = [
    ("cahier", "Cahier de textes (séances et travaux publiés)"),
    ("progression", "Progression (si l'enseignant l'a partagée)"),
    ("edt", "Emploi du temps de la visite"),
    ("liste_classe", "Liste de la classe (noms et prénoms)"),
];

pub fn libelle_lecture(code: &str) -> &'static str {
    match code {
        "cahier" => "Cahier de textes",
        "progression" => "Progression",
        "edt" => "Emploi du temps",
        "liste_classe" => "Liste de la classe",
        _ => "Lecture",
    }
}

pub fn etat_visite(code: &str) -> (&'static str, TonEtat) {
    match code {
        "a_venir" => ("À venir", TonEtat::Info),
        "actif" => ("En cours", TonEtat::Ok),
        "termine" => ("Terminée", TonEtat::Neutre),
        "revoque" => ("Close", TonEtat::Neutre),
        _ => ("Inconnu", TonEtat::Neutre),
    }
}

pub fn ouverte(v: &VisiteDto) -> bool {
    matches!(v.etat.as_str(), "a_venir" | "actif")
}

pub fn phrase_periode(du: NaiveDate, au: NaiveDate) -> String {
    if du == au {
        format!("Le {}", du.format("%d/%m/%Y"))
    } else {
        format!("Du {} au {}", du.format("%d/%m/%Y"), au.format("%d/%m/%Y"))
    }
}

pub fn phrase_lectures(n: i64) -> String {
    match n {
        0 => "Aucune lecture".into(),
        1 => "1 lecture".into(),
        n => format!("{n} lectures"),
    }
}

/// Une visite prévue sans compte du visiteur ne servira à rien : il faut l'inviter.
pub fn a_inviter(v: &VisiteDto) -> bool {
    ouverte(v) && !v.visiteur_a_un_compte
}

#[cfg(test)]
mod tests {
    use super::*;

    fn visite(etat: &str, compte: bool) -> VisiteDto {
        let j = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap_or_default();
        VisiteDto {
            id: uuid::Uuid::nil(),
            visiteur: "Camille Roy".into(),
            visiteur_a_un_compte: compte,
            visiteur_agent_id: uuid::Uuid::nil(),
            nature: "inspection".into(),
            enseignant: "Alex Martin".into(),
            cours: vec![],
            lectures: vec!["cahier".into()],
            jour_du: j,
            jour_au: j,
            etat: etat.into(),
            prolongeable: true,
            nb_lectures: 0,
        }
    }

    #[test]
    fn inviter_ne_se_propose_que_pour_une_visite_ouverte_sans_compte() {
        assert!(a_inviter(&visite("a_venir", false)));
        assert!(!a_inviter(&visite("a_venir", true)));
        assert!(!a_inviter(&visite("termine", false)));
        assert!(!a_inviter(&visite("revoque", false)));
    }

    #[test]
    fn chaque_nature_et_chaque_lecture_du_serveur_a_son_libelle() {
        use ent_types::personnels_temporaires::{LECTURES_VISITE, NATURES_VISITE};
        for n in NATURES_VISITE {
            assert_ne!(libelle_nature(n), "Visite", "{n}");
        }
        assert_eq!(options_natures().len(), NATURES_VISITE.len());
        assert_eq!(LECTURES.map(|(c, _)| c), LECTURES_VISITE);
        for l in LECTURES_VISITE {
            assert_ne!(libelle_lecture(l), "Lecture", "{l}");
        }
    }

    #[test]
    fn une_journee_se_dit_simplement() {
        let j = |d| NaiveDate::from_ymd_opt(2026, 3, d).unwrap_or_default();
        assert_eq!(phrase_periode(j(10), j(10)), "Le 10/03/2026");
        assert_eq!(phrase_periode(j(10), j(12)), "Du 10/03/2026 au 12/03/2026");
        assert_eq!(phrase_lectures(1), "1 lecture");
    }
}
