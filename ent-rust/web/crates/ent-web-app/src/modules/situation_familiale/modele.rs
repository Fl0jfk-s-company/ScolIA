//! Logique pure de la situation familiale : libellés, contrôles de saisie, lecture du rythme,
//! regroupement de l'aperçu de garde.

use chrono::NaiveDate;
use ent_types::dossier::{InterdictionBody, ResponsableDto};
use ent_types::dossier_foyers::{JourApercuDto, ResidenceBody, RythmeBody};
use ent_types::dossier_liens_juridiques::DecisionAutoriteBody;
use uuid::Uuid;

pub const QUALITES: [(&str, &str); 10] = [
    (
        "titulaire_conjoint",
        "Titulaire de l'autorité parentale (exercice conjoint)",
    ),
    (
        "titulaire_exclusif",
        "Titulaire de l'autorité parentale (exercice exclusif)",
    ),
    ("sans_autorite", "Sans autorité parentale"),
    ("autorite_retiree", "Autorité parentale retirée"),
    ("tuteur", "Tuteur ou tutrice"),
    ("delegataire", "Délégataire de l'autorité parentale"),
    ("service_gardien", "Service gardien (aide à l'enfance)"),
    ("tiers_digne_confiance", "Tiers digne de confiance"),
    ("representant_majeur", "Représentant d'un élève majeur"),
    ("aucune", "Aucune qualité"),
];

/// Qualités pour lesquelles le serveur exige la référence d'une pièce.
const QUALITES_AVEC_PIECE: [&str; 6] = [
    "titulaire_exclusif",
    "autorite_retiree",
    "tuteur",
    "delegataire",
    "service_gardien",
    "tiers_digne_confiance",
];

pub const OBJETS: [(&str, &str); 4] = [
    ("remise", "Remise de l'élève"),
    ("communication", "Communication d'informations"),
    ("visite", "Visite dans l'établissement"),
    ("contact_eleve", "Contact avec l'élève"),
];

pub const FONDEMENTS_INTERDICTION: [(&str, &str); 5] = [
    ("decision_justice", "Décision de justice"),
    ("ordonnance_protection", "Ordonnance de protection"),
    ("decision_ase", "Décision de l'aide à l'enfance"),
    ("demande_titulaire", "Demande d'un titulaire de l'autorité"),
    ("decision_etablissement", "Décision de l'établissement"),
];

pub const MODES_RESIDENCE: [(&str, &str); 6] = [
    ("principale", "Principale"),
    ("alternee", "Alternée"),
    ("secondaire", "Secondaire"),
    ("temporaire", "Temporaire"),
    ("internat_tiers", "Internat ou hébergement tiers"),
    ("accueil", "Accueil (famille d'accueil, foyer)"),
];

pub const FONDEMENTS_RESIDENCE: [(&str, &str); 4] = [
    ("declaration", "Déclaration des parents"),
    ("decision", "Décision de justice"),
    ("accord_parents", "Accord des parents"),
    ("import", "Import"),
];

pub const MOTIFS_TEMPORAIRE: [(&str, &str); 3] = [
    ("hospitalisation_parent", "Hospitalisation d'un parent"),
    ("hebergement_provisoire", "Hébergement provisoire"),
    ("autre", "Autre"),
];

pub fn libelle<'a>(table: &[(&'a str, &'a str)], code: &'a str) -> &'a str {
    table
        .iter()
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or(code)
}

pub fn options(vide: &str, table: &[(&str, &str)]) -> Vec<(String, String)> {
    std::iter::once((String::new(), vide.to_string()))
        .chain(table.iter().map(|(c, l)| (c.to_string(), l.to_string())))
        .collect()
}

pub fn nom_responsable(r: &ResponsableDto) -> String {
    format!(
        "{} {}",
        r.personne.prenom.clone().unwrap_or_default(),
        r.personne.nom.to_uppercase()
    )
    .trim()
    .to_string()
}

