//! Règles d'affichage pures de la préparation de l'année suivante (socle 6, lot P8).

use ent_types::personnels_prevision::{
    ArbitrageDto, ChargeScenarioDto, CoursPrevuDto, LigneScenarioDto, PublicationPrevisionDto,
    ScenarioResumeDto, VoeuDto,
};
use ent_types::referentiel_admin::AnneeStatutDto;
use ent_web_ui::TonEtat;

/// « 3,5 h » : deux décimales au plus, sans zéro inutile.
pub fn heures(v: f64) -> String {
    let t = format!("{v:.2}");
    format!(
        "{} h",
        t.trim_end_matches('0')
            .trim_end_matches('.')
            .replace('.', ",")
    )
}

/// Champ d'heures facultatif : vide = rien, virgule admise.
pub fn lire_heures(s: &str) -> Result<Option<f64>, &'static str> {
    let t = s.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() && (0.0..=1000.0).contains(&v) => Ok(Some(v)),
        _ => Err("Écrivez un nombre d'heures, par exemple 3,5."),
    }
}

/// Valeur d'un champ d'heures, comme on la saisit.
pub fn saisie_heures(v: Option<f64>) -> String {
    v.map(|v| heures(v).trim_end_matches(" h").to_string())
        .unwrap_or_default()
}

/// Années que l'on peut encore préparer, la prochaine d'abord.
pub fn annees_a_preparer(annees: &[AnneeStatutDto]) -> Vec<(String, String)> {
    let mut l: Vec<&AnneeStatutDto> = annees.iter().filter(|a| a.statut != "cloturee").collect();
    l.sort_by_key(|a| (a.statut != "preparation", a.date_debut));
    l.into_iter()
        .map(|a| (a.id.to_string(), a.libelle.clone()))
        .collect()
}

