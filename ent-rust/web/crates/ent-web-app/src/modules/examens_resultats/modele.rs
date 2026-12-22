//! Logique pure des écrans « résultats officiels » (socle 38, EX13) : libellés, lecture d'un lot collé depuis un tableur,
//! contrôles avant envoi. Sans Leptos ni réseau ; le serveur reste l'autorité (date nationale de publication, versions).

use chrono::NaiveDate;
use ent_web_api::{LigneResultatDto, LotResultatsDto};
use ent_web_ui::TonEtat;

pub fn libelle_decision(d: &str) -> &'static str {
    match d {
        "admis" => "Admis",
        "ajourne" => "Ajourné",
        "second_groupe" => "Second groupe",
        "admis_apres_second_groupe" => "Admis après le second groupe",
        "absent" => "Absent",
        _ => "Décision inconnue",
    }
}

pub fn ton_decision(d: &str) -> TonEtat {
    match d {
        "admis" | "admis_apres_second_groupe" => TonEtat::Ok,
        "second_groupe" => TonEtat::Info,
        "ajourne" | "absent" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_mention(m: &str) -> &'static str {
    match m {
        "assez_bien" => "Mention assez bien",
        "bien" => "Mention bien",
        "tres_bien" => "Mention très bien",
        "felicitations" => "Félicitations du jury",
        _ => "Mention inconnue",
    }
}

pub fn libelle_mode(m: &str) -> &'static str {
    match m {
        "main_propre" => "En main propre",
        "ceremonie" => "À la cérémonie",
        "courrier" => "Par courrier",
        "mandataire" => "Par mandataire",
        _ => "Mode inconnu",
    }
}

pub fn options_mode() -> Vec<(String, String)> {
    ["main_propre", "ceremonie", "courrier", "mandataire"]
        .iter()
        .map(|m| ((*m).to_string(), libelle_mode(m).to_string()))
        .collect()
}

/// « 14,5 » ou « 14.5 » → 14.5, entre 0 et 20 ; vide → rien.
pub fn lire_moyenne(s: &str) -> Result<Option<f64>, String> {
    let s = s.trim();
    if s.is_empty() {
        return Ok(None);
    }
    s.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|m| m.is_finite() && (0.0..=20.0).contains(m))
        .map(|m| Some((m * 100.0).round() / 100.0))
        .ok_or_else(|| format!("moyenne « {s} » : un nombre entre 0 et 20"))
}

/// Une ligne par élève : `INE ; décision ; mention ; moyenne` (mention et moyenne facultatives). Le serveur contrôle encore
/// l'INE, la décision et la mention, et rend les lignes refusées avec leur motif.
pub fn lire_lignes(texte: &str) -> Result<Vec<LigneResultatDto>, String> {
    let mut v = Vec::new();
    for (i, ligne) in texte
        .lines()
        .map(str::trim)
        .enumerate()
        .filter(|(_, l)| !l.is_empty())
    {
        let c: Vec<&str> = ligne.split(';').map(str::trim).collect();
        if c.len() < 2 || c.len() > 4 || c[0].is_empty() || c[1].is_empty() {
            return Err(format!(
                "Ligne {} : écrivez « INE ; décision ; mention ; moyenne ».",
                i + 1
            ));
        }
        let moyenne = lire_moyenne(c.get(3).copied().unwrap_or(""))
            .map_err(|m| format!("Ligne {} : {m}", i + 1))?;
        v.push(LigneResultatDto {
            ine: Some(c[0].to_string()),
            eleve_id: None,
            decision: c[1].to_string(),
            mention: c.get(2).filter(|m| !m.is_empty()).map(|m| (*m).to_string()),
            moyenne,
        });
    }
    if v.is_empty() {
        return Err("Collez au moins une ligne de résultats.".into());
    }
    if v.len() > 1000 {
        return Err("Un lot compte 1000 lignes au plus.".into());
    }
    Ok(v)
}