fn non_vide(s: &str) -> Option<String> {
    let v = s.trim();
    (!v.is_empty()).then(|| v.to_string())
}

fn date_facultative(s: &str) -> Result<Option<NaiveDate>, String> {
    match non_vide(s) {
        None => Ok(None),
        Some(d) => NaiveDate::parse_from_str(&d, "%Y-%m-%d")
            .map(Some)
            .map_err(|_| "Date invalide.".to_string()),
    }
}

pub fn date_obligatoire(s: &str, quoi: &str) -> Result<NaiveDate, String> {
    date_facultative(s)?.ok_or_else(|| format!("Indiquez {quoi}."))
}

/// Saisie d'une décision sur l'autorité.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieDecision {
    pub qualite: String,
    pub effet_du: String,
    pub reference: String,
    pub motif: String,
    pub correction: bool,
}

pub fn decision(s: &SaisieDecision, apercu: bool) -> Result<DecisionAutoriteBody, String> {
    if s.qualite.is_empty() {
        return Err("Choisissez la nouvelle qualité.".into());
    }
    let reference_piece = non_vide(&s.reference);
    if QUALITES_AVEC_PIECE.contains(&s.qualite.as_str()) && reference_piece.is_none() {
        return Err("La référence de la pièce (jugement, ordonnance…) est obligatoire.".into());
    }
    let motif = s.motif.trim();
    if !(3..=500).contains(&motif.chars().count()) {
        return Err("Indiquez le motif (3 à 500 caractères).".into());
    }
    Ok(DecisionAutoriteBody {
        qualite: s.qualite.clone(),
        effet_du: date_facultative(&s.effet_du)?,
        reference_piece,
        motif: motif.to_string(),
        apercu,
        correction: s.correction,
    })
}

/// Effets d'une décision ou d'une fin de lien, en français.
pub fn phrase_effet(code: &str) -> &str {
    match code {
        "autorite_retiree" => "Cette personne perd l'autorité parentale.",
        "autorite_accordee" => "Cette personne obtient l'autorité parentale.",
        "sorties_retirees" => "Elle ne peut plus autoriser les sorties.",
        "aucun_titulaire_restant" => {
            "Attention : plus aucun titulaire de l'autorité parentale pour cet élève."
        }
        "autre_titulaire_a_examiner" => "Un autre titulaire reste inscrit : vérifiez sa situation.",
        autre => autre,
    }
}

/// Saisie d'une interdiction.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieInterdiction {
    /// Identifiant de la fiche visée, vide si la personne est désignée par son nom.
    pub personne: String,
    pub nom: String,
    pub objets: Vec<String>,
    pub fondement: String,
    pub consigne: String,
    pub motif: String,
    pub du: String,
    pub au: String,
}

pub fn interdiction(s: &SaisieInterdiction) -> Result<InterdictionBody, String> {
    let personne_id = match non_vide(&s.personne) {
        None => None,
        Some(p) => Some(Uuid::parse_str(&p).map_err(|_| "Personne inconnue.".to_string())?),
    };
    let personne_libelle = match personne_id {
        Some(_) => None,
        None => Some(non_vide(&s.nom).ok_or("Désignez la personne visée.")?),
    };
    if s.objets.is_empty() {
        return Err("Cochez au moins ce qui est interdit.".into());
    }
    if s.fondement.is_empty() {
        return Err("Choisissez le fondement.".into());
    }
    let consigne = s.consigne.trim();
    if consigne.is_empty() || consigne.chars().count() > 300 {
        return Err("Écrivez la consigne pour l'accueil (300 caractères au plus).".into());
    }
    let du = date_facultative(&s.du)?;
    let au = date_facultative(&s.au)?;
    if matches!((du, au), (Some(d), Some(a)) if a < d) {
        return Err("La fin précède le début.".into());
    }
    Ok(InterdictionBody {
        personne_id,
        personne_libelle,
        objet: s.objets.clone(),
        fondement: s.fondement.clone(),
        motif: non_vide(&s.motif),
        consigne: consigne.to_string(),
        du,
        au,
    })
}

