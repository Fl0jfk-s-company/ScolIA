//! Logique d'écran pure des entretiens professionnels (socle 49, RH8) : libellés et phrases. Le serveur reste l'autorité.

use chrono::NaiveDate;
use ent_types::paie_rh::FormationDto;
use ent_web_ui::TonEtat;

pub fn libelle_type(code: &str) -> &'static str {
    match code {
        "parcours" => "Entretien de parcours professionnel",
        "bilan_8_ans" => "Bilan à huit ans",
        "retour_absence" => "Entretien de retour d'absence",
        "annuel" => "Entretien annuel",
        _ => "Entretien",
    }
}

pub fn ton(en_retard: bool) -> TonEtat {
    if en_retard {
        TonEtat::Mal
    } else {
        TonEtat::Neutre
    }
}

pub fn phrase_echeance(le: NaiveDate, en_retard: bool) -> String {
    let d = le.format("%d/%m/%Y");
    if en_retard {
        format!("À tenir depuis le {d}")
    } else {
        format!("À tenir avant le {d}")
    }
}

pub fn libelle_salarie(matricule: &str, nom: Option<&str>) -> String {
    match nom {
        Some(n) => format!("{n} ({matricule})"),
        None => format!("Matricule {matricule}"),
    }
}

pub fn phrase_date(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

pub fn libelle_etat_entretien(code: &str) -> &'static str {
    match code {
        "planifie" => "Planifié",
        "tenu" => "Tenu, à signer",
        "clos" => "Signé des deux parties",
        _ => "Annulé",
    }
}

pub fn libelle_etat_formation(code: &str) -> &'static str {
    match code {
        "demandee" => "Demandée",
        "acceptee" => "Acceptée",
        "refusee" => "Refusée",
        "inscrite" => "Inscrite",
        "realisee" => "Réalisée",
        _ => "Annulée",
    }
}

pub fn libelle_opco(code: &str) -> &'static str {
    match code {
        "a_demander" => "OPCO : à demander",
        "demandee" => "OPCO : demandée",
        "accordee" => "OPCO : accordée",
        "refusee" => "OPCO : refusée",
        _ => "OPCO : sans",
    }
}

pub fn lire_date(t: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| format!("Choisissez {quoi}."))
}

/// Coût en euros (« 250 » ou « 250,50 ») vers des centimes ; vide = 0.
pub fn lire_cout(t: &str) -> Result<i64, String> {
    let t = t.trim().replace(' ', "").replace(',', ".");
    if t.is_empty() {
        return Ok(0);
    }
    let invalide = || "Coût invalide (exemple : 250,50).".to_string();
    let (e, c) = t.split_once('.').unwrap_or((t.as_str(), ""));
    if e.is_empty()
        || e.len() > 7
        || c.len() > 2
        || !e.chars().chain(c.chars()).all(|x| x.is_ascii_digit())
    {
        return Err(invalide());
    }
    let e: i64 = e.parse().map_err(|_| invalide())?;
    let c: i64 = format!("{c:0<2}").parse().map_err(|_| invalide())?;
    Ok(e * 100 + c)
}

pub fn phrase_euros(centimes: i64) -> String {
    format!("{},{:02} €", centimes / 100, centimes % 100)
}

/// Une session de formation : les inscrits au même intitulé, aux mêmes dates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub intitule: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub inscrits: Vec<uuid::Uuid>,
}

pub fn sessions(demandes: &[FormationDto]) -> Vec<Session> {
    let mut v: Vec<Session> = Vec::new();
    for f in demandes
        .iter()
        .filter(|f| f.etat == "inscrite" || f.etat == "realisee")
    {
        let (Some(du), Some(au)) = (f.inscrit_du, f.inscrit_au) else {
            continue;
        };
        match v
            .iter_mut()
            .find(|s| s.intitule == f.intitule && s.du == du && s.au == au)
        {
            Some(s) => s.inscrits.push(f.salarie_id),
            None => v.push(Session {
                intitule: f.intitule.clone(),
                du,
                au,
                inscrits: vec![f.salarie_id],
            }),
        }
    }
    v.sort_by(|a, b| (a.du, &a.intitule).cmp(&(b.du, &b.intitule)));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phrases_et_tons() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        assert_eq!(phrase_echeance(d, true), "À tenir depuis le 01/12/2026");
        assert_eq!(phrase_echeance(d, false), "À tenir avant le 01/12/2026");
        assert_eq!(ton(true), TonEtat::Mal);
        assert_eq!(ton(false), TonEtat::Neutre);
        assert_eq!(libelle_type("bilan_8_ans"), "Bilan à huit ans");
        assert_eq!(libelle_type("x"), "Entretien");
    }

    fn demande(etat: &str, salarie: u128) -> FormationDto {
        let du = NaiveDate::from_ymd_opt(2027, 1, 11);
        FormationDto {
            id: uuid::Uuid::from_u128(salarie),
            salarie_id: uuid::Uuid::from_u128(salarie),
            origine: "salarie".into(),
            intitule: "SST".into(),
            organisme: None,
            heures: 14,
            cout_centimes: 0,
            annee_plan: 2027,
            etat: etat.into(),
            motif_refus: None,
            inscrit_du: du,
            inscrit_au: du,
            attestation_le: None,
            opco_etat: "sans".into(),
        }
    }

    #[test]
    fn sessions_regroupees_et_couts() {
        let s = sessions(&[
            demande("inscrite", 1),
            demande("realisee", 2),
            demande("acceptee", 3),
        ]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].inscrits.len(), 2);
        assert_eq!(lire_cout("250,5"), Ok(25_050));
        assert_eq!(lire_cout(""), Ok(0));
        assert!(lire_cout("-3").is_err());
        assert_eq!(phrase_euros(25_050), "250,50 €");
    }
}
