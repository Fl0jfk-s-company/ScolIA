//! Bilan et clôture d'une sortie (lot V11a) : composition des saisies, lecture du solde. **Aucune règle métier** : le
//! calcul du solde (recettes − coût réel), la cohérence de la décision, le format du coût et la clôture sont ceux du
//! serveur ; ce modèle ne propose que les décisions du bon signe (confort) et dit l'état en français.

use ent_types::voyages::{BilanDecisionSaisieDto, BilanDto, BilanPedagogiqueSaisieDto};

use super::budget::modele::euros;

pub const DECISIONS_EXCEDENT: [(&str, &str); 2] = [
    ("excedent_rembourse", "Rembourser l'excédent aux familles"),
    (
        "excedent_affecte",
        "Affecter l'excédent (motif obligatoire)",
    ),
];
pub const DECISION_DEFICIT: (&str, &str) = (
    "deficit_etablissement",
    "Déficit pris en charge par l'établissement",
);

/// Décisions proposées selon le signe du solde ; aucune quand le solde est nul ou inconnu.
pub fn decisions_possibles(solde: Option<i64>) -> Vec<(String, String)> {
    let l = |(c, t): (&str, &str)| (c.to_string(), t.to_string());
    match solde {
        Some(s) if s > 0 => DECISIONS_EXCEDENT.iter().copied().map(l).collect(),
        Some(s) if s < 0 => vec![l(DECISION_DEFICIT)],
        _ => vec![],
    }
}

pub fn libelle_decision(code: &str) -> &'static str {
    DECISIONS_EXCEDENT
        .iter()
        .chain(std::iter::once(&DECISION_DEFICIT))
        .find(|(c, _)| *c == code)
        .map(|(_, l)| *l)
        .unwrap_or("Décision")
}

pub fn composer_pedagogique(
    pedagogique: &str,
    incidents: &str,
    termine: bool,
) -> Result<BilanPedagogiqueSaisieDto, String> {
    let p = pedagogique.trim();
    if p.is_empty() {
        return Err("Rédigez le bilan pédagogique.".into());
    }
    let i = incidents.trim();
    Ok(BilanPedagogiqueSaisieDto {
        pedagogique: p.to_string(),
        incidents: (!i.is_empty()).then(|| i.to_string()),
        termine,
    })
}

pub fn composer_cout(texte: &str) -> Result<String, String> {
    let t = texte.trim();
    if t.is_empty() {
        return Err("Saisissez le coût réel total, par exemple 12500,50.".into());
    }
    Ok(t.to_string())
}

pub fn composer_decision(type_: &str, motif: &str) -> Result<BilanDecisionSaisieDto, String> {
    if type_.is_empty() {
        return Err("Choisissez la décision.".into());
    }
    let m = motif.trim();
    if type_ == "excedent_affecte" && m.is_empty() {
        return Err("Un motif est obligatoire pour affecter l'excédent.".into());
    }
    Ok(BilanDecisionSaisieDto {
        type_: type_.to_string(),
        motif: (!m.is_empty()).then(|| m.to_string()),
    })
}

/// Phrase du solde ; `None` quand les chiffres ne sont pas rendus à ce profil.
pub fn phrase_solde(b: &BilanDto) -> Option<String> {
    let (c, r, s) = (b.cout_reel_centimes, b.recettes_centimes, b.solde_centimes?);
    let base = format!(
        "Recettes {} · coût réel {}",
        r.map(euros).unwrap_or_else(|| "—".into()),
        c.map(euros).unwrap_or_else(|| "à saisir".into())
    );
    let fin = match s {
        s if s > 0 => format!("excédent de {}", euros(s)),
        s if s < 0 => format!("déficit de {}", euros(-s)),
        _ => "solde nul".to_string(),
    };
    Some(format!("{base} · {fin}"))
}

/// Ce qui reste à faire avant la clôture, dans l'ordre.
pub fn restant_a_faire(b: &BilanDto) -> Vec<&'static str> {
    let mut v = Vec::new();
    if !b.pedagogique_termine {
        v.push("terminer le bilan pédagogique");
    }
    if b.cout_reel_centimes.is_none() {
        v.push("saisir le coût réel");
    }
    if b.decision.is_none() && b.solde_centimes.is_some_and(|s| s != 0) {
        v.push("décider du solde");
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bilan(cout: Option<i64>, solde: Option<i64>, termine: bool) -> BilanDto {
        BilanDto {
            etat_sortie: "rentree".into(),
            pedagogique: None,
            incidents: None,
            pedagogique_termine: termine,
            cout_reel_centimes: cout,
            recettes_centimes: Some(100_000),
            solde_centimes: solde,
            decision: None,
            pret_a_clore: false,
        }
    }

    #[test]
    fn decisions_selon_le_signe_du_solde() {
        assert_eq!(decisions_possibles(Some(500)).len(), 2);
        assert_eq!(
            decisions_possibles(Some(-500))
                .iter()
                .map(|d| d.0.as_str())
                .collect::<Vec<_>>(),
            vec!["deficit_etablissement"]
        );
        assert!(decisions_possibles(Some(0)).is_empty() && decisions_possibles(None).is_empty());
        assert_eq!(
            libelle_decision("excedent_rembourse"),
            "Rembourser l'excédent aux familles"
        );
    }

    #[test]
    fn saisies_controlees() {
        assert!(composer_pedagogique("  ", "", false).is_err());
        let p = composer_pedagogique(" Très bon séjour ", "  ", true).unwrap();
        assert_eq!(
            (p.pedagogique.as_str(), p.incidents, p.termine),
            ("Très bon séjour", None, true)
        );
        assert!(composer_cout(" ").is_err());
        assert_eq!(composer_cout(" 12500,50 ").unwrap(), "12500,50");
        assert!(composer_decision("", "").is_err());
        assert!(
            composer_decision("excedent_affecte", " ").is_err(),
            "motif obligatoire"
        );
        assert_eq!(
            composer_decision("excedent_rembourse", "").unwrap().motif,
            None
        );
    }

    #[test]
    fn solde_et_reste_a_faire() {
        let b = bilan(Some(90_000), Some(10_000), false);
        let t = phrase_solde(&b).unwrap();
        assert!(t.contains("excédent de") && t.contains("coût réel"));
        assert!(phrase_solde(&bilan(Some(110_000), Some(-10_000), true))
            .unwrap()
            .contains("déficit de"));
        assert_eq!(
            phrase_solde(&bilan(None, None, false)),
            None,
            "chiffres masqués"
        );
        assert_eq!(
            restant_a_faire(&b),
            vec!["terminer le bilan pédagogique", "décider du solde"]
        );
        assert_eq!(
            restant_a_faire(&bilan(None, Some(0), true)),
            vec!["saisir le coût réel"]
        );
    }
}
