//! Logique d'écran pure du lot V5 (résultats et enseignements venus d'ailleurs), testée en natif. Aucune règle métier :
//! le serveur reste l'autorité ; on ne refuse ici que ce qu'il refuserait de toute évidence.

use chrono::NaiveDate;
use ent_types::evaluations::PeriodeNotesDto;
use ent_types::evaluations_v5::{
    CompterExterneBody, DeclarerEnseignementExterneBody, DeclarerResultatExterneBody,
    EnseignementExterneDto, MoyenneExterneDto, ResultatExterneDto, SaisirMoyenneExterneBody,
    ORGANISMES_EXTERNES, ORIGINES_EXTERNES,
};
use ent_types::structure_cours::CoursDto;
use ent_web_api::MatiereCatalogue;
use ent_web_ui::TonEtat;
use uuid::Uuid;

use crate::modules::evaluations_bareme::modele::milliemes;

const MOTIF_MIN: usize = 3;
const MOTIF_MAX: usize = 500;

pub struct SaisieResultat {
    pub matiere: String,
    pub origine: String,
    pub libelle: String,
    pub date: String,
    pub note: String,
    pub bareme: String,
    pub coef: String,
}

pub struct SaisieMoyenne {
    pub periode: String,
    pub statut: String,
    pub note: String,
    pub bareme: String,
    pub appreciation: String,
    pub motif: String,
}

pub struct SaisieEnseignement {
    pub matiere: String,
    pub organisme: String,
    pub libelle: String,
    pub du: String,
    pub au: String,
    pub referent: String,
    pub compte: bool,
}

fn facultatif(t: &str) -> Option<String> {
    Some(t.trim().to_string()).filter(|s| !s.is_empty())
}

fn date(t: &str, quoi: &str) -> Result<NaiveDate, String> {
    NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").map_err(|_| format!("Indiquez {quoi}."))
}

fn matiere(t: &str) -> Result<Uuid, String> {
    Uuid::parse_str(t).map_err(|_| "Choisissez la matière.".to_string())
}

fn note_sur(note: &str, bareme: &str) -> Result<(i64, i64), String> {
    let v = milliemes(note)?;
    let b = milliemes(bareme)?;
    if b == 0 {
        return Err("Le barème doit être supérieur à zéro.".to_string());
    }
    if v > b {
        return Err("La note ne peut pas dépasser le barème.".to_string());
    }
    Ok((v, b))
}

pub fn motif_valide(t: &str) -> Result<String, String> {
    let m = t.trim();
    let n = m.chars().count();
    if !(MOTIF_MIN..=MOTIF_MAX).contains(&n) {
        return Err(format!(
            "Le motif doit compter de {MOTIF_MIN} à {MOTIF_MAX} caractères."
        ));
    }
    Ok(m.to_string())
}

pub fn corps_resultat(
    eleve: Uuid,
    s: &SaisieResultat,
) -> Result<DeclarerResultatExterneBody, String> {
    let matiere_id = matiere(&s.matiere)?;
    let jour = date(&s.date, "la date de l'évaluation")?;
    let (valeur_m, bareme_m) = note_sur(&s.note, &s.bareme)?;
    let coef_m = milliemes(&s.coef)?;
    Ok(DeclarerResultatExterneBody {
        eleve_id: eleve,
        matiere_id,
        origine: s.origine.clone(),
        libelle: facultatif(&s.libelle),
        date_resultat: Some(jour),
        periode_id: None,
        valeur_m,
        bareme_m,
        coef_m: Some(coef_m),
        document_id: None,
    })
}

pub fn corps_compter(cours: &str, motif: &str) -> Result<CompterExterneBody, String> {
    let cours_id = Uuid::parse_str(cours).map_err(|_| "Choisissez le cours.".to_string())?;
    Ok(CompterExterneBody {
        cours_id,
        motif: motif_valide(motif)?,
    })
}

pub fn corps_moyenne(s: &SaisieMoyenne) -> Result<SaisirMoyenneExterneBody, String> {
    let periode_id =
        Uuid::parse_str(&s.periode).map_err(|_| "Choisissez la période.".to_string())?;
    let (valeur_m, bareme_m) = if s.statut == "moyenne" {
        let (v, b) = note_sur(&s.note, &s.bareme)?;
        (Some(v), Some(b))
    } else {
        (None, None)
    };
    let motif = match facultatif(&s.motif) {
        Some(m) => Some(motif_valide(&m)?),
        None => None,
    };
    Ok(SaisirMoyenneExterneBody {
        periode_id,
        statut: s.statut.clone(),
        valeur_m,
        bareme_m,
        appreciation_transcrite: facultatif(&s.appreciation),
        document_id: None,
        motif,
    })
}

