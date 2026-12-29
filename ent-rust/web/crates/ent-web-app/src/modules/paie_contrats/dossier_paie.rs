//! Logique d'écran pure du profil de cotisation, des paramètres de l'employeur et du solde de tout compte.

use ent_types::paie_depart::EtablirSoldeBody;
use ent_types::paie_rh::{AffecterProfilBody, SaisirParamEmployeurBody};
use uuid::Uuid;

use super::modele::analyser_date;

pub const POPULATIONS: [(&str, &str); 4] = [
    ("non_cadre", "Non cadre"),
    ("cadre", "Cadre"),
    ("apprenti", "Apprenti"),
    ("stagiaire", "Stagiaire gratifié"),
];

/// Paramètres de l'employeur : code, libellé, unité, clé demandée (cadre / non cadre).
pub const PARAMETRES_EMPLOYEUR: [(&str, &str, &str, bool); 7] = [
    (
        "effectif_moyen",
        "Effectif moyen de l'employeur",
        "nombre",
        false,
    ),
    (
        "taux_at_mp",
        "Taux accidents du travail (en %)",
        "millioniemes",
        false,
    ),
    (
        "versement_mobilite_taux",
        "Taux du versement mobilité (en %)",
        "millioniemes",
        false,
    ),
    (
        "prevoyance_taux_sal",
        "Prévoyance, part salariale (en %)",
        "millioniemes",
        true,
    ),
    (
        "prevoyance_taux_pat",
        "Prévoyance, part patronale (en %)",
        "millioniemes",
        true,
    ),
    (
        "mutuelle_montant_sal",
        "Complémentaire santé, part salariale (en euros par mois)",
        "centimes",
        false,
    ),
    (
        "mutuelle_part_pat",
        "Complémentaire santé, part patronale (en euros par mois)",
        "centimes",
        false,
    ),
];

pub const EXCLUSIONS_PRECARITE: [(&str, &str); 9] = [
    ("", "Aucune : l'indemnité est due"),
    ("cdi_propose", "CDI proposé et refusé"),
    ("saisonnier", "Emploi saisonnier"),
    ("usage", "CDD d'usage"),
    ("etudiant", "Étudiant pendant ses vacances"),
    ("contrat_aide", "Contrat aidé ou de formation"),
    ("faute_grave", "Faute grave"),
    ("rupture_salarie", "Rupture à l'initiative du salarié"),
    ("force_majeure", "Force majeure"),
];

pub fn libelle_population(code: &str) -> &'static str {
    POPULATIONS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("Profil inconnu", |(_, l)| *l)
}

pub fn corps_profil(
    du: &str,
    population: &str,
    classification: &str,
    prevoyance: bool,
    mutuelle: bool,
) -> Result<AffecterProfilBody, String> {
    if !POPULATIONS.iter().any(|(c, _)| *c == population) {
        return Err("Choisissez la population.".to_string());
    }
    let cl = classification.trim().to_lowercase();
    let sans_classification = matches!(population, "apprenti" | "stagiaire");
    Ok(AffecterProfilBody {
        du: analyser_date(du, "Date d'effet du profil")?,
        population: population.to_string(),
        classification: (!sans_classification && !cl.is_empty()).then_some(cl),
        couvert_prevoyance: prevoyance,
        couvert_mutuelle: mutuelle,
    })
}

/// Nombre décimal positif (« 1,13 ») → entier à l'échelle 10^`decimales`. Sans flottant.
pub fn decimal(s: &str, decimales: usize) -> Option<i64> {
    let n = s
        .trim()
        .replace(',', ".")
        .replace([' ', '\u{a0}', '\u{202f}'], "");
    let (e, d) = n.split_once('.').unwrap_or((n.as_str(), ""));
    if e.is_empty()
        || d.len() > decimales
        || !e.chars().all(|c| c.is_ascii_digit())
        || !d.chars().all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let echelle = 10i64.checked_pow(decimales as u32)?;
    let frac: i64 = if decimales == 0 {
        0
    } else {
        format!("{d:0<decimales$}").parse().ok()?
    };
    e.parse::<i64>()
        .ok()?
        .checked_mul(echelle)?
        .checked_add(frac)
}

/// Millièmes de jour → « 2,5 ».
pub fn phrase_jours(milli: i64) -> String {
    format!("{},{}", milli / 1000, (milli % 1000) / 100)
}

