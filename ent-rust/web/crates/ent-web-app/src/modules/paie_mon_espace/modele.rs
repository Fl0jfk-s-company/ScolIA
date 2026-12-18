//! Logique d'écran pure de « Mon espace salarié » (socle 49, lot RH-W1) : libellés et phrases. Le serveur reste
//! l'autorité ; rien ici n'affiche de rémunération.

use chrono::NaiveDate;
use ent_types::paie_rh::{ContratDto, DossierDto, SoldeDto};

pub fn libelle_type_contrat(code: &str) -> &'static str {
    match code {
        "cdi" => "CDI",
        "cdd" => "CDD",
        "alternance" => "Alternance",
        "vacation" => "Vacation",
        _ => "Autre contrat",
    }
}

pub fn libelle_etat_contrat(code: &str) -> &'static str {
    match code {
        "prepare" => "À signer",
        "signe" => "Signé",
        "en_cours" => "En cours",
        "termine" => "Terminé",
        "annule" => "Annulé",
        _ => "État inconnu",
    }
}

pub fn libelle_piece(code: &str) -> String {
    match code {
        "piece_identite" => "Pièce d'identité".to_string(),
        "rib" => "RIB".to_string(),
        "carte_vitale" => "Attestation de carte Vitale".to_string(),
        "diplome" => "Diplôme".to_string(),
        "casier_judiciaire" | "bulletin_3" => "Extrait de casier judiciaire".to_string(),
        "visite_medicale" => "Attestation de visite d'embauche".to_string(),
        autre => {
            let t = autre.replace('_', " ");
            let mut c = t.chars();
            match c.next() {
                Some(p) => p.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        }
    }
}

/// Quotité en points de base (10 000 = temps plein) : « 100 % », « 80 % », « 82,5 % ».
pub fn phrase_quotite(bps: i32) -> String {
    let entier = bps / 100;
    let reste = (bps % 100).abs();
    if reste == 0 {
        format!("{entier} %")
    } else if reste % 10 == 0 {
        format!("{entier},{} %", reste / 10)
    } else {
        format!("{entier},{reste:02} %")
    }
}

pub fn phrase_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

/// « Du 01/09/2026 au 31/08/2027 » ou « Depuis le 01/09/2026 » (durée indéterminée).
pub fn phrase_periode(c: &ContratDto) -> String {
    match c.au {
        Some(au) if c.terme_imprecis => format!(
            "Depuis le {}, terme imprécis (au plus tôt le {})",
            phrase_date(c.du),
            phrase_date(au)
        ),
        Some(au) => format!("Du {} au {}", phrase_date(c.du), phrase_date(au)),
        None => format!("Depuis le {}", phrase_date(c.du)),
    }
}

/// Durée hebdomadaire en minutes : « 35 h », « 17 h 30 ».
pub fn phrase_duree(minutes: i32) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    if m == 0 {
        format!("{h} h")
    } else {
        format!("{h} h {m:02}")
    }
}

/// Solde en millièmes d'unité : « 12,5 jours », « 1 jour », « 38,25 heures ».
pub fn phrase_solde(s: &SoldeDto) -> String {
    let neg = s.solde_milli < 0;
    let abs = s.solde_milli.abs();
    let entier = abs / 1000;
    let mut dec = format!("{:03}", abs % 1000);
    while dec.ends_with('0') {
        dec.pop();
    }
    let nombre = if dec.is_empty() {
        entier.to_string()
    } else {
        format!("{entier},{dec}")
    };
    let pluriel = abs > 1000;
    let unite = match (s.unite.as_str(), pluriel) {
        ("jours", false) => "jour",
        ("jours", true) => "jours",
        ("heures", false) => "heure",
        ("heures", true) => "heures",
        (autre, _) => autre,
    };
    format!("{}{nombre} {unite}", if neg { "−" } else { "" })
}

/// Résumé d'un dossier : « Dossier complet » ou ce qui manque.
pub fn resume_dossier(d: &DossierDto) -> String {
    if d.complet {
        return "Dossier complet.".to_string();
    }
    let mut parts = Vec::new();
    if !d.manquantes.is_empty() {
        parts.push(format!(
            "à fournir : {}",
            d.manquantes
                .iter()
                .map(|p| libelle_piece(p))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if !d.expirees.is_empty() {
        parts.push(format!(
            "à renouveler : {}",
            d.expirees
                .iter()
                .map(|p| libelle_piece(p))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let t = parts.join(" ; ");
    let mut c = t.chars();
    match c.next() {
        Some(p) => p.to_uppercase().collect::<String>() + c.as_str() + ".",
        None => "Dossier incomplet.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn solde(milli: i64, unite: &str) -> SoldeDto {
        SoldeDto {
            code: "cp".into(),
            libelle: "Congés payés".into(),
            unite: unite.into(),
            solde_milli: milli,
        }
    }

    #[test]
    fn quotite_en_pourcentage() {
        assert_eq!(phrase_quotite(10_000), "100 %");
        assert_eq!(phrase_quotite(8_000), "80 %");
        assert_eq!(phrase_quotite(8_250), "82,5 %");
        assert_eq!(phrase_quotite(5_005), "50,05 %");
    }

    #[test]
    fn duree_hebdomadaire() {
        assert_eq!(phrase_duree(2100), "35 h");
        assert_eq!(phrase_duree(1050), "17 h 30");
        assert_eq!(phrase_duree(1005), "16 h 45");
    }

    #[test]
    fn soldes_en_jours_et_heures() {
        assert_eq!(phrase_solde(&solde(12_500, "jours")), "12,5 jours");
        assert_eq!(phrase_solde(&solde(1_000, "jours")), "1 jour");
        assert_eq!(phrase_solde(&solde(0, "jours")), "0 jour");
        assert_eq!(phrase_solde(&solde(38_250, "heures")), "38,25 heures");
        assert_eq!(phrase_solde(&solde(-500, "jours")), "−0,5 jour");
    }

    #[test]
    fn dossier_complet_ou_a_completer() {
        let mut d = DossierDto {
            salarie_id: Uuid::nil(),
            type_contrat: "cdi".into(),
            pieces: vec![],
            manquantes: vec!["rib".into(), "piece_identite".into()],
            expirees: vec!["diplome".into()],
            complet: false,
        };
        assert_eq!(
            resume_dossier(&d),
            "À fournir : RIB, Pièce d'identité ; à renouveler : Diplôme."
        );
        d.manquantes.clear();
        d.expirees.clear();
        d.complet = true;
        assert_eq!(resume_dossier(&d), "Dossier complet.");
    }

    #[test]
    fn libelles_connus_et_inconnus() {
        assert_eq!(libelle_type_contrat("cdd"), "CDD");
        assert_eq!(libelle_type_contrat("x"), "Autre contrat");
        assert_eq!(libelle_etat_contrat("signe"), "Signé");
        assert_eq!(libelle_piece("attestation_x"), "Attestation x");
    }
}