pub fn corps_enseignement(
    eleve: Uuid,
    s: &SaisieEnseignement,
) -> Result<DeclarerEnseignementExterneBody, String> {
    let matiere_id = matiere(&s.matiere)?;
    let du = date(&s.du, "la date de début")?;
    let au = match facultatif(&s.au) {
        Some(t) => Some(date(&t, "une date de fin valide")?),
        None => None,
    };
    if au.is_some_and(|a| a < du) {
        return Err("La date de fin précède la date de début.".to_string());
    }
    Ok(DeclarerEnseignementExterneBody {
        eleve_id: eleve,
        matiere_id,
        organisme: s.organisme.clone(),
        organisme_libelle: facultatif(&s.libelle),
        du,
        au,
        referent: facultatif(&s.referent),
        compte_moyenne_generale: s.compte,
    })
}

pub fn libelle_origine(o: &str) -> &'static str {
    match o {
        "etablissement" => "Autre établissement",
        "cned" => "CNED",
        "etranger" => "Étranger",
        "reprise" => "Reprise de données",
        "conservatoire" => "Conservatoire",
        _ => "Autre",
    }
}

pub fn options_origines() -> Vec<(String, String)> {
    ORIGINES_EXTERNES
        .iter()
        .map(|o| (o.to_string(), libelle_origine(o).to_string()))
        .collect()
}

pub fn options_organismes() -> Vec<(String, String)> {
    ORGANISMES_EXTERNES
        .iter()
        .map(|o| (o.to_string(), libelle_origine(o).to_string()))
        .collect()
}

pub fn options_statuts() -> Vec<(String, String)> {
    [
        ("moyenne", "Moyenne rendue"),
        ("en_attente", "En attente de l'organisme"),
        ("dispense", "Dispensé"),
        ("appreciation", "Appréciation seule, sans moyenne"),
    ]
    .iter()
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .collect()
}

pub fn options_matieres(m: &[MatiereCatalogue]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir une matière…".to_string()))
        .chain(m.iter().map(|x| (x.id.to_string(), x.libelle.clone())))
        .collect()
}

/// Les cours de la matière du résultat (tous si aucun ne porte cette matière).
pub fn options_cours(cours: &[CoursDto], matiere: Uuid) -> Vec<(String, String)> {
    let mut meme: Vec<&CoursDto> = cours
        .iter()
        .filter(|c| c.matiere_id == Some(matiere))
        .collect();
    if meme.is_empty() {
        meme = cours.iter().collect();
    }
    std::iter::once((String::new(), "Choisir un cours…".to_string()))
        .chain(meme.into_iter().map(|c| {
            (
                c.id.to_string(),
                format!("{} · {}", c.libelle, c.cible_code),
            )
        }))
        .collect()
}

/// Les moyennes externes se rangent dans la période de l'ANNÉE (`ent_periode`).
pub fn options_periodes(p: &[PeriodeNotesDto]) -> Vec<(String, String)> {
    std::iter::once((String::new(), "Choisir une période…".to_string()))
        .chain(
            p.iter()
                .filter_map(|x| Some((x.periode_annee_id?.to_string(), x.libelle.clone()))),
        )
        .collect()
}

pub fn nom_periode(p: &[PeriodeNotesDto], periode: Uuid) -> String {
    p.iter()
        .find(|x| x.periode_annee_id == Some(periode))
        .map(|x| x.libelle.clone())
        .unwrap_or_else(|| "Autre période".to_string())
}

pub fn points(v: i64) -> String {
    let e = v / 1000;
    let d = (v % 1000).abs();
    if d == 0 {
        e.to_string()
    } else {
        format!("{e},{}", format!("{d:03}").trim_end_matches('0'))
    }
}