/// Valeur d'un paramètre, telle que lue à l'écran (pourcentage, euros ou nombre).
pub fn phrase_valeur(unite: &str, v: i64) -> String {
    match unite {
        "millioniemes" => format!("{},{:04} %", v / 10_000, v % 10_000),
        "centimes" => super::modele::euros(v),
        _ => v.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn corps_parametre(
    employeur: Uuid,
    code: &str,
    cle: &str,
    valeur: &str,
    du: &str,
    source: &str,
) -> Result<SaisirParamEmployeurBody, String> {
    let (_, _, unite, avec_cle) = PARAMETRES_EMPLOYEUR
        .iter()
        .find(|p| p.0 == code)
        .ok_or("Choisissez le paramètre.")?;
    if *avec_cle && cle.is_empty() {
        return Err("Choisissez la population (cadre ou non cadre).".to_string());
    }
    let decimales = match *unite {
        "millioniemes" => 4,
        "centimes" => 2,
        _ => 0,
    };
    let valeur = decimal(valeur, decimales).ok_or("Valeur invalide.")?;
    let source = source.trim();
    if source.chars().count() < 5 {
        return Err("Indiquez d'où vient la valeur (5 caractères au moins).".to_string());
    }
    Ok(SaisirParamEmployeurBody {
        employeur_id: employeur,
        code: code.to_string(),
        cle: if *avec_cle {
            cle.to_string()
        } else {
            String::new()
        },
        valeur,
        du: analyser_date(du, "Applicable à partir du")?,
        au: None,
        source_texte: source.to_string(),
        source_url: None,
    })
}

/// Les saisies du solde de tout compte, telles qu'à l'écran.
#[derive(Clone, Debug, Default)]
pub struct SaisieSolde {
    pub faute_grave: bool,
    pub mise_a_la_retraite: bool,
    pub exclusion: String,
    pub jours_precedents: String,
    pub jours_en_cours: String,
    pub jours_acquis: String,
    pub indemnite: String,
    pub conventionnelle: String,
    pub remuneration_annuelle: String,
    pub droit_pension: bool,
    pub reference: String,
    pub preavis: String,
    pub hors: String,
    pub hors_en_cours: String,
    pub hors_precedent: String,
}

/// Les jours de congés sont obligatoires (« 0 » s'il n'y en a pas) : aucune devinette. Un montant vide reste absent.
pub fn corps_solde(s: &SaisieSolde) -> Result<EtablirSoldeBody, String> {
    let jours = |v: &str, quoi: &str| {
        decimal(v, 3).ok_or(format!(
            "{quoi} : saisissez un nombre de jours (0 s'il n'y en a pas)."
        ))
    };
    let montant = |v: &str, quoi: &str| -> Result<Option<i64>, String> {
        if v.trim().is_empty() {
            return Ok(None);
        }
        decimal(v, 2)
            .map(Some)
            .ok_or(format!("{quoi} : montant invalide."))
    };
    Ok(EtablirSoldeBody {
        faute_grave: s.faute_grave,
        mise_a_la_retraite: s.mise_a_la_retraite,
        precarite_exclusion: (!s.exclusion.is_empty()).then(|| s.exclusion.clone()),
        cp_jours_precedents_milli: jours(&s.jours_precedents, "Congés de la période précédente")?,
        cp_jours_en_cours_milli: jours(
            &s.jours_en_cours,
            "Congés restants de la période en cours",
        )?,
        cp_jours_acquis_en_cours_milli: jours(
            &s.jours_acquis,
            "Congés acquis de la période en cours",
        )?,
        indemnite_rupture_centimes: montant(&s.indemnite, "Indemnité de rupture")?,
        indemnite_conventionnelle_centimes: montant(
            &s.conventionnelle,
            "Indemnité conventionnelle",
        )?,
        droit_pension_retraite: s.droit_pension,
        remuneration_annuelle_precedente_centimes: montant(
            &s.remuneration_annuelle,
            "Rémunération de l'année précédente",
        )?,
        salaire_reference_centimes: montant(&s.reference, "Salaire de référence")?,
        preavis_centimes: montant(&s.preavis, "Préavis")?.unwrap_or(0),
        brut_hors_scolia_centimes: montant(&s.hors, "Brut hors ScolIA")?.unwrap_or(0),
        brut_hors_scolia_en_cours_centimes: montant(
            &s.hors_en_cours,
            "Brut hors ScolIA, période en cours",
        )?
        .unwrap_or(0),
        brut_hors_scolia_precedent_centimes: montant(
            &s.hors_precedent,
            "Brut hors ScolIA, période précédente",
        )?
        .unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taux_et_montants_sans_flottant() {
        assert_eq!(decimal("1,1", 4), Some(11_000));
        assert_eq!(decimal("25", 2), Some(2_500));
        assert_eq!(decimal("30", 0), Some(30));
        assert_eq!(decimal("2,5", 0), None);
        assert_eq!(phrase_valeur("millioniemes", 17_500), "1,7500 %");
    }

    #[test]
    fn un_apprenti_n_a_pas_de_classification() {
        let c = corps_profil("2026-09-01", "apprenti", "a1", true, true).unwrap();
        assert_eq!(c.classification, None);
    }

    #[test]
    fn les_jours_de_conges_sont_obligatoires() {
        assert!(corps_solde(&SaisieSolde::default()).is_err());
        let s = SaisieSolde {
            jours_precedents: "0".into(),
            jours_en_cours: "2,5".into(),
            jours_acquis: "2,5".into(),
            ..Default::default()
        };
        let c = corps_solde(&s).unwrap();
        assert_eq!(
            (c.cp_jours_en_cours_milli, c.indemnite_rupture_centimes),
            (2_500, None)
        );
    }
}
