//! Logique d'écran pure du plan de formation (socle 49, RH8) : libellés, gestes permis selon l'état, saisie d'une demande.
//! Le serveur reste l'autorité (droit `rh.formation.gerer`) ; l'écran ne propose que les gestes que l'état permet.

use chrono::{Datelike, NaiveDate};
use ent_types::paie_rh::{FormationDto, PlanFormationDto};
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::noyau::phrases_rh::{date_courte, euros};

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "demandee" => "Demandée",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "inscrite" => "Inscrite",
        "realisee" => "Réalisée",
        "annulee" => "Annulée",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str) -> TonEtat {
    match code {
        "demandee" => TonEtat::Avertissement,
        "acceptee" | "inscrite" => TonEtat::Info,
        "realisee" => TonEtat::Ok,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_opco(code: &str) -> &'static str {
    match code {
        "a_demander" => "Prise en charge OPCO à demander",
        "demandee" => "Prise en charge OPCO demandée",
        "accordee" => "Prise en charge OPCO accordée",
        "refusee" => "Prise en charge OPCO refusée",
        _ => "Prise en charge OPCO inconnue",
    }
}

pub fn peut_decider(etat: &str) -> bool {
    etat == "demandee"
}

pub fn peut_inscrire(etat: &str) -> bool {
    etat == "acceptee"
}

pub fn peut_attester(etat: &str) -> bool {
    etat == "inscrite"
}

pub fn peut_annuler(etat: &str) -> bool {
    matches!(etat, "demandee" | "acceptee" | "inscrite")
}

pub fn phrase_formation(f: &FormationDto, nom: &str) -> String {
    let mut p = format!("{nom} : {} ({} h)", f.intitule, f.heures);
    if let Some(o) = f.organisme.as_deref().filter(|o| !o.is_empty()) {
        p.push_str(&format!(", {o}"));
    }
    if let (Some(d), Some(a)) = (f.inscrit_du, f.inscrit_au) {
        p.push_str(&format!(", du {} au {}", date_courte(d), date_courte(a)));
    }
    if let Some(d) = f.attestation_le {
        p.push_str(&format!(", attestée le {}", date_courte(d)));
    }
    if f.etat == "refusee" {
        if let Some(m) = f.motif_refus.as_deref() {
            p.push_str(&format!(" — motif : {m}"));
        }
    }
    p
}

pub fn phrase_plan(p: &PlanFormationDto) -> String {
    format!(
        "Plan {} : {} h acceptées, budget accepté {}.",
        p.annee,
        p.heures_acceptees,
        euros(p.budget_accepte_centimes)
    )
}

/// Année de plan à proposer : l'année de la date donnée.
pub fn annee_du_plan(d: NaiveDate) -> i32 {
    d.year()
}

/// Demande à enregistrer : (salarié, intitulé, organisme, heures, coût en centimes).
pub fn composer_demande(
    salarie: &str,
    intitule: &str,
    organisme: &str,
    heures: &str,
    cout_euros: &str,
) -> Result<(Uuid, String, Option<String>, i32, i64), String> {
    let s = Uuid::parse_str(salarie.trim()).map_err(|_| "Choisissez la personne.".to_string())?;
    let i = intitule.trim();
    if i.chars().count() < 3 || i.chars().count() > 200 {
        return Err("Intitulé : de 3 à 200 caractères.".to_string());
    }
    let h: i32 = heures
        .trim()
        .parse()
        .ok()
        .filter(|h| (1..=2000).contains(h))
        .ok_or_else(|| "Heures : un nombre entier entre 1 et 2000.".to_string())?;
    let cout = if cout_euros.trim().is_empty() {
        0
    } else {
        let v: f64 = cout_euros
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| "Coût : un montant en euros.".to_string())?;
        let c = (v * 100.0).round();
        if !(0.0..=10_000_000.0).contains(&c) {
            return Err("Coût : entre 0 et 100 000 €.".to_string());
        }
        c as i64
    };
    let o = organisme.trim();
    Ok((
        s,
        i.to_string(),
        (!o.is_empty()).then(|| o.to_string()),
        h,
        cout,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(etat: &str) -> FormationDto {
        FormationDto {
            id: Uuid::nil(),
            salarie_id: Uuid::nil(),
            origine: "demande".into(),
            intitule: "Excel".into(),
            organisme: Some("AFPA".into()),
            heures: 14,
            cout_centimes: 90_000,
            annee_plan: 2026,
            etat: etat.into(),
            motif_refus: Some("budget".into()),
            inscrit_du: None,
            inscrit_au: None,
            attestation_le: None,
            opco_etat: "a_demander".into(),
        }
    }

    #[test]
    fn gestes_selon_l_etat() {
        assert!(peut_decider("demandee") && !peut_decider("acceptee"));
        assert!(peut_inscrire("acceptee") && !peut_inscrire("inscrite"));
        assert!(peut_attester("inscrite") && !peut_attester("realisee"));
        assert!(peut_annuler("inscrite") && !peut_annuler("realisee") && !peut_annuler("refusee"));
        assert_eq!(libelle_etat("realisee"), "Réalisée");
        assert_eq!(ton_etat("refusee"), TonEtat::Mal);
    }

    #[test]
    fn phrases() {
        assert_eq!(
            phrase_formation(&f("acceptee"), "Anne Roy"),
            "Anne Roy : Excel (14 h), AFPA"
        );
        assert!(phrase_formation(&f("refusee"), "Anne Roy").ends_with("motif : budget"));
        let p = PlanFormationDto {
            annee: 2026,
            demandes: vec![],
            budget_accepte_centimes: 90_000,
            heures_acceptees: 14,
        };
        assert!(phrase_plan(&p).starts_with("Plan 2026 : 14 h acceptées"));
        assert_eq!(libelle_opco("accordee"), "Prise en charge OPCO accordée");
    }

    #[test]
    fn saisie_d_une_demande() {
        let s = Uuid::from_u128(9).to_string();
        let ok = composer_demande(&s, " Excel ", "", "14", "900,50").unwrap();
        assert_eq!(
            (ok.1.as_str(), ok.2, ok.3, ok.4),
            ("Excel", None, 14, 90_050)
        );
        assert!(composer_demande("", "Excel", "", "14", "").is_err());
        assert!(composer_demande(&s, "ab", "", "14", "").is_err());
        assert!(composer_demande(&s, "Excel", "", "0", "").is_err());
        assert!(composer_demande(&s, "Excel", "", "x", "").is_err());
        assert!(composer_demande(&s, "Excel", "", "14", "-5").is_err());
        assert_eq!(
            composer_demande(&s, "Excel", "AFPA", "3", "")
                .unwrap()
                .2
                .as_deref(),
            Some("AFPA")
        );
        assert_eq!(
            annee_du_plan(NaiveDate::from_ymd_opt(2026, 3, 1).unwrap()),
            2026
        );
    }
}
