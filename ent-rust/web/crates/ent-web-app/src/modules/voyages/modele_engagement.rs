//! Modèle d'écran de l'engagement des familles : libellés et phrases, sans aucune règle métier
//! (le serveur décide de ce qui est signable et de qui est invité).

use ent_types::voyages::{ApercuEngagementDto, EngagementFamilleDto, LigneSuiviEngagementDto};

/// Phrase d'état d'un engagement, du point de vue du titulaire.
pub fn libelle_decision(e: &EngagementFamilleDto) -> &'static str {
    match e.decision.as_deref() {
        Some("accepte") => "Vous avez accepté",
        Some("refuse") => "Vous avez refusé",
        _ if e.signable => "À signer",
        _ => "En attente de la décision de l'autre responsable",
    }
}

/// Nombre d'engagements restant à signer.
pub fn a_signer(l: &[EngagementFamilleDto]) -> usize {
    l.iter()
        .filter(|e| e.signable && e.decision.is_none())
        .count()
}

/// Phrases de l'aperçu avant l'envoi : ce que l'organisateur s'apprête à déclencher.
pub fn phrases_apercu(a: &ApercuEngagementDto) -> Vec<String> {
    let mut v = vec![format!(
        "{} invitation(s) seront envoyées dans l'espace des familles ({} élève(s) concerné(s)).",
        a.a_emettre, a.participants
    )];
    if a.deja_actives > 0 {
        v.push(format!(
            "{} invitation(s) sont déjà actives et ne seront pas renvoyées.",
            a.deja_actives
        ));
    }
    if a.sans_compte > 0 {
        v.push(format!(
            "{} responsable(s) n'ont pas de compte : à faire signer au guichet.",
            a.sans_compte
        ));
    }
    if a.sans_titulaire > 0 {
        v.push(format!(
            "{} élève(s) sans responsable légal enregistré : à régler avant l'ouverture.",
            a.sans_titulaire
        ));
    }
    if a.inscriptions_closes {
        v.push("Les inscriptions sont closes : les familles ne peuvent plus accepter, seul le guichet du secrétariat le peut.".to_string());
    }
    v
}

/// Résumé d'une ligne de suivi.
pub fn resume_suivi(l: &LigneSuiviEngagementDto) -> String {
    if l.invitations == 0 {
        return "Aucune invitation".to_string();
    }
    format!(
        "{} invitation(s) · {} ouverte(s) · {} acceptée(s) · {} refusée(s)",
        l.invitations, l.ouvertes, l.acceptees, l.refusees
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use uuid::Uuid;

    fn eng(decision: Option<&str>, signable: bool) -> EngagementFamilleDto {
        EngagementFamilleDto {
            inscriptions_closes: false,
            destination_libelle: None,
            paiement_modalites: None,
            prix_centimes: None,
            sortie_id: Uuid::nil(),
            participant_id: Uuid::nil(),
            titre: "Musée".into(),
            debut: Utc::now(),
            fin: Utc::now(),
            point_rendez_vous: None,
            enfant_prenom: "Léa".into(),
            decision: decision.map(str::to_string),
            signable,
        }
    }

    #[test]
    fn libelles_de_decision() {
        assert_eq!(libelle_decision(&eng(None, true)), "À signer");
        assert_eq!(
            libelle_decision(&eng(Some("accepte"), false)),
            "Vous avez accepté"
        );
        assert_eq!(
            libelle_decision(&eng(Some("refuse"), false)),
            "Vous avez refusé"
        );
        assert!(libelle_decision(&eng(None, false)).starts_with("En attente"));
    }

    #[test]
    fn compte_ce_qui_reste_a_signer() {
        let l = vec![
            eng(None, true),
            eng(Some("accepte"), false),
            eng(None, false),
        ];
        assert_eq!(a_signer(&l), 1);
    }

    #[test]
    fn apercu_signale_sans_compte_et_sans_titulaire() {
        let a = ApercuEngagementDto {
            participants: 20,
            a_emettre: 30,
            deja_actives: 2,
            sans_compte: 3,
            sans_titulaire: 1,
            inscriptions_closes: false,
        };
        let p = phrases_apercu(&a);
        assert_eq!(p.len(), 4);
        assert!(p[0].starts_with("30 invitation(s)"));
        let b = ApercuEngagementDto {
            participants: 5,
            a_emettre: 5,
            deja_actives: 0,
            sans_compte: 0,
            sans_titulaire: 0,
            inscriptions_closes: false,
        };
        assert_eq!(phrases_apercu(&b).len(), 1);
        let c = ApercuEngagementDto {
            inscriptions_closes: true,
            ..b
        };
        let p = phrases_apercu(&c);
        assert_eq!(p.len(), 2);
        assert!(p[1].contains("closes"));
    }

    #[test]
    fn suivi_sans_invitation() {
        let l = LigneSuiviEngagementDto {
            participant_id: Uuid::nil(),
            nom: "A".into(),
            prenom: "B".into(),
            invitations: 0,
            ouvertes: 0,
            acceptees: 0,
            refusees: 0,
        };
        assert_eq!(resume_suivi(&l), "Aucune invitation");
    }
}
