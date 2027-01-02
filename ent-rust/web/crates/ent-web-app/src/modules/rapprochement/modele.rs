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

/// Ce à quoi une ligne est rapprochée, en clair.
pub fn libelle_cible(objet_type: &str) -> &'static str {
    match objet_type {
        "prelevement" => "prélèvement",
        "reglement" => "règlement d'une famille",
        "remise" => "remise en banque",
        "frais_bancaires" => "frais bancaires",
        _ => "autre (avec motif)",
    }
}

/// Ce que défaire va produire, dit avant le geste ; `None` : ce rapprochement ne se défait pas ici.
pub fn effet_de_defaire(
    objet_type: &str,
    regle: &str,
    avec_ecriture: bool,
) -> Option<&'static str> {
    match (objet_type, regle) {
        ("prelevement", _) => None,
        (_, "reference_facture" | "manuel_facture") => Some(
            "Le paiement créé par ce rapprochement est annulé : la pièce redevient due, son reçu n'est plus valable et le payeur est prévenu.",
        ),
        ("frais_bancaires", _) if avec_ecriture => {
            Some("Une écriture inverse est passée en comptabilité. La première reste lisible.")
        }
        _ => Some("Seul le lien est retiré : ce qui était déjà enregistré ne change pas."),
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

/// Une colonne saisie « à partir de 1 » devient l'indice 0 du serveur ; vide : absente.
fn colonne(texte: &str, nom: &str, requise: bool) -> Result<Option<i32>, String> {
    let t = texte.trim();
    if t.is_empty() {
        return if requise {
            Err(format!("Colonne « {nom} » obligatoire."))
        } else {
            Ok(None)
        };
    }
    match t.parse::<i32>() {
        Ok(n) if (1..=61).contains(&n) => Ok(Some(n - 1)),
        _ => Err(format!("Colonne « {nom} » : un numéro de 1 à 61.")),
    }
}

/// Saisie du formulaire de profil d'import CSV (colonnes numérotées à partir de 1 pour l'utilisateur).
pub struct SaisieProfil<'a> {
    pub nom: &'a str,
    pub separateur: &'a str,
    pub entete: bool,
    pub format_date: &'a str,
    pub decimal: &'a str,
    pub date: &'a str,
    pub libelle: &'a str,
    pub montant: &'a str,
    pub debit: &'a str,
    pub credit: &'a str,
    pub reference: &'a str,
}

/// Corps de `POST /paiements/banque/profils` : montant signé, ou bien débit et crédit (jamais les deux).
pub fn composer_profil(s: &SaisieProfil) -> Result<serde_json::Value, String> {
    let nom = s.nom.trim();
    if nom.is_empty() || nom.chars().count() > 80 {
        return Err("Nom du profil : 1 à 80 caractères.".into());
    }
    let col_date = colonne(s.date, "date", true)?;
    let col_libelle = colonne(s.libelle, "libellé", true)?;
    let col_montant = colonne(s.montant, "montant", false)?;
    let col_debit = colonne(s.debit, "débit", false)?;
    let col_credit = colonne(s.credit, "crédit", false)?;
    match (col_montant, col_debit, col_credit) {
        (Some(_), None, None) | (None, Some(_), Some(_)) => {}
        (None, None, None) => {
            return Err("Indiquez la colonne du montant, ou celles du débit et du crédit.".into())
        }
        _ => {
            return Err("Montant signé, ou bien débit et crédit ensemble : pas un mélange.".into())
        }
    }
    Ok(serde_json::json!({
        "nom": nom,
        "separateur": s.separateur,
        "entete": s.entete,
        "format_date": s.format_date,
        "decimal": s.decimal,
        "col_date": col_date,
        "col_libelle": col_libelle,
        "col_montant": col_montant,
        "col_debit": col_debit,
        "col_credit": col_credit,
        "col_reference": colonne(s.reference, "référence", false)?,
    }))
}

#[cfg(test)]
mod tests_profil {
    use super::*;

    fn base<'a>() -> SaisieProfil<'a> {
        SaisieProfil {
            nom: "Banque",
            separateur: ";",
            entete: true,
            format_date: "jj/mm/aaaa",
            decimal: ",",
            date: "1",
            libelle: "3",
            montant: "4",
            debit: "",
            credit: "",
            reference: "",
        }
    }

    #[test]
    fn les_colonnes_partent_de_zero() {
        let v = composer_profil(&base()).unwrap();
        assert_eq!(v["col_date"], 0);
        assert_eq!(v["col_libelle"], 2);
        assert_eq!(v["col_montant"], 3);
        assert!(v["col_debit"].is_null());
    }

    #[test]
    fn debit_et_credit_vont_ensemble_et_excluent_le_montant() {
        let mut s = base();
        s.montant = "";
        s.debit = "4";
        assert!(composer_profil(&s).is_err());
        s.credit = "5";
        assert!(composer_profil(&s).is_ok());
        s.montant = "4";
        assert!(composer_profil(&s).is_err());
    }

    #[test]
    fn nom_et_colonnes_obligatoires() {
        let mut s = base();
        s.nom = " ";
        assert!(composer_profil(&s).is_err());
        let mut s = base();
        s.date = "0";
        assert!(composer_profil(&s).is_err());
        let mut s = base();
        s.libelle = "";
        assert!(composer_profil(&s).is_err());
    }

    #[test]
    fn defaire_dit_son_effet() {
        assert!(effet_de_defaire("prelevement", "e2e", false).is_none());
        assert!(effet_de_defaire("reglement", "manuel_facture", false)
            .is_some_and(|m| m.contains("redevient due")));
        assert!(effet_de_defaire("frais_bancaires", "frais", true)
            .is_some_and(|m| m.contains("écriture inverse")));
        assert!(effet_de_defaire("remise", "montant_date", false)
            .is_some_and(|m| m.contains("Seul le lien")));
    }
}