/// Saisie d'une résidence. Rang et jours sont saisis à partir de 1, envoyés à partir de 0.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaisieResidence {
    pub foyer: String,
    pub mode: String,
    pub du: String,
    pub au: String,
    pub fondement: String,
    pub motif_temporaire: String,
    /// `semaines`, `jours` ou `libre` (résidence alternée).
    pub rythme: String,
    pub cycle: String,
    pub rang: String,
    pub reference: String,
    pub bascule: String,
    pub jours: String,
}

fn rythme(s: &SaisieResidence) -> Result<RythmeBody, String> {
    let mut r = RythmeBody {
        type_: s.rythme.clone(),
        cycle: None,
        rang: None,
        ref_date: None,
        bascule: None,
        jours: None,
    };
    let cycle = |max: u16| -> Result<u16, String> {
        s.cycle
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|c| (2..=max).contains(c))
            .ok_or_else(|| format!("Cycle entre 2 et {max}."))
    };
    match s.rythme.as_str() {
        "libre" => {}
        "semaines" => {
            let c = cycle(8)?;
            let rang = s
                .rang
                .trim()
                .parse::<u16>()
                .ok()
                .filter(|r| (1..=c).contains(r))
                .ok_or("Indiquez le numéro de semaine de ce foyer dans le cycle.")?;
            r.cycle = Some(c);
            r.rang = u8::try_from(rang - 1).ok();
            r.ref_date = Some(date_obligatoire(&s.reference, "la date de référence")?);
            r.bascule = Some(if s.bascule.is_empty() {
                "lundi".to_string()
            } else {
                s.bascule.clone()
            });
        }
        "jours" => {
            let c = cycle(56)?;
            let mut jours = Vec::new();
            for morceau in s
                .jours
                .split([',', ' ', ';'])
                .filter(|m| !m.trim().is_empty())
            {
                let j = morceau
                    .trim()
                    .parse::<u16>()
                    .ok()
                    .filter(|j| (1..=c).contains(j))
                    .ok_or_else(|| format!("Jours de garde : des nombres de 1 à {c}."))?;
                if !jours.contains(&(j - 1)) {
                    jours.push(j - 1);
                }
            }
            if jours.is_empty() {
                return Err("Indiquez au moins un jour de garde.".into());
            }
            jours.sort_unstable();
            r.cycle = Some(c);
            r.jours = Some(jours);
            r.ref_date = Some(date_obligatoire(&s.reference, "la date du jour 1")?);
        }
        _ => return Err("Choisissez le rythme de l'alternance.".into()),
    }
    Ok(r)
}

pub fn residence(s: &SaisieResidence) -> Result<ResidenceBody, String> {
    let foyer_id = Uuid::parse_str(&s.foyer).map_err(|_| "Choisissez le foyer.".to_string())?;
    if s.mode.is_empty() {
        return Err("Choisissez le type de résidence.".into());
    }
    if s.fondement.is_empty() {
        return Err("Choisissez le fondement.".into());
    }
    let du = date_obligatoire(&s.du, "la date de début")?;
    let au = date_facultative(&s.au)?;
    if au.is_some_and(|a| a < du) {
        return Err("La fin précède le début.".into());
    }
    let temporaire = s.mode == "temporaire";
    if temporaire && au.is_none() {
        return Err("Une résidence temporaire a une date de fin.".into());
    }
    let motif_temporaire = if temporaire {
        Some(non_vide(&s.motif_temporaire).ok_or("Choisissez le motif.")?)
    } else {
        None
    };
    Ok(ResidenceBody {
        foyer_id,
        mode: s.mode.clone(),
        rythme: (s.mode == "alternee").then(|| rythme(s)).transpose()?,
        du,
        au,
        fondement: s.fondement.clone(),
        motif_temporaire,
    })
}

