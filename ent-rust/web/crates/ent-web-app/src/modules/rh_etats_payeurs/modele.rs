//! Logique d'écran pure des états vers les payeurs externes (socle 49, RH24) : libellés, gestes permis, phrases. Le serveur
//! reste l'autorité (droits, états, contrôle avant arrêté) ; l'écran ne propose que les gestes que l'état permet. Aucune
//! donnée médicale : les natures de ligne sont une liste fermée non médicale.

use chrono::NaiveDate;
use ent_types::paie_rh::{ControleEtatDto, EtatPayeurDto, EtatPayeurLigneDto};
use ent_web_ui::TonEtat;

use crate::noyau::phrases_rh::mois_en_lettres;

pub const NATURES_PAYEUR: [(&str, &str); 5] = [
    ("etat_rectorat", "État (rectorat)"),
    ("etat_dsden", "État (DSDEN)"),
    ("eple_mutualisateur", "EPLE mutualisateur"),
    ("dgfip_paye_a_facon", "DGFiP (paye à façon)"),
    ("collectivite", "Collectivité"),
];

pub const FORMATS: [(&str, &str); 3] = [
    ("fichier", "Fichier à déposer"),
    ("pdf_signe", "PDF signé"),
    ("demarche_en_ligne", "Démarche en ligne"),
];

pub fn libelle_nature_payeur(code: &str) -> String {
    NATURES_PAYEUR
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

pub fn libelle_format(code: &str) -> String {
    FORMATS
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| code.replace('_', " "))
}

pub fn libelle_etat(code: &str) -> &'static str {
    match code {
        "prepare" => "Préparé",
        "controle" => "Contrôlé",
        "arrete" => "Arrêté",
        "remis" => "Remis",
        "accuse" => "Accusé de réception reçu",
        _ => "État inconnu",
    }
}

pub fn ton_etat(code: &str, en_retard: bool) -> TonEtat {
    if en_retard {
        return TonEtat::Mal;
    }
    match code {
        "accuse" => TonEtat::Ok,
        "remis" => TonEtat::Info,
        "arrete" | "controle" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

pub fn libelle_nature_ligne(code: &str) -> &'static str {
    match code {
        "service_fait" => "Service fait",
        "absence" => "Absence",
        "conge_paye" => "Congé payé",
        "greve" => "Grève",
        "autorisation_absence" => "Autorisation d'absence",
        "formation" => "Formation",
        "hse" => "Heures supplémentaires effectives",
        "suppleance" => "Suppléance",
        _ => "Autre",
    }
}

/// Anomalie relevée par le contrôle, en toutes lettres (RHP-345).
pub fn libelle_anomalie(code: &str) -> &'static str {
    match code {
        "engagement_sans_regime" => "Un engagement n'a pas de régime confirmé",
        "contrat_echu" => "Un contrat est échu",
        "ligne_hors_mois" => "Une ligne sort du mois de l'état",
        "etat_vide" => "L'état ne contient aucune ligne",
        "ecart_mois_precedent" => "Écart important avec le mois précédent",
        _ => "Anomalie à examiner",
    }
}

pub fn phrase_controle(c: &[ControleEtatDto]) -> String {
    match c.len() {
        0 => "Contrôle : aucune anomalie.".to_string(),
        1 => "Contrôle : 1 anomalie.".to_string(),
        n => format!("Contrôle : {n} anomalies."),
    }
}

pub fn peut_controler(etat: &str) -> bool {
    matches!(etat, "prepare" | "controle")
}

/// On n'arrête qu'un état contrôlé ; le serveur refuse l'arrêté s'il reste une anomalie bloquante.
pub fn peut_arreter(etat: &str) -> bool {
    etat == "controle"
}

pub fn peut_remettre(etat: &str) -> bool {
    etat == "arrete"
}

pub fn peut_accuser(etat: &str) -> bool {
    etat == "remis"
}

/// Un état remis ou accusé ne se modifie plus : on ouvre un état rectificatif.
pub fn peut_rectifier(etat: &str) -> bool {
    matches!(etat, "remis" | "accuse")
}

pub fn titre_etat(e: &EtatPayeurDto, libelle_payeur: &str) -> String {
    let rect = if e.rang > 0 {
        format!(" — rectificatif n° {}", e.rang)
    } else {
        String::new()
    };
    format!("{libelle_payeur} — {}{rect}", mois_en_lettres(e.mois))
}

