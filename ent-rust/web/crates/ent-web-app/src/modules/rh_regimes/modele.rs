//! Logique d'écran pure des régimes d'engagement (socle 49, RH23) : libellés et phrases. Le serveur reste l'autorité : il déduit
//! le régime, refuse les combinaisons illégales et masque les effectifs trop faibles. Aucun montant n'apparaît ici.

use chrono::NaiveDate;
use ent_types::paie_rh::{EngagementARevoirDto, MonEngagementDto, RegimeEngagementDto};
use ent_web_ui::TonEtat;

use crate::noyau::phrases_rh::date_courte;

pub fn libelle_nature_engagement(code: &str) -> String {
    match code {
        "aed" => "Assistant d'éducation".to_string(),
        "aesh" => "Accompagnant d'élèves en situation de handicap".to_string(),
        "maitre_contractuel" => "Maître contractuel".to_string(),
        "maitre_delegue" => "Maître délégué".to_string(),
        "salarie_ogec" => "Salarié de l'OGEC".to_string(),
        "agent_collectivite" => "Agent de la collectivité".to_string(),
        "benevole" => "Bénévole".to_string(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_regime(code: &str) -> String {
    match code {
        "droit_prive_ccn" => "Droit privé, convention collective".to_string(),
        "droit_prive_code_travail" => "Droit privé, Code du travail".to_string(),
        "droit_public_contractuel" => "Contractuel de droit public".to_string(),
        "agent_public_etat" => "Agent public de l'État".to_string(),
        "fonctionnaire_territorial" => "Fonctionnaire territorial".to_string(),
        "maitre_agree_contrat_simple" => "Maître agréé, contrat simple".to_string(),
        "volontaire" => "Volontaire".to_string(),
        "benevole" => "Bénévole".to_string(),
        autre => autre.replace('_', " "),
    }
}

pub fn libelle_payeur(code: &str) -> String {
    match code {
        "organisme_gestion" => "L'organisme de gestion (OGEC)".to_string(),
        "etat_rectorat" => "L'État (rectorat)".to_string(),
        "etat_dsden" => "L'État (DSDEN)".to_string(),
        "eple_mutualisateur" => "L'EPLE mutualisateur".to_string(),
        "eple_lui_meme" => "L'EPLE lui-même".to_string(),
        "dgfip_paye_a_facon" => "La DGFiP (paye à façon)".to_string(),
        "collectivite" => "La collectivité".to_string(),
        "aucun" => "Personne (pas de rémunération)".to_string(),
        autre => autre.replace('_', " "),
    }
}

/// Ce que ScolIA fait pour cet engagement.
pub fn libelle_traitement(code: &str) -> &'static str {
    match code {
        "paie" => "ScolIA calcule la paie",
        "suivi_etat" => "ScolIA suit et transmet un état à l'employeur payeur",
        "suivi" => "ScolIA suit seulement",
        "rien" => "Aucun traitement",
        _ => "Traitement inconnu",
    }
}

pub fn libelle_motif(code: &str) -> &'static str {
    match code {
        "sans_regime" => "Aucun régime enregistré",
        "a_confirmer" => "Régime proposé, à confirmer",
        _ => "À examiner",
    }
}

pub fn ton_motif(code: &str) -> TonEtat {
    match code {
        "sans_regime" => TonEtat::Mal,
        _ => TonEtat::Avertissement,
    }
}

pub fn phrase_periode(du: NaiveDate, au: Option<NaiveDate>) -> String {
    match au {
        Some(a) => format!("du {} au {}", date_courte(du), date_courte(a)),
        None => format!("depuis le {}", date_courte(du)),
    }
}

/// Le régime à confirmer d'un engagement : le plus récent encore « proposé ».
pub fn regime_a_confirmer(regimes: &[RegimeEngagementDto]) -> Option<&RegimeEngagementDto> {
    regimes
        .iter()
        .filter(|r| r.etat == "propose")
        .max_by_key(|r| r.du)
}

/// Une phrase, pour la personne concernée, de qui la paie : jamais de montant.
pub fn phrase_mon_engagement(e: &MonEngagementDto) -> String {
    let regime = e.regime_juridique.as_deref().map(libelle_regime);
    let payeur = e.payeur_type.as_deref().map(libelle_payeur);
    let traitement = e.traitement.as_deref().map(libelle_traitement);
    match (regime, payeur, traitement) {
        (Some(r), Some(p), Some(t)) => format!("{r} · payé par {} · {t}", p.to_lowercase_premier()),
        _ => {
            "Le régime de cet engagement n'est pas encore fixé : voyez le secrétariat.".to_string()
        }
    }
}

/// « L'État (rectorat) » → « l'État (rectorat) » : seule la première lettre passe en minuscule.
trait PremierEnMinuscule {
    fn to_lowercase_premier(&self) -> String;
}

impl PremierEnMinuscule for String {
    fn to_lowercase_premier(&self) -> String {
        let mut c = self.chars();
        match c.next() {
            Some(p) => p.to_lowercase().chain(c).collect(),
            None => String::new(),
        }
    }
}

pub fn phrase_a_revoir(e: &EngagementARevoirDto) -> String {
    format!(
        "{} : {}",
        libelle_nature_engagement(&e.nature_engagement),
        libelle_motif(&e.motif).to_lowercase()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    fn regime(du: NaiveDate, etat: &str) -> RegimeEngagementDto {
        RegimeEngagementDto {
            id: Uuid::nil(),
            engagement_id: Uuid::nil(),
            nature_engagement: "aed".into(),
            du,
            au: None,
            regime_juridique: "droit_public_contractuel".into(),
            payeur_type: "eple_mutualisateur".into(),
            payeur_organisme_id: None,
            traitement: "suivi_etat".into(),
            idcc: None,
            etat: etat.into(),
        }
    }

    #[test]
    fn libelles_et_repli() {
        assert_eq!(
            libelle_regime("droit_prive_ccn"),
            "Droit privé, convention collective"
        );
        assert_eq!(libelle_regime("nouveau_regime"), "nouveau regime");
        assert_eq!(libelle_traitement("paie"), "ScolIA calcule la paie");
        assert_eq!(libelle_traitement("x"), "Traitement inconnu");
        assert_eq!(libelle_nature_engagement("aed"), "Assistant d'éducation");
    }

    #[test]
    fn periode() {
        assert_eq!(phrase_periode(d(2026, 9, 1), None), "depuis le 01/09/2026");
        assert_eq!(
            phrase_periode(d(2026, 9, 1), Some(d(2026, 12, 31))),
            "du 01/09/2026 au 31/12/2026"
        );
    }

    #[test]
    fn le_regime_a_confirmer_est_le_plus_recent_propose() {
        let l = vec![
            regime(d(2026, 1, 1), "confirme"),
            regime(d(2026, 3, 1), "propose"),
            regime(d(2026, 2, 1), "propose"),
        ];
        assert_eq!(regime_a_confirmer(&l).map(|r| r.du), Some(d(2026, 3, 1)));
        assert!(regime_a_confirmer(&[regime(d(2026, 1, 1), "confirme")]).is_none());
    }

    #[test]
    fn mon_engagement_sans_regime_renvoie_au_secretariat() {
        let e = MonEngagementDto {
            nature_engagement: "aed".into(),
            du: d(2026, 9, 1),
            au: None,
            regime_juridique: None,
            payeur_type: None,
            traitement: None,
            confirme: false,
        };
        assert!(phrase_mon_engagement(&e).contains("secrétariat"));
        let e = MonEngagementDto {
            regime_juridique: Some("droit_public_contractuel".into()),
            payeur_type: Some("etat_rectorat".into()),
            traitement: Some("suivi_etat".into()),
            confirme: true,
            ..e
        };
        let p = phrase_mon_engagement(&e);
        assert!(p.contains("payé par l'État (rectorat)"), "{p}");
        assert!(!p.contains('€'));
    }

    #[test]
    fn revue() {
        let e = EngagementARevoirDto {
            engagement_id: Uuid::nil(),
            nature_engagement: "aesh".into(),
            motif: "a_confirmer".into(),
        };
        assert_eq!(
            phrase_a_revoir(&e),
            "Accompagnant d'élèves en situation de handicap : régime proposé, à confirmer"
        );
        assert_eq!(ton_motif("sans_regime"), TonEtat::Mal);
    }
}