pub fn valider_lot(
    examen: &str,
    session: &str,
    date: &str,
    texte: &str,
) -> Result<LotResultatsDto, String> {
    let examen = valider_examen(examen)?;
    let session = valider_session(session)?;
    let date_resultat = NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d")
        .map_err(|_| "Saisissez la date officielle des résultats.".to_string())?;
    Ok(LotResultatsDto {
        examen_code: examen,
        session_libelle: session,
        date_resultat,
        tableur: true,
        lignes: lire_lignes(texte)?,
    })
}

pub fn valider_examen(s: &str) -> Result<String, String> {
    let s = s.trim();
    let ok = (2..=40).contains(&s.len())
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok {
        Ok(s.to_string())
    } else {
        Err("Examen : code en minuscules sans accent (ex. dnb, bac_general).".into())
    }
}

pub fn valider_session(s: &str) -> Result<String, String> {
    let s = s.trim();
    if s.is_empty() || s.chars().count() > 60 {
        Err("Session : 1 à 60 caractères (ex. Session 2027).".into())
    } else {
        Ok(s.to_string())
    }
}

/// Ce que l'utilisateur confirme avant une publication, qui ne se défait pas.
pub fn message_publication(examen: &str, session: &str, nombre: usize) -> String {
    format!("Examen « {examen} », session « {session} » : {nombre} résultat(s) seront visibles des élèves et des responsables des élèves mineurs. La publication est définitive et les résultats publiés ne se corrigent plus, sauf le second groupe.")
}

pub fn valider_remise(mode: &str, tiers: &str) -> Result<(String, Option<String>), String> {
    if !options_mode().iter().any(|(m, _)| m == mode) {
        return Err("Choisissez le mode de remise.".into());
    }
    let t = tiers.trim();
    if mode != "mandataire" && !t.is_empty() {
        return Err("Un nom de tiers ne se saisit que pour une remise par mandataire.".into());
    }
    if mode == "mandataire" && t.is_empty() {
        return Err("Un mandataire se nomme : qui retire le diplôme ?".into());
    }
    if t.chars().count() > 120 {
        return Err("Le nom fait 120 caractères au plus.".into());
    }
    Ok((mode.to_string(), (!t.is_empty()).then(|| t.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lecture_d_un_lot_colle() {
        let l = lire_lignes("1234567890A;admis;bien;15,5\n\n9876543210B;ajourne\n").unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].moyenne, Some(15.5));
        assert_eq!(l[0].mention.as_deref(), Some("bien"));
        assert!(l[1].mention.is_none() && l[1].moyenne.is_none());
        assert!(lire_lignes("").is_err());
        assert!(lire_lignes("seul").is_err());
        assert!(lire_lignes("a;admis;;21").is_err());
        assert!(lire_lignes("a;admis;;x").is_err());
    }

    #[test]
    fn un_lot_demande_examen_session_et_date() {
        assert!(valider_lot("DNB", "S", "2027-07-01", "a;admis").is_err());
        assert!(valider_lot("dnb", " ", "2027-07-01", "a;admis").is_err());
        assert!(valider_lot("dnb", "S", "", "a;admis").is_err());
        let ok = valider_lot("dnb", "Session 2027", "2027-07-01", "a;admis").unwrap();
        assert!(ok.tableur && ok.lignes.len() == 1);
    }

    #[test]
    fn la_remise_par_mandataire_nomme_le_tiers() {
        assert!(valider_remise("mandataire", " ").is_err());
        assert!(valider_remise("mandataire", "M. Durand").is_ok());
        assert!(valider_remise("autre", "").is_err());
        assert!(valider_remise("courrier", "M. Durand").is_err());
        assert_eq!(valider_remise("courrier", "").unwrap().1, None);
    }

    #[test]
    fn la_confirmation_nomme_l_examen_la_session_et_le_nombre() {
        let m = message_publication("dnb", "Session 2027", 42);
        assert!(m.contains("« dnb »") && m.contains("« Session 2027 »") && m.contains("42"));
        assert!(m.contains("définitive"));
    }

    #[test]
    fn libelles() {
        assert_eq!(libelle_decision("second_groupe"), "Second groupe");
        assert_eq!(libelle_mode("ceremonie"), "À la cérémonie");
    }
}