pub fn ton_scenario(etat: &str) -> TonEtat {
    match etat {
        "retenu" => TonEtat::Ok,
        "propose" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// « Proposition de Ana Paz pour physique chimie, 12 services, 2 sans titulaire »
pub fn phrase_scenario(s: &ScenarioResumeDto) -> String {
    let origine = match (&s.propose_par, &s.discipline_code) {
        (Some(p), Some(d)) => format!("Proposition de {p} pour {}, ", nom_discipline(d)),
        _ => String::new(),
    };
    let services = match s.services {
        1 => "1 service".to_string(),
        n => format!("{n} services"),
    };
    match s.sans_titulaire {
        0 => format!("{origine}{services}"),
        n => format!("{origine}{services}, {n} sans titulaire"),
    }
}

/// Le code d'une discipline, lisible.
pub fn nom_discipline(code: &str) -> String {
    code.trim_start_matches("d_").replace('_', " ")
}

pub fn phrase_arbitrage(a: &ArbitrageDto) -> String {
    if a.etat != "retenu" {
        return "Scénario écarté. La répartition n'a pas changé.".into();
    }
    format!(
        "Scénario retenu : {} titulaire(s) posé(s), {} retiré(s), {} service(s) inchangé(s).",
        a.titulaires_poses, a.titulaires_retires, a.inchanges
    )
}

/// « 4A, maths (3,5 h) »
pub fn intitule(l: &LigneScenarioDto) -> String {
    let base = format!("{}, {}", l.cible, l.matiere);
    match l.heures_service {
        Some(h) => format!("{base} ({})", heures(h)),
        None => base,
    }
}

/// Charge d'une personne dans le scénario, et ce qu'elle a de trop ou de moins.
pub fn phrase_charge(c: &ChargeScenarioDto) -> (String, TonEtat) {
    let Some(dues) = c.heures_dues else {
        return (heures(c.heures), TonEtat::Neutre);
    };
    let ecart = c.heures - dues;
    let base = format!("{} pour {} dues", heures(c.heures), heures(dues));
    if ecart.abs() < 0.005 {
        (base, TonEtat::Ok)
    } else if ecart < 0.0 {
        (
            format!("{base} : il manque {}", heures(-ecart)),
            TonEtat::Avertissement,
        )
    } else {
        let accepte = c.heures_sup_acceptees.is_some_and(|h| ecart <= h + 0.005);
        let suite = match (accepte, c.heures_sup_acceptees) {
            (true, _) => " (acceptées dans ses vœux)",
            (false, Some(_)) => " (plus que ses vœux)",
            (false, None) => "",
        };
        let ton = if accepte {
            TonEtat::Ok
        } else {
            TonEtat::Avertissement
        };
        (format!("{base} : {} en plus{suite}", heures(ecart)), ton)
    }
}

/// Un vœu en une ligne : niveaux, matières, options, heures.
pub fn phrase_voeu(v: &VoeuDto) -> String {
    let noms = |l: &[ent_types::personnels_prevision::ReferenceDto]| {
        l.iter()
            .map(|r| r.libelle.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let mut parts = Vec::new();
    if !v.niveaux.is_empty() {
        parts.push(format!("niveaux : {}", noms(&v.niveaux)));
    }
    if !v.matieres.is_empty() {
        parts.push(format!("matières : {}", noms(&v.matieres)));
    }
    if let Some(o) = &v.options {
        parts.push(format!("options : {o}"));
    }
    if let Some(h) = v.heures_sup_acceptees {
        parts.push(format!("jusqu'à {} supplémentaires", heures(h)));
    }
    if parts.is_empty() {
        "Voir le commentaire.".into()
    } else {
        parts.join(" ; ")
    }
}

pub fn phrase_publication(p: &PublicationPrevisionDto) -> String {
    match (p.publiee_le, p.enseignants) {
        (None, 0) => "Aucun enseignant n'a de cours prévu.".into(),
        (None, n) => format!(
            "{n} enseignant(s) ont des cours prévus. Rien n'est publié : ils n'en savent rien."
        ),
        (Some(le), n) => format!(
            "Publiée le {}. {n} enseignant(s) concerné(s).",
            crate::noyau::temps::date_heure_paris(le)
        ),
    }
}

/// Étiquette d'un cours qui a changé depuis la publication ; rien s'il est inchangé.
pub fn changement(c: &CoursPrevuDto) -> Option<(&'static str, TonEtat)> {
    match c.changement.as_str() {
        "ajoute" => Some(("Ajouté depuis", TonEtat::Avertissement)),
        "modifie" => Some(("Modifié depuis", TonEtat::Avertissement)),
        "retire" => Some(("Retiré depuis", TonEtat::Neutre)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn les_heures_se_lisent_et_s_ecrivent_a_la_francaise() {
        assert_eq!(heures(3.5), "3,5 h");
        assert_eq!(heures(18.0), "18 h");
        assert_eq!(heures(1.25), "1,25 h");
        assert_eq!(lire_heures(" 3,5 "), Ok(Some(3.5)));
        assert_eq!(lire_heures(""), Ok(None));
        assert!(
            lire_heures("trois").is_err()
                && lire_heures("-1").is_err()
                && lire_heures("nan").is_err()
        );
        assert_eq!(saisie_heures(Some(10.0)), "10");
        assert_eq!(saisie_heures(None), "");
    }

    #[test]
    fn la_charge_dit_ce_qui_manque_ou_depasse() {
        let c = |h: f64, dues: Option<f64>, sup: Option<f64>| {
            phrase_charge(&ChargeScenarioDto {
                agent_id: Uuid::nil(),
                agent: "A".into(),
                heures: h,
                heures_dues: dues,
                heures_sup_acceptees: sup,
            })
        };
        assert_eq!(
            c(18.0, Some(18.0), None),
            ("18 h pour 18 h dues".into(), TonEtat::Ok)
        );
        assert!(c(15.0, Some(18.0), None).0.ends_with("il manque 3 h"));
        assert_eq!(c(20.0, Some(18.0), Some(2.0)).1, TonEtat::Ok);
        assert!(c(20.0, Some(18.0), Some(1.0))
            .0
            .contains("plus que ses vœux"));
        assert_eq!(c(20.0, None, None), ("20 h".into(), TonEtat::Neutre));
    }

    #[test]
    fn une_annee_cloturee_ne_se_prepare_plus_et_la_prochaine_vient_en_tete() {
        let a = |n: u128, statut: &str, an: i32| AnneeStatutDto {
            reouverte_jusqu_au: None,
            id: Uuid::from_u128(n),
            libelle: format!("{an}"),
            date_debut: chrono::NaiveDate::from_ymd_opt(an, 9, 1).unwrap(),
            date_fin: chrono::NaiveDate::from_ymd_opt(an + 1, 7, 5).unwrap(),
            courante: statut == "courante",
            statut: statut.into(),
        };
        let l = annees_a_preparer(&[
            a(1, "cloturee", 2025),
            a(2, "courante", 2026),
            a(3, "preparation", 2027),
        ]);
        assert_eq!(
            l.iter().map(|x| x.1.as_str()).collect::<Vec<_>>(),
            ["2027", "2026"]
        );
    }

    #[test]
    fn un_scenario_se_presente_avec_son_auteur() {
        let mut s = ScenarioResumeDto {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            nom: "Plan A".into(),
            note: None,
            discipline_code: None,
            propose_par: None,
            etat: "brouillon".into(),
            motif_arbitrage: None,
            services: 1,
            sans_titulaire: 0,
            modifiable: true,
        };
        assert_eq!(phrase_scenario(&s), "1 service");
        s.discipline_code = Some("physique_chimie".into());
        s.propose_par = Some("Ana Paz".into());
        s.services = 12;
        s.sans_titulaire = 2;
        assert_eq!(
            phrase_scenario(&s),
            "Proposition de Ana Paz pour physique chimie, 12 services, 2 sans titulaire"
        );
        assert_eq!(nom_discipline("d_2nde_langue"), "2nde langue");
    }
}
