//! Libellés et composition des saisies de l'écran « Sécurité des locaux ». Fonctions pures.

use chrono::NaiveDate;
use ent_types::materiel_securite::*;

pub const TYPES: [(&str, &str); 15] = [
    ("extincteurs", "Extincteurs et RIA (1 an)"),
    ("alarme_ssi", "Alarme et sécurité incendie (1 an)"),
    ("ssi_triennale", "SSI A ou B, organisme agréé (3 ans)"),
    ("desenfumage", "Désenfumage (1 an)"),
    ("electricite", "Électricité (1 an)"),
    ("eclairage_securite", "Éclairage de sécurité (1 an)"),
    ("gaz", "Gaz (1 an)"),
    ("chauffage_ventilation", "Chauffage et ventilation (1 an)"),
    ("cuisson_hottes", "Cuisson et hottes (1 an)"),
    ("ascenseur", "Ascenseur, organisme agréé (5 ans)"),
    ("portes_automatiques", "Portes automatiques (6 mois)"),
    ("equipements_sportifs", "Équipements sportifs (1 an)"),
    ("aires_jeux", "Aires de jeux (1 an)"),
    ("vehicule", "Véhicule (1 an)"),
    ("autre", "Autre (1 an)"),
];
pub const COMMANDITAIRES: [(&str, &str); 3] = [
    ("etablissement", "L'établissement"),
    ("collectivite", "La collectivité"),
    ("organisme_gestion", "L'organisme de gestion"),
];
pub const RESULTATS: [(&str, &str); 3] = [
    ("conforme", "Conforme"),
    ("observations", "Avec observations"),
    ("non_conforme", "Non conforme"),
];
pub const VISITES: [(&str, &str); 3] = [
    ("periodique", "Périodique"),
    ("inopinee", "Inopinée"),
    ("reception", "Réception"),
];
pub const AVIS: [(&str, &str); 2] = [("favorable", "Favorable"), ("defavorable", "Défavorable")];
pub const RUBRIQUES: [(&str, &str); 4] = [
    ("travaux", "Travaux"),
    ("personnel_securite", "Personnel de sécurité"),
    (
        "consignes",
        "Consignes (dont évacuation selon les types de handicap)",
    ),
    ("exercice", "Exercice d'évacuation"),
];

pub fn options(t: &[(&str, &str)]) -> Vec<(String, String)> {
    t.iter()
        .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
        .collect()
}

pub fn libelle(t: &[(&str, &str)], code: &str) -> String {
    t.iter()
        .find(|(c, _)| *c == code)
        .map_or_else(|| code.to_string(), |(_, l)| (*l).to_string())
}

pub fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn date(t: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| format!("Indiquez {quoi}."))
}

fn date_opt(t: &str, quoi: &str) -> Result<Option<NaiveDate>, String> {
    if t.trim().is_empty() {
        Ok(None)
    } else {
        date(t, quoi).map(Some)
    }
}

fn requis(t: &str, quoi: &str) -> Result<String, String> {
    let t = t.trim();
    if t.is_empty() {
        Err(format!("Indiquez {quoi}."))
    } else {
        Ok(t.to_string())
    }
}

fn opt(t: &str) -> Option<String> {
    Some(t.trim().to_string()).filter(|t| !t.is_empty())
}

pub fn composer_controle(
    type_controle: &str,
    nom: &str,
    commandee_par: &str,
    periodicite: &str,
    derniere: &str,
) -> Result<SecuControleSaisieDto, String> {
    let periodicite_mois = match opt(periodicite) {
        None => None,
        Some(t) => Some(
            t.parse::<i32>()
                .ok()
                .filter(|m| (1..=120).contains(m))
                .ok_or("La périodicité va de 1 à 120 mois.")?,
        ),
    };
    Ok(SecuControleSaisieDto {
        type_controle: type_controle.to_string(),
        libelle: requis(nom, "l'équipement concerné")?,
        batiment_id: None,
        periodicite_mois,
        organisme_requis: None,
        commandee_par: commandee_par.to_string(),
        derniere_le: date_opt(derniere, "la date de la dernière vérification")?,
        prochaine_le: None,
    })
}

pub fn composer_verification(
    le: &str,
    organisme: &str,
    resultat: &str,
    rapport: &str,
) -> Result<SecuVerificationSaisieDto, String> {
    Ok(SecuVerificationSaisieDto {
        realisee_le: date(le, "la date de la vérification")?,
        organisme: opt(organisme),
        resultat: resultat.to_string(),
        rapport_ref: opt(rapport),
    })
}

pub fn composer_commission(
    le: &str,
    type_visite: &str,
    avis: &str,
    pv: &str,
) -> Result<SecuCommissionSaisieDto, String> {
    Ok(SecuCommissionSaisieDto {
        passee_le: date(le, "la date de la visite")?,
        type_visite: type_visite.to_string(),
        avis: avis.to_string(),
        pv_ref: opt(pv),
    })
}

/// `origine` : vide, `v:<id>` (vérification) ou `c:<id>` (commission).
pub fn composer_prescription(
    nom: &str,
    responsable: &str,
    echeance: &str,
    origine: &str,
) -> Result<SecuPrescriptionSaisieDto, String> {
    let id = |t: &str| uuid::Uuid::parse_str(t).ok();
    Ok(SecuPrescriptionSaisieDto {
        libelle: requis(nom, "la prescription à lever")?,
        responsable_user_id: id(responsable).ok_or("Choisissez le responsable.")?,
        echeance: date(echeance, "l'échéance")?,
        verification_id: origine.strip_prefix("v:").and_then(id),
        commission_id: origine.strip_prefix("c:").and_then(id),
    })
}

