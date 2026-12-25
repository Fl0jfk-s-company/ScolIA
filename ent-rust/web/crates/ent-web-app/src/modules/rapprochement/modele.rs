//! Logique pure de l'écran des relevés et du rapprochement (aucune dépendance au navigateur).

use ent_types::paiements_banque::COMPTE_RELEVE_INCONNU;
use ent_web_api::ApiError;

/// `123456` → `1 234,56 €` ; le signe est conservé (débit).
pub fn euros(centimes: i64) -> String {
    let signe = if centimes < 0 { "-" } else { "" };
    let abs = centimes.unsigned_abs();
    let entiers = (abs / 100).to_string();
    let mut groupes = String::new();
    for (i, c) in entiers.chars().enumerate() {
        if i > 0 && (entiers.len() - i).is_multiple_of(3) {
            groupes.push('\u{202F}');
        }
        groupes.push(c);
    }
    format!("{signe}{groupes},{:02}\u{a0}€", abs % 100)
}

pub fn libelle_raison(raison: &str) -> &'static str {
    match raison {
        "credit_inconnu" => "Crédit non identifié",
        "debit_inconnu" => "Débit non identifié",
        "ambigu" => "Plusieurs possibilités",
        "montant_different" => "Montant différent",
        "prelevement_inexploitable" => "Prélèvement inexploitable",
        "retour_apres_execution" => "Retour après exécution",
        "trop_percu" => "Trop-perçu",
        "a_rapprocher" => "Certain : à rapprocher",
        _ => "À traiter",
    }
}

pub fn libelle_format(format: &str) -> &'static str {
    match format {
        "camt053" => "camt.053",
        "camt054" => "camt.054",
        "csv" => "CSV",
        _ => "Fichier",
    }
}

pub fn libelle_regle(regle: &str) -> &'static str {
    match regle {
        "e2e" => "identifiant de bout en bout",
        "reference_facture" => "pièce citée dans la référence",
        "reference" => "référence du règlement",
        "montant_date" => "montant et date",
        "frais" => "frais bancaires",
        _ => "choix de la comptabilité",
    }
}

/// Résumé d'un rapprochement pour l'annonce vocale et le bandeau.
pub fn resume_resultat(examinees: i64, liees: i64, exceptions: i64, taux: i64) -> String {
    if examinees == 0 {
        return "Rien à rapprocher : toutes les lignes l'ont déjà été.".to_string();
    }
    format!("{liees} ligne(s) rapprochée(s) sur {examinees} ({taux} %), {exceptions} à traiter à la main.")
}

/// Le fichier choisi est-il du camt (XML) ou du CSV ? (d'après le nom, faute de mieux côté navigateur).
pub fn format_depuis_nom(nom: &str) -> &'static str {
    let n = nom.to_lowercase();
    if n.ends_with(".xml") || n.ends_with(".camt") {
        "camt"
    } else {
        "csv"
    }
}

/// Le serveur refuse le relevé parce que son compte n'est pas connu : la phrase à afficher avant de confirmer.
pub fn compte_a_confirmer(e: &ApiError) -> Option<String> {
    match e {
        ApiError::Conflit(m) => {
            // Le serveur fait précéder ses refus de « opération en conflit : ».
            let (_, suite) = m.split_once(COMPTE_RELEVE_INCONNU)?;
            // Entre parenthèses : le ou les comptes, masqués.
            let comptes = suite
                .split_once('(')
                .and_then(|(_, r)| r.split_once(')'))
                .map(|(c, _)| c.trim())
                .filter(|c| !c.is_empty());
            Some(match comptes {
                Some(c) => format!("Ce relevé vient d'un compte que l'établissement n'a pas encore enregistré : {c}."),
                None => "Ce relevé vient d'un compte que l'établissement n'a pas encore enregistré.".to_string(),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn montants_signes_et_groupes() {
        assert_eq!(euros(8000), "80,00\u{a0}€");
        assert_eq!(euros(-1750), "-17,50\u{a0}€");
        assert_eq!(euros(123_456), "1\u{202F}234,56\u{a0}€");
    }

    #[test]
    fn toutes_les_raisons_ont_un_libelle() {
        for r in [
            "credit_inconnu",
            "debit_inconnu",
            "ambigu",
            "montant_different",
            "prelevement_inexploitable",
            "retour_apres_execution",
            "trop_percu",
            "a_rapprocher",
        ] {
            assert_ne!(libelle_raison(r), "À traiter", "{r}");
        }
        assert_eq!(libelle_raison("?"), "À traiter");
    }

    #[test]
    fn format_deduit_du_nom() {
        assert_eq!(format_depuis_nom("RELEVE_2026-09.XML"), "camt");
        assert_eq!(format_depuis_nom("releve.csv"), "csv");
        assert_eq!(format_depuis_nom("releve"), "csv");
    }

    #[test]
    fn seul_le_compte_inconnu_se_confirme() {
        let refus = ApiError::Conflit(format!(
            "opération en conflit : {COMPTE_RELEVE_INCONNU} (DE•• •••• 3000) : vérifier le fichier, puis confirmer le compte"
        ));
        assert!(compte_a_confirmer(&refus)
            .unwrap()
            .ends_with("DE•• •••• 3000."));
        let nu = ApiError::Conflit(COMPTE_RELEVE_INCONNU.to_string());
        assert!(compte_a_confirmer(&nu).is_some());
        for autre in [
            ApiError::Conflit("un relevé de même numéro existe déjà".into()),
            ApiError::Invalide(COMPTE_RELEVE_INCONNU.to_string()),
            ApiError::NonConnecte,
        ] {
            assert_eq!(compte_a_confirmer(&autre), None);
        }
    }

    #[test]
    fn resume_clair_sans_ligne() {
        assert!(resume_resultat(0, 0, 0, 0).contains("Rien à rapprocher"));
        assert!(resume_resultat(10, 9, 1, 90).contains("90 %"));
    }
}