pub fn ligne_resultat(r: &ResultatExterneDto) -> String {
    let titre = r.libelle.clone().unwrap_or_else(|| "Résultat".to_string());
    let quand = r
        .date_resultat
        .map(|d| format!(", {}", d.format("%d/%m/%Y")))
        .unwrap_or_default();
    format!(
        "{} : {titre} ({}{quand}) — {}/{}, coefficient {}",
        r.matiere_libelle,
        libelle_origine(&r.origine),
        points(r.valeur_m),
        points(r.bareme_m),
        points(r.coef_m),
    )
}

pub fn etat_resultat(r: &ResultatExterneDto) -> (String, TonEtat) {
    if r.retiree {
        return ("Retiré".to_string(), TonEtat::Mal);
    }
    match (r.compte_dans_cours_id.is_some(), r.publiee) {
        (true, true) => ("Compté et publié".to_string(), TonEtat::Ok),
        (true, false) => ("Compté, non publié".to_string(), TonEtat::Info),
        (false, true) => ("Publié, non compté".to_string(), TonEtat::Info),
        (false, false) => ("Non compté, non publié".to_string(), TonEtat::Avertissement),
    }
}

pub fn titre_enseignement(e: &EnseignementExterneDto, matieres: &[MatiereCatalogue]) -> String {
    let matiere = matieres
        .iter()
        .find(|m| m.id == e.matiere_id)
        .map(|m| m.libelle.clone())
        .unwrap_or_else(|| "Matière".to_string());
    let organisme = e
        .organisme_libelle
        .clone()
        .unwrap_or_else(|| libelle_origine(&e.organisme).to_string());
    let fin =
        e.au.map(|a| format!(" au {}", a.format("%d/%m/%Y")))
            .unwrap_or_default();
    format!(
        "{matiere} — {organisme}, à partir du {}{fin}",
        e.du.format("%d/%m/%Y")
    )
}

pub fn ligne_moyenne(m: &MoyenneExterneDto, periode: &str) -> String {
    let valeur = match (m.statut.as_str(), m.valeur_m) {
        ("moyenne", Some(v)) => format!("{}/{}", points(v), points(m.bareme_m)),
        ("en_attente", _) => "en attente de l'organisme".to_string(),
        ("dispense", _) => "dispensé".to_string(),
        ("appreciation", _) => "appréciation seule".to_string(),
        _ => "non renseignée".to_string(),
    };
    format!("{periode} : {valeur}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saisie() -> SaisieResultat {
        SaisieResultat {
            matiere: Uuid::from_u128(1).to_string(),
            origine: "cned".into(),
            libelle: " ".into(),
            date: "2026-11-04".into(),
            note: "12,5".into(),
            bareme: "20".into(),
            coef: "1".into(),
        }
    }

    #[test]
    fn un_resultat_est_prepare_en_milliemes_et_les_erreurs_sont_dites() {
        let b = corps_resultat(Uuid::from_u128(2), &saisie()).unwrap();
        assert_eq!(
            (b.valeur_m, b.bareme_m, b.coef_m),
            (12_500, 20_000, Some(1000))
        );
        assert_eq!(b.libelle, None);
        let mut trop = saisie();
        trop.note = "21".into();
        assert!(corps_resultat(Uuid::from_u128(2), &trop).is_err());
        let mut sans_date = saisie();
        sans_date.date = String::new();
        assert!(corps_resultat(Uuid::from_u128(2), &sans_date).is_err());
    }

    #[test]
    fn une_moyenne_en_attente_ne_porte_pas_de_valeur() {
        let s = SaisieMoyenne {
            periode: Uuid::from_u128(3).to_string(),
            statut: "en_attente".into(),
            note: String::new(),
            bareme: String::new(),
            appreciation: String::new(),
            motif: String::new(),
        };
        let b = corps_moyenne(&s).unwrap();
        assert_eq!((b.valeur_m, b.bareme_m, b.motif), (None, None, None));
    }

    #[test]
    fn le_motif_et_le_cours_sont_exiges_pour_compter() {
        assert!(corps_compter("", "motif correct").is_err());
        assert!(corps_compter(&Uuid::from_u128(4).to_string(), "a").is_err());
        assert!(corps_compter(&Uuid::from_u128(4).to_string(), "relevé reçu").is_ok());
    }

    #[test]
    fn les_points_sont_ecrits_a_la_francaise() {
        assert_eq!(points(12_500), "12,5");
        assert_eq!(points(20_000), "20");
        assert_eq!(points(1_250), "1,25");
    }
}
