//! Logique d'écran pure des procurations et cartes de retrait (testée en natif).

use chrono::NaiveDate;
use ent_types::remise_gestes::{CarteVerifieeDto, ProcurationDemandeDto};

pub const DROITS: [&str; 4] = [
    "remise",
    "recevoir_urgences",
    "justifier_absence",
    "signer_quotidien",
];

pub fn libelle_droit(d: &str) -> &'static str {
    match d {
        "remise" => "Venir chercher l'enfant",
        "recevoir_urgences" => "Être appelée en cas d'urgence",
        "justifier_absence" => "Justifier une absence",
        "signer_quotidien" => "Signer les autorisations courantes",
        _ => "Autre",
    }
}

pub fn libelle_statut(s: &str) -> &'static str {
    match s {
        "demandee" => "En attente de validation",
        "active" => "Validée",
        "refusee" => "Refusée",
        "revoquee" => "Retirée",
        "terminee" => "Terminée",
        _ => "",
    }
}

pub fn libelle_verdict(v: &str) -> &'static str {
    match v {
        "autorisee" => "Personne autorisée aujourd'hui",
        "interdite" => "Ne pas remettre l'élève : prévenir la direction",
        "sans_cible" => "Ne pas remettre : une interdiction est en vigueur, prévenir la direction",
        _ => "Cette personne n'est plus autorisée à prendre l'élève",
    }
}

pub fn periode(du: NaiveDate, au: NaiveDate) -> String {
    format!("du {} au {}", du.format("%d/%m/%Y"), au.format("%d/%m/%Y"))
}

/// Statut du jour en phrases courtes.
pub fn alertes_statut(c: &CarteVerifieeDto) -> Vec<&'static str> {
    let mut v = Vec::new();
    if c.acces_interdit {
        v.push("Accès à l'établissement suspendu aujourd'hui.");
    }
    if c.absent_ce_matin {
        v.push("Noté absent ce matin.");
    }
    if c.en_sortie {
        v.push("Déjà en sortie.");
    }
    if c.prevenu {
        v.push("La famille a prévenu pour aujourd'hui.");
    }
    if v.is_empty() {
        v.push("Aucun événement particulier aujourd'hui.");
    }
    v
}

#[derive(Debug, Default, Clone)]
pub struct Demande {
    pub enfant: String,
    pub prenom: String,
    pub nom: String,
    pub telephone: String,
    pub relation: String,
    pub du: String,
    pub au: String,
    pub droits: Vec<String>,
}

pub fn saisie_demande(s: &Demande) -> Result<ProcurationDemandeDto, &'static str> {
    let eleve_id = s.enfant.parse().map_err(|_| "Choisissez l'enfant.")?;
    if s.prenom.trim().is_empty() || s.nom.trim().is_empty() || s.relation.trim().is_empty() {
        return Err("Indiquez le prénom, le nom et le lien avec l'enfant.");
    }
    let (Ok(du), Ok(au)) = (s.du.parse::<NaiveDate>(), s.au.parse::<NaiveDate>()) else {
        return Err("Les deux dates sont obligatoires.");
    };
    if au < du {
        return Err("La date de fin précède la date de début.");
    }
    if s.droits.is_empty() {
        return Err("Cochez au moins un droit.");
    }
    Ok(ProcurationDemandeDto {
        eleve_id,
        nom: s.nom.trim().to_string(),
        prenom: s.prenom.trim().to_string(),
        telephone: Some(s.telephone.trim().to_string()).filter(|t| !t.is_empty()),
        relation: s.relation.trim().to_string(),
        du,
        au,
        droits: s.droits.clone(),
    })
}

/// Zone de silence du QR, en modules.
const MARGE: usize = 4;

pub fn taille_vue(qr: &[String]) -> usize {
    qr.len() + 2 * MARGE
}

/// Tracé SVG des modules sombres (un carré de côté 1 par module).
pub fn chemin_qr(qr: &[String]) -> String {
    let mut d = String::new();
    for (y, ligne) in qr.iter().enumerate() {
        for (x, c) in ligne.chars().enumerate() {
            if c == '1' {
                d.push_str(&format!("M{} {}h1v1h-1z", x + MARGE, y + MARGE));
            }
        }
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demande_complete_exigee() {
        let mut s = Demande {
            enfant: "00000000-0000-0000-0000-000000000007".into(),
            prenom: "Ana".into(),
            nom: "Roy".into(),
            relation: "tante".into(),
            du: "2027-03-01".into(),
            au: "2027-04-01".into(),
            droits: vec!["remise".into()],
            ..Demande::default()
        };
        assert!(saisie_demande(&s).is_ok());
        s.au = String::new();
        assert!(saisie_demande(&s).is_err());
    }

    #[test]
    fn qr_trace_avec_zone_de_silence() {
        let qr = vec!["10".to_string(), "01".to_string()];
        assert_eq!(taille_vue(&qr), 10);
        assert_eq!(chemin_qr(&qr), "M4 4h1v1h-1zM5 5h1v1h-1z");
    }
}
