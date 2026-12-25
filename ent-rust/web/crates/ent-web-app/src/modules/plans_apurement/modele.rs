//! Logique pure de l'écran des plans d'apurement et des dossiers de recouvrement (aucune dépendance au navigateur).

use ent_web_ui::TonEtat;

pub const NATURES_DOSSIER: [(&str, &str); 3] = [
    ("mise_en_demeure", "Mise en demeure"),
    ("mediation", "Médiation"),
    ("injonction", "Injonction de payer (dépôt au greffe)"),
];

pub const ISSUES: [(&str, &str); 4] = [
    ("regularise", "Régularisé"),
    ("plan", "Plan d'apurement"),
    ("abandonne", "Abandonné"),
    ("judiciaire", "Voie judiciaire"),
];

pub fn euros(centimes: i64) -> String {
    format!("{},{:02}\u{a0}€", centimes / 100, centimes % 100)
}

/// Foyers (identifiant, libellé) pour lesquels une demande reste possible : aucun plan demandé, proposé ou en cours.
pub fn foyers_sans_plan(
    foyers: Vec<(String, String)>,
    plans: &[ent_types::paiements_plans::PlanDto],
) -> Vec<(String, String)> {
    foyers
        .into_iter()
        .filter(|(id, _)| {
            !plans.iter().any(|p| {
                p.foyer_id.to_string() == *id
                    && matches!(
                        p.statut.as_str(),
                        "demande" | "propose" | "actif" | "revocation_proposee"
                    )
            })
        })
        .collect()
}

pub fn libelle_plan(s: &str) -> &'static str {
    match s {
        "demande" => "Demandé par la famille",
        "propose" => "Proposé : en attente de la signature du payeur",
        "actif" => "En cours",
        "revocation_proposee" => "Deux échéances manquées : décision à prendre",
        "termine" => "Soldé",
        "revoque" => "Révoqué",
        "refuse" => "Refusé",
        _ => "Inconnu",
    }
}

pub fn ton_plan(s: &str) -> TonEtat {
    match s {
        "actif" | "termine" => TonEtat::Ok,
        "revocation_proposee" | "revoque" => TonEtat::Mal,
        "demande" | "propose" => TonEtat::Avertissement,
        _ => TonEtat::Neutre,
    }
}

/// Ce que la famille lit de l'état de son plan (sans vocabulaire interne).
pub fn libelle_plan_famille(s: &str) -> &'static str {
    match s {
        "demande" => "Votre demande est en cours d'examen",
        "propose" => "Un plan vous est proposé : lisez-le puis signez ou refusez",
        "actif" | "revocation_proposee" => {
            "Plan en cours : aucune relance pendant qu'il est respecté"
        }
        "termine" => "Plan soldé, merci",
        "revoque" => "Plan terminé : contactez l'établissement",
        "refuse" => "Plan refusé",
        _ => "Inconnu",
    }
}

pub fn libelle_dossier(s: &str) -> &'static str {
    match s {
        "prepare" => "Préparé : décision de la direction à prendre",
        "decide" => "Décidé : envoi à faire par une personne",
        "envoye" => "Courrier envoyé",
        "depose" => "Déposé au greffe",
        "clos" => "Clos",
        _ => "Inconnu",
    }
}

pub fn libelle_nature(n: &str) -> &'static str {
    NATURES_DOSSIER
        .iter()
        .find(|(v, _)| *v == n)
        .map(|(_, l)| *l)
        .unwrap_or("Dossier")
}

/// Mode d'envoi attendu pour une nature : un courrier pour une mise en demeure ou une médiation, le greffe pour une injonction.
pub fn modes_pour(nature: &str) -> Vec<(String, String)> {
    if nature == "injonction" {
        vec![("greffe".into(), "Dépôt au greffe".into())]
    } else {
        vec![
            ("lrar".into(), "Lettre recommandée".into()),
            ("simple".into(), "Lettre simple".into()),
        ]
    }
}

pub fn jour_valide(s: &str) -> bool {
    chrono::NaiveDate::parse_from_str(s.trim(), "%Y-%m-%d").is_ok()
}

pub fn nb_valide(s: &str) -> Result<i32, &'static str> {
    match s.trim().parse::<i32>() {
        Ok(n) if (2..=36).contains(&n) => Ok(n),
        _ => Err("Le nombre de mensualités est compris entre 2 et 36."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn libelles_et_modes() {
        for s in [
            "demande",
            "propose",
            "actif",
            "revocation_proposee",
            "termine",
            "revoque",
            "refuse",
        ] {
            assert_ne!(libelle_plan(s), "Inconnu");
            assert_ne!(libelle_plan_famille(s), "Inconnu");
        }
        for s in ["prepare", "decide", "envoye", "depose", "clos"] {
            assert_ne!(libelle_dossier(s), "Inconnu");
        }
        assert_eq!(modes_pour("injonction").len(), 1);
        assert_eq!(modes_pour("mediation").len(), 2);
        assert_eq!(
            libelle_nature("injonction"),
            "Injonction de payer (dépôt au greffe)"
        );
    }

    #[test]
    fn saisies_controlees() {
        assert_eq!(nb_valide(" 6 "), Ok(6));
        assert!(nb_valide("1").is_err());
        assert!(nb_valide("37").is_err());
        assert!(nb_valide("x").is_err());
        assert!(jour_valide("2027-03-05"));
        assert!(!jour_valide("05/03/2027"));
        assert_eq!(euros(12_345), "123,45\u{a0}€");
    }

    #[test]
    fn la_famille_ne_lit_pas_le_vocabulaire_de_la_revocation() {
        assert!(!libelle_plan_famille("revocation_proposee").contains("manqu"));
        assert!(!libelle_plan_famille("revocation_proposee").contains("révoc"));
    }
}