pub fn composer_entree(
    rubrique: &str,
    le: &str,
    nom: &str,
    detail: &str,
    entreprise: &str,
) -> Result<SecuEntreeSaisieDto, String> {
    if rubrique == "travaux" && opt(entreprise).is_none() {
        return Err("Indiquez l'entreprise qui a fait les travaux.".into());
    }
    Ok(SecuEntreeSaisieDto {
        rubrique: rubrique.to_string(),
        date: date(le, "la date")?,
        libelle: requis(nom, "le libellé")?,
        detail: opt(detail),
        entreprise: opt(entreprise),
    })
}

pub fn composer_reglage(
    categorie: &str,
    hebergement: &str,
    commission: &str,
    exercices: &str,
    rappel: &str,
) -> Result<SecuReglageDto, String> {
    let nombre = |t: &str, min: i32, max: i32, quoi: &str| {
        t.trim()
            .parse::<i32>()
            .ok()
            .filter(|n| (min..=max).contains(n))
            .ok_or(format!("{quoi} : de {min} à {max}."))
    };
    Ok(SecuReglageDto {
        categorie_erp: categorie.parse().ok(),
        hebergement: hebergement == "oui",
        commission_mois: match opt(commission) {
            None => None,
            Some(t) => Some(nombre(&t, 6, 120, "Périodicité de la commission (mois)")?),
        },
        exercices_par_an: nombre(exercices, 2, 12, "Exercices par an")?,
        rappel_jours: nombre(rappel, 7, 180, "Rappel (jours)")?,
    })
}

pub fn ligne_controle(c: &SecuControleDto) -> String {
    let mut l = format!(
        "{} · tous les {} mois · prochaine avant le {}",
        c.libelle,
        c.periodicite_mois,
        date_fr(c.prochaine_le)
    );
    if let Some(d) = c.derniere_le {
        l.push_str(&format!(" · dernière le {}", date_fr(d)));
    }
    l.push_str(&format!(
        " · commandée par : {}",
        libelle(&COMMANDITAIRES, &c.commandee_par).to_lowercase()
    ));
    if let Some(s) = &c.suivi {
        l.push_str(&format!(" · en cours : {s}"));
    }
    if !c.actif {
        l.push_str(" · retiré du suivi");
    } else if c.etat == "depasse" {
        l.push_str(" · ÉCHÉANCE DÉPASSÉE");
    } else if c.etat == "proche" {
        l.push_str(" · à programmer");
    }
    l
}

pub fn ligne_prescription(p: &SecuPrescriptionDto) -> String {
    let mut l = format!(
        "{} · {} · avant le {}",
        p.libelle,
        p.responsable_nom,
        date_fr(p.echeance)
    );
    if let Some(o) = &p.origine {
        l.push_str(&format!(" · {o}"));
    }
    match (p.levee_le, &p.justificatif) {
        (Some(d), j) => l.push_str(&format!(
            " · levée le {} ({})",
            date_fr(d),
            j.clone().unwrap_or_default()
        )),
        _ if p.en_retard => l.push_str(" · EN RETARD"),
        _ => {}
    }
    l
}

pub fn alertes(t: &SecuTableauDto) -> Vec<String> {
    let mut a = Vec::new();
    if t.controles_depasses > 0 {
        a.push(format!(
            "{} vérification(s) en retard.",
            t.controles_depasses
        ));
    }
    if t.controles_proches > 0 {
        a.push(format!(
            "{} vérification(s) à programmer.",
            t.controles_proches
        ));
    }
    if t.prescriptions_ouvertes > 0 {
        a.push(format!(
            "{} prescription(s) à lever, dont {} en retard.",
            t.prescriptions_ouvertes, t.prescriptions_en_retard
        ));
    }
    if t.commission_avis.as_deref() == Some("defavorable") {
        a.push("Dernier avis de la commission de sécurité : défavorable.".to_string());
    }
    if let Some(d) = t.commission_prochaine {
        a.push(format!(
            "Prochaine visite de la commission attendue avant le {}.",
            date_fr(d)
        ));
    }
    if let Some(e) = &t.exercices {
        if e.premier_mois == "en_retard" {
            a.push("Le premier exercice d'évacuation de l'année n'a pas eu lieu dans le mois de la rentrée.".to_string());
        }
        a.push(format!(
            "Exercices d'évacuation cette année : {} sur {}.",
            e.faits, e.attendus
        ));
    }
    if t.dgi_ouverts > 0 {
        a.push(format!(
            "{} danger(s) grave(s) et imminent(s) non clos.",
            t.dgi_ouverts
        ));
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisies_controlees() {
        assert!(composer_controle("gaz", "", "etablissement", "", "").is_err());
        assert!(composer_controle("gaz", "Chaufferie", "etablissement", "0", "").is_err());
        let c = composer_controle("gaz", "Chaufferie", "collectivite", "", "2026-09-01").unwrap();
        assert_eq!(c.periodicite_mois, None);
        assert!(composer_entree("travaux", "2026-09-01", "Cloison", "", "").is_err());
        assert!(composer_prescription("Porte", "", "2026-12-01", "").is_err());
        let id = uuid::Uuid::from_u128(1);
        let p = composer_prescription("Porte", &id.to_string(), "2026-12-01", &format!("c:{id}"))
            .unwrap();
        assert_eq!((p.commission_id, p.verification_id), (Some(id), None));
        assert!(composer_reglage("3", "oui", "", "1", "30").is_err());
    }
}
