//! Logique d'écran pure du suivi des contrats de l'EPLE (socle 49, RH25) : AED, AESH, PEC, vacataires. Le cap des six ans est
//! calculé par le serveur ; l'écran le dit en phrases. Aucune donnée médicale : l'AESH est suivi par élève, sans diagnostic.

use chrono::NaiveDate;
use ent_types::paie_rh::{AeshEleveDto, SuiviPublicDto};
use ent_web_ui::TonEtat;

use crate::noyau::phrases_rh::date_courte;

pub const CADRES: [(&str, &str); 4] = [
    ("aed", "Assistant d'éducation"),
    ("aesh", "Accompagnant d'élèves en situation de handicap"),
    ("pec", "Parcours emploi compétences"),
    ("vacation", "Vacataire"),
];

pub fn libelle_cadre(code: &str) -> String {
    CADRES
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

/// Jours entre `au` et le cap légal ; négatif quand le cap est dépassé.
pub fn jours_avant_cap(cap: NaiveDate, au: NaiveDate) -> i64 {
    (cap - au).num_days()
}

/// « Six ans atteints le 01/09/2028 (dans 640 jours) » ; `None` hors AED et AESH.
pub fn phrase_cap(
    cap: Option<NaiveDate>,
    au: NaiveDate,
    cdi_propose_le: Option<NaiveDate>,
) -> Option<String> {
    let cap = cap?;
    let j = jours_avant_cap(cap, au);
    let base = match j {
        j if j < 0 => format!("Cap des six ans atteint depuis le {}", date_courte(cap)),
        0 => format!("Cap des six ans atteint aujourd'hui ({})", date_courte(cap)),
        1 => format!("Cap des six ans atteint demain ({})", date_courte(cap)),
        j => format!("Cap des six ans le {} (dans {j} jours)", date_courte(cap)),
    };
    Some(match cdi_propose_le {
        Some(d) => format!("{base} · CDI proposé le {}", date_courte(d)),
        None => base,
    })
}

/// Un cap proche ou dépassé sans proposition de CDI appelle une action.
pub fn ton_cap(
    cap: Option<NaiveDate>,
    au: NaiveDate,
    cdi_propose_le: Option<NaiveDate>,
    horizon: i64,
) -> TonEtat {
    match cap {
        None => TonEtat::Neutre,
        Some(_) if cdi_propose_le.is_some() => TonEtat::Ok,
        Some(c) if jours_avant_cap(c, au) < 0 => TonEtat::Mal,
        Some(c) if jours_avant_cap(c, au) <= horizon => TonEtat::Avertissement,
        Some(_) => TonEtat::Neutre,
    }
}

/// La proposition de CDI ne concerne que l'AED et l'AESH, et une seule fois.
pub fn peut_proposer_cdi(s: &SuiviPublicDto) -> bool {
    matches!(s.cadre.as_str(), "aed" | "aesh") && s.cdi_propose_le.is_none()
}

/// Le bilan de sortie ne concerne que le PEC, et une seule fois.
pub fn peut_noter_bilan(s: &SuiviPublicDto) -> bool {
    s.cadre == "pec" && s.bilan_sortie_le.is_none()
}

pub fn phrase_service(s: &SuiviPublicDto) -> String {
    let mut p = format!("{} h par an", s.heures_annuelles_ref);
    if let Some(f) = s.credit_formation_heures {
        p.push_str(&format!(" · crédit de formation {f} h"));
    }
    p
}

pub fn phrase_autorisation(s: &SuiviPublicDto) -> String {
    match (&s.autorisation_ca_ref, s.autorisation_ca_le) {
        (Some(r), Some(d)) => format!("Autorisation du CA : {r} du {}", date_courte(d)),
        _ => "Autorisation du CA : non renseignée".to_string(),
    }
}

/// Total hebdomadaire d'un AESH sur ses élèves en cours, sans nommer aucun élève.
pub fn phrase_aesh(l: &[AeshEleveDto], au: NaiveDate) -> String {
    let en_cours: Vec<_> = l
        .iter()
        .filter(|a| a.du <= au && a.au.is_none_or(|f| f >= au))
        .collect();
    let minutes: i64 = en_cours
        .iter()
        .map(|a| i64::from(a.heures_hebdo_minutes))
        .sum();
    let n = en_cours.len();
    let eleves = match n {
        0 => return "Aucun élève accompagné en ce moment.".to_string(),
        1 => "1 élève accompagné".to_string(),
        n => format!("{n} élèves accompagnés"),
    };
    format!(
        "{eleves} · {} h {:02} par semaine",
        minutes / 60,
        minutes % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn suivi(cadre: &str) -> SuiviPublicDto {
        SuiviPublicDto {
            id: Uuid::nil(),
            engagement_id: Uuid::nil(),
            cadre: cadre.into(),
            debut_cumul_le: d(2023, 9, 1),
            anciennete_anterieure_jours: 0,
            heures_annuelles_ref: 1607,
            credit_formation_heures: Some(30),
            autorisation_ca_ref: None,
            autorisation_ca_le: None,
            pv_installation_le: None,
            tuteur_agent_id: None,
            bilan_sortie_le: None,
            cap_legal_le: Some(d(2029, 9, 1)),
            cdi_propose_le: None,
        }
    }

    #[test]
    fn cap_en_phrases() {
        let au = d(2026, 12, 17);
        assert_eq!(phrase_cap(None, au, None), None);
        assert_eq!(
            phrase_cap(Some(d(2027, 1, 16)), au, None).unwrap(),
            "Cap des six ans le 16/01/2027 (dans 30 jours)"
        );
        assert!(phrase_cap(Some(d(2026, 12, 1)), au, None)
            .unwrap()
            .starts_with("Cap des six ans atteint depuis"));
        assert!(phrase_cap(Some(d(2026, 12, 18)), au, None)
            .unwrap()
            .contains("demain"));
        assert!(phrase_cap(Some(au), au, Some(d(2026, 11, 1)))
            .unwrap()
            .ends_with("CDI proposé le 01/11/2026"));
    }

    #[test]
    fn tons_du_cap() {
        let au = d(2026, 12, 17);
        assert_eq!(ton_cap(None, au, None, 180), TonEtat::Neutre);
        assert_eq!(ton_cap(Some(d(2026, 12, 1)), au, None, 180), TonEtat::Mal);
        assert_eq!(
            ton_cap(Some(d(2027, 3, 1)), au, None, 180),
            TonEtat::Avertissement
        );
        assert_eq!(ton_cap(Some(d(2029, 1, 1)), au, None, 180), TonEtat::Neutre);
        assert_eq!(
            ton_cap(Some(d(2026, 12, 1)), au, Some(d(2026, 6, 1)), 180),
            TonEtat::Ok
        );
    }

    #[test]
    fn gestes_selon_le_cadre() {
        assert!(peut_proposer_cdi(&suivi("aed")) && peut_proposer_cdi(&suivi("aesh")));
        assert!(!peut_proposer_cdi(&suivi("pec")) && !peut_proposer_cdi(&suivi("vacation")));
        assert!(peut_noter_bilan(&suivi("pec")) && !peut_noter_bilan(&suivi("aed")));
        let mut s = suivi("aed");
        s.cdi_propose_le = Some(d(2026, 1, 1));
        assert!(!peut_proposer_cdi(&s));
    }

    #[test]
    fn service_et_autorisation() {
        let mut s = suivi("aed");
        assert_eq!(
            phrase_service(&s),
            "1607 h par an · crédit de formation 30 h"
        );
        assert_eq!(
            phrase_autorisation(&s),
            "Autorisation du CA : non renseignée"
        );
        s.autorisation_ca_ref = Some("CA-2026-14".into());
        s.autorisation_ca_le = Some(d(2026, 9, 3));
        assert_eq!(
            phrase_autorisation(&s),
            "Autorisation du CA : CA-2026-14 du 03/09/2026"
        );
    }

    #[test]
    fn aesh_sans_nommer_les_eleves() {
        let au = d(2026, 12, 17);
        assert_eq!(phrase_aesh(&[], au), "Aucun élève accompagné en ce moment.");
        let a = |du, f, m| AeshEleveDto {
            id: Uuid::nil(),
            eleve_id: Uuid::nil(),
            du,
            au: f,
            heures_hebdo_minutes: m,
        };
        let l = vec![
            a(d(2026, 9, 1), None, 450),
            a(d(2026, 9, 1), Some(d(2026, 10, 31)), 600),
            a(d(2026, 11, 1), None, 90),
        ];
        assert_eq!(
            phrase_aesh(&l, au),
            "2 élèves accompagnés · 9 h 00 par semaine"
        );
        assert_eq!(libelle_cadre("pec"), "Parcours emploi compétences");
    }
}