pub fn phrase_lignes(n: usize) -> String {
    match n {
        0 => "Aucune ligne".to_string(),
        1 => "1 ligne".to_string(),
        n => format!("{n} lignes"),
    }
}

/// Une ligne d'état de service, lisible : « Absence du 03/12/2026 au 05/12/2026 ».
pub fn phrase_ligne(l: &EtatPayeurLigneDto) -> String {
    let mut s = format!(
        "{} du {} au {}",
        libelle_nature_ligne(&l.nature_code),
        l.du.format("%d/%m/%Y"),
        l.au.format("%d/%m/%Y")
    );
    if let Some(h) = l.heures_centiemes {
        s.push_str(&format!(" · {},{:02} h", h / 100, h % 100));
    }
    if let Some(q) = l.quantite {
        s.push_str(&format!(" · quantité {q}"));
    }
    s
}

/// Contrôle de la saisie d'un payeur : intitulé non vide, jour limite de 1 à 28.
pub fn jour_limite(saisie: &str) -> Option<i16> {
    saisie
        .trim()
        .parse::<i16>()
        .ok()
        .filter(|j| (1..=28).contains(j))
}

pub fn intitule_valide(s: &str) -> bool {
    let n = s.trim().chars().count();
    (1..=120).contains(&n)
}

/// Un objet de contestation : 3 à 300 caractères (comme la base).
pub fn objet_valide(s: &str) -> bool {
    (3..=300).contains(&s.trim().chars().count())
}

/// Phrase de remise, avec la date limite du mois (jour limite du payeur).
pub fn phrase_limite(mois: NaiveDate, jour: i16) -> String {
    format!("À remettre avant le {jour:02}/{}", mois.format("%m/%Y"))
}

pub const NATURES_LIGNE: [&str; 8] = [
    "service_fait",
    "absence",
    "conge_paye",
    "greve",
    "autorisation_absence",
    "formation",
    "hse",
    "suppleance",
];