/// Résumé d'un rythme existant.
pub fn phrase_rythme(r: &RythmeBody) -> String {
    match r.type_.as_str() {
        "semaines" => format!(
            "une semaine sur {} (semaine {})",
            r.cycle.unwrap_or(0),
            r.rang.map_or(1, |x| u16::from(x) + 1)
        ),
        "jours" => format!(
            "cycle de {} jours, jours {}",
            r.cycle.unwrap_or(0),
            r.jours
                .iter()
                .flatten()
                .map(|j| (j + 1).to_string())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        _ => "rythme libre".into(),
    }
}

/// Période continue pendant laquelle l'élève est au même endroit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Periode {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub foyers: Vec<Uuid>,
}

/// Regroupe les jours consécutifs au même foyer (ou aux mêmes foyers).
pub fn periodes(jours: &[JourApercuDto]) -> Vec<Periode> {
    let mut v: Vec<Periode> = Vec::new();
    for j in jours {
        match v.last_mut() {
            Some(p) if p.foyers == j.foyer.foyers && p.au.succ_opt() == Some(j.jour) => {
                p.au = j.jour;
            }
            _ => v.push(Periode {
                du: j.jour,
                au: j.jour,
                foyers: j.foyer.foyers.clone(),
            }),
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::dossier_foyers::FoyerDuJourDto;

    #[test]
    fn decision_exige_piece_et_motif() {
        let mut s = SaisieDecision {
            qualite: "titulaire_exclusif".into(),
            motif: "jugement".into(),
            ..Default::default()
        };
        assert!(decision(&s, true).is_err());
        s.reference = "RG 12/345".into();
        assert!(decision(&s, true).unwrap().apercu);
        s.motif = "a".into();
        assert!(decision(&s, false).is_err());
    }

    #[test]
    fn interdiction_vise_une_fiche_ou_un_nom() {
        let mut s = SaisieInterdiction {
            objets: vec!["remise".into()],
            fondement: "decision_justice".into(),
            consigne: "Prévenir la direction".into(),
            ..Default::default()
        };
        assert!(interdiction(&s).is_err());
        s.nom = "M. X".into();
        let b = interdiction(&s).unwrap();
        assert_eq!(b.personne_id, None);
        assert_eq!(b.personne_libelle.as_deref(), Some("M. X"));
        s.objets.clear();
        assert!(interdiction(&s).is_err());
    }

    #[test]
    fn rythme_compte_a_partir_de_un() {
        let s = SaisieResidence {
            foyer: Uuid::nil().to_string(),
            mode: "alternee".into(),
            du: "2026-09-01".into(),
            fondement: "decision".into(),
            rythme: "jours".into(),
            cycle: "14".into(),
            jours: "1, 2 8".into(),
            reference: "2026-09-07".into(),
            ..Default::default()
        };
        let b = residence(&s).unwrap();
        assert_eq!(b.rythme.unwrap().jours, Some(vec![0, 1, 7]));
    }

    #[test]
    fn temporaire_exige_fin_et_motif() {
        let s = SaisieResidence {
            foyer: Uuid::nil().to_string(),
            mode: "temporaire".into(),
            du: "2026-09-01".into(),
            fondement: "declaration".into(),
            ..Default::default()
        };
        assert!(residence(&s).is_err());
    }

    #[test]
    fn apercu_regroupe_les_jours() {
        let jour = |d: u32, f: u128| JourApercuDto {
            jour: NaiveDate::from_ymd_opt(2026, 9, d).unwrap(),
            foyer: FoyerDuJourDto {
                resultat: "un".into(),
                foyers: vec![Uuid::from_u128(f)],
            },
        };
        let p = periodes(&[jour(1, 1), jour(2, 1), jour(3, 2)]);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].au, NaiveDate::from_ymd_opt(2026, 9, 2).unwrap());
    }
}
