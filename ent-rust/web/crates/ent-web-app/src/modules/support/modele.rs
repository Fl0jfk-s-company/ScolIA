//! Phrases du support, sans vue.

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_types::support_editeur::*;
use ent_web_ui::TonEtat;

use crate::noyau::temps::{date_heure_paris, date_heure_phrase, nom_mois};

/// Délai de réponse promis, en clair (une journée ouvrée compte dix heures).
pub fn promesse(gravite: &str) -> String {
    let h = GRAVITES.iter().find(|g| g.0 == gravite).map_or(50, |g| g.2);
    if h < 10 {
        format!("Réponse sous {h} heures ouvrées.")
    } else {
        format!("Réponse sous {} jours ouvrés.", h / 10)
    }
}

pub fn ton_demande(d: &DemandeSupport) -> TonEtat {
    match d.etat.as_str() {
        "attente" => TonEtat::Avertissement,
        "resolue" => TonEtat::Ok,
        "close" => TonEtat::Neutre,
        _ if d.en_retard => TonEtat::Mal,
        _ => TonEtat::Info,
    }
}

/// Où en est la demande, en une phrase.
pub fn suivi(d: &DemandeSupport) -> String {
    match d.etat.as_str() {
        "ouverte" if d.en_retard => "La réponse a pris du retard : l'équipe est prévenue.".into(),
        "ouverte" => format!(
            "Réponse attendue avant le {}.",
            date_heure_phrase(d.echeance_le)
        ),
        "prise" => format!(
            "{} s'en occupe.",
            d.prise_par.as_deref().unwrap_or("L'équipe ScolIA")
        ),
        "attente" => "L'équipe attend votre réponse.".into(),
        "resolue" => "Résolue. Répondez si ce n'est pas le cas.".into(),
        _ => "Close.".into(),
    }
}

/// L'accès est ouvert en ce moment : on peut le couper.
pub fn en_cours(a: &AutorisationSupport, maintenant: DateTime<Utc>) -> bool {
    a.etat == "accordee" && a.fin_le.is_some_and(|f| f > maintenant)
}

pub fn etat_acces(a: &AutorisationSupport, maintenant: DateTime<Utc>) -> (&'static str, TonEtat) {
    match a.etat.as_str() {
        "demandee" => ("Attend votre décision", TonEtat::Avertissement),
        "accordee" if en_cours(a, maintenant) => ("Ouvert", TonEtat::Mal),
        "refusee" => ("Refusé", TonEtat::Neutre),
        "revoquee" => ("Coupé", TonEtat::Neutre),
        _ => ("Terminé", TonEtat::Neutre),
    }
}

/// Ce que l'équipe verra : domaines, durée, périmètre, noms.
pub fn portee(a: &AutorisationSupport) -> String {
    let domaines: Vec<_> = a
        .domaines
        .iter()
        .map(|d| libelle_domaine_support(d))
        .collect();
    let duree = match a.duree_minutes {
        m if m % 60 == 0 && m >= 60 => format!("{} h", m / 60),
        m => format!("{m} minutes"),
    };
    let sujet = a
        .sujet
        .as_deref()
        .map_or("tout l'établissement".into(), |s| format!("seulement {s}"));
    let noms = if a.noms_visibles {
        "avec les noms"
    } else {
        "sans les noms"
    };
    format!(
        "{}. Durée : {duree}, {sujet}, {noms}, en lecture seule.",
        domaines.join(", ")
    )
}

/// Rapport de l'intervention, ligne par ligne.
pub fn consultation(c: &ConsultationSupport) -> String {
    let s = if c.lignes > 1 { "s" } else { "" };
    let noms = if c.noms_visibles {
        "avec les noms"
    } else {
        "sans nom"
    };
    format!(
        "{} : {}, {} ligne{s} {noms}",
        date_heure_paris(c.le),
        libelle_domaine_support(&c.domaine),
        c.lignes
    )
}

pub fn mois(d: NaiveDate) -> String {
    format!("{} {}", nom_mois(d.month()), d.year())
}

pub fn verifier_demande(objet: &str, texte: &str) -> Option<&'static str> {
    if !(5..=160).contains(&objet.trim().chars().count()) {
        Some("Donnez un objet, en 5 à 160 caractères.")
    } else if !(5..=4000).contains(&texte.trim().chars().count()) {
        Some("Décrivez ce qui se passe, en 4 000 caractères au plus.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    fn acces(etat: &str, fin: Option<DateTime<Utc>>) -> AutorisationSupport {
        AutorisationSupport {
            id: uuid::Uuid::nil(),
            demande_numero: 1,
            demande_objet: String::new(),
            intervenant: "Camille".into(),
            motif: String::new(),
            domaines: vec!["comptes".into(), "absences".into()],
            duree_minutes: 120,
            noms_visibles: false,
            sujet: None,
            etat: etat.into(),
            demandee_le: DateTime::UNIX_EPOCH,
            decidee_par: None,
            decidee_le: None,
            fin_le: fin,
            consultations: Vec::new(),
        }
    }

    #[test]
    fn un_acces_expire_n_est_plus_ouvert() {
        let t = DateTime::UNIX_EPOCH;
        let a = acces("accordee", Some(t + Duration::hours(2)));
        assert!(en_cours(&a, t) && etat_acces(&a, t).0 == "Ouvert");
        let apres = t + Duration::hours(3);
        assert!(!en_cours(&a, apres) && etat_acces(&a, apres).0 == "Terminé");
        assert!(!en_cours(&acces("revoquee", Some(apres)), t));
    }

    #[test]
    fn la_portee_se_lit_avant_d_accorder() {
        let mut a = acces("demandee", None);
        assert_eq!(
            portee(&a),
            "Comptes et connexions, Appel et absences. Durée : 2 h, tout l'établissement, sans les noms, en lecture seule."
        );
        a.duree_minutes = 45;
        a.noms_visibles = true;
        a.sujet = Some("la classe 6A".into());
        assert!(portee(&a).contains("45 minutes, seulement la classe 6A, avec les noms"));
    }

    #[test]
    fn promesses_et_saisie() {
        assert_eq!(promesse("bloquant"), "Réponse sous 4 heures ouvrées.");
        assert_eq!(promesse("genant"), "Réponse sous 2 jours ouvrés.");
        assert!(verifier_demande("Oui", "Ceci bloque").is_some());
        assert!(verifier_demande("Appel vide", " ").is_some());
        assert!(verifier_demande("Appel vide", "La liste est vide").is_none());
    }
}