/// Ligne à ajouter : (engagement, nature, du, au, heures en centièmes). Les dates restent dans le mois de l'état.
pub fn composer_ligne(
    engagement: &str,
    nature: &str,
    du: &str,
    au: &str,
    heures: &str,
    mois: NaiveDate,
) -> Result<(uuid::Uuid, String, NaiveDate, NaiveDate, Option<i64>), String> {
    let e = uuid::Uuid::parse_str(engagement.trim())
        .map_err(|_| "Choisissez l'engagement.".to_string())?;
    if !NATURES_LIGNE.contains(&nature.trim()) {
        return Err("Nature : à choisir dans la liste.".to_string());
    }
    let d = NaiveDate::parse_from_str(du.trim(), "%Y-%m-%d")
        .map_err(|_| "Du : date à renseigner.".to_string())?;
    let f = NaiveDate::parse_from_str(au.trim(), "%Y-%m-%d")
        .map_err(|_| "Au : date à renseigner.".to_string())?;
    if f < d {
        return Err("La fin ne peut pas précéder le début.".to_string());
    }
    let fin_mois = crate::noyau::phrases_rh::mois_suivant(mois)
        .pred_opt()
        .unwrap_or(mois);
    if d < mois || f > fin_mois {
        return Err("La ligne doit rester dans le mois de l'état.".to_string());
    }
    let h = if heures.trim().is_empty() {
        None
    } else {
        let v: f64 = heures
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| "Heures : un nombre.".to_string())?;
        let c = (v * 100.0).round();
        if !(0.0..=74_400.0).contains(&c) {
            return Err("Heures : entre 0 et 744.".to_string());
        }
        Some(c as i64)
    };
    Ok((e, nature.trim().to_string(), d, f, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn gestes_permis_par_etat() {
        assert!(
            peut_controler("prepare") && peut_controler("controle") && !peut_controler("arrete")
        );
        assert!(peut_arreter("controle") && !peut_arreter("prepare") && !peut_arreter("remis"));
        assert!(peut_remettre("arrete") && !peut_remettre("controle"));
        assert!(peut_accuser("remis") && !peut_accuser("accuse"));
        assert!(peut_rectifier("remis") && peut_rectifier("accuse") && !peut_rectifier("arrete"));
    }

    #[test]
    fn libelles_et_tons() {
        assert_eq!(libelle_etat("accuse"), "Accusé de réception reçu");
        assert_eq!(libelle_etat("zzz"), "État inconnu");
        assert_eq!(ton_etat("remis", true), TonEtat::Mal);
        assert_eq!(ton_etat("accuse", false), TonEtat::Ok);
        assert_eq!(libelle_nature_payeur("etat_dsden"), "État (DSDEN)");
        assert_eq!(libelle_nature_payeur("nouveau_type"), "nouveau type");
        assert_eq!(libelle_nature_ligne("greve"), "Grève");
    }

    #[test]
    fn controle() {
        assert_eq!(phrase_controle(&[]), "Contrôle : aucune anomalie.");
        let a = ControleEtatDto {
            code: "etat_vide".into(),
            engagement_id: None,
        };
        assert_eq!(
            phrase_controle(std::slice::from_ref(&a)),
            "Contrôle : 1 anomalie."
        );
        assert_eq!(phrase_controle(&[a.clone(), a]), "Contrôle : 2 anomalies.");
        assert_eq!(libelle_anomalie("contrat_echu"), "Un contrat est échu");
    }

    #[test]
    fn saisies() {
        assert_eq!(jour_limite(" 5 "), Some(5));
        assert_eq!(jour_limite("29"), None);
        assert_eq!(jour_limite("0"), None);
        assert_eq!(jour_limite("x"), None);
        assert!(intitule_valide("Rectorat de Rouen") && !intitule_valide("   "));
        assert!(objet_valide("Il manque un jour") && !objet_valide("ab"));
        assert_eq!(
            phrase_limite(d(2026, 12, 1), 5),
            "À remettre avant le 05/12/2026"
        );
    }

    #[test]
    fn titres_et_lignes() {
        let e = EtatPayeurDto {
            id: Uuid::nil(),
            payeur_id: Uuid::nil(),
            mois: d(2026, 12, 1),
            rang: 2,
            rectifie_id: None,
            etat: "prepare".into(),
            empreinte: None,
            remis_le: None,
            accuse_le: None,
            en_retard: false,
            lignes: vec![],
        };
        assert_eq!(
            titre_etat(&e, "Rectorat"),
            "Rectorat — décembre 2026 — rectificatif n° 2"
        );
        assert_eq!(phrase_lignes(0), "Aucune ligne");
        assert_eq!(phrase_lignes(2), "2 lignes");
        let l = EtatPayeurLigneDto {
            id: Uuid::nil(),
            engagement_id: Uuid::nil(),
            nature_code: "absence".into(),
            du: d(2026, 12, 3),
            au: d(2026, 12, 5),
            heures_centiemes: Some(750),
            quantite: None,
            origine: "saisie".into(),
        };
        assert_eq!(
            phrase_ligne(&l),
            "Absence du 03/12/2026 au 05/12/2026 · 7,50 h"
        );
    }
    #[test]
    fn composition_d_une_ligne() {
        let e = uuid::Uuid::from_u128(5).to_string();
        let mois = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let ok = composer_ligne(&e, "absence", "2026-03-02", "2026-03-04", "7,5", mois).unwrap();
        assert_eq!((ok.1.as_str(), ok.4), ("absence", Some(750)));
        assert!(
            composer_ligne(&e, "absence", "2026-03-02", "2026-03-04", "", mois)
                .unwrap()
                .4
                .is_none()
        );
        assert!(composer_ligne("", "absence", "2026-03-02", "2026-03-04", "", mois).is_err());
        assert!(composer_ligne(&e, "zz", "2026-03-02", "2026-03-04", "", mois).is_err());
        assert!(composer_ligne(&e, "absence", "2026-03-05", "2026-03-04", "", mois).is_err());
        assert!(composer_ligne(&e, "absence", "2026-02-28", "2026-03-04", "", mois).is_err());
        assert!(composer_ligne(&e, "absence", "2026-03-30", "2026-04-01", "", mois).is_err());
        assert!(composer_ligne(&e, "absence", "2026-03-02", "2026-03-04", "800", mois).is_err());
        assert!(composer_ligne(&e, "absence", "2026-03-02", "2026-03-04", "x", mois).is_err());
    }
}
