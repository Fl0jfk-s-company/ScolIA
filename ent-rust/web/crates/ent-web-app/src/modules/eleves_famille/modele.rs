//! Logique d'écran pure de « Informations de mon enfant » (socle 2, E9f) : sans Leptos ni réseau, testée en
//! natif. **Aucune règle métier** : ce que l'établissement ouvre à la famille, le lien, la majorité et la
//! décision sont jugés par le serveur ; ici on prépare la saisie et on dit l'état d'une demande en mots.

use chrono::NaiveDate;
use ent_types::propositions::{ChampSignalableDto, ResultatDepotDto};
use ent_web_ui::TonEtat;
use serde_json::{json, Value};

/// Longueur maximale d'une valeur saisie (le serveur borne aussi).
pub const VALEUR_MAX: usize = 200;

pub fn libelle_statut(statut: &str) -> &'static str {
    match statut {
        "en_attente" => "En attente de décision",
        "acceptee" => "Acceptée",
        "acceptee_partiellement" => "Acceptée en partie",
        "refusee" => "Refusée",
        "appliquee_auto" => "Prise en compte",
        "expiree" => "Expirée",
        "obsolete" => "Retirée ou remplacée",
        _ => "Statut inconnu",
    }
}

pub fn ton_statut(statut: &str) -> TonEtat {
    match statut {
        "en_attente" => TonEtat::Avertissement,
        "acceptee" | "appliquee_auto" => TonEtat::Ok,
        "acceptee_partiellement" => TonEtat::Info,
        "refusee" => TonEtat::Mal,
        _ => TonEtat::Neutre,
    }
}

/// Motif d'une décision, tel que le déposant peut le lire (codes de refus du serveur).
pub fn libelle_motif(code: &str) -> &'static str {
    match code {
        "a_corriger_dans_la_source" => {
            "Cette information est gérée par une source officielle : elle doit y être corrigée."
        }
        "piece_insuffisante" => "La pièce justificative est insuffisante.",
        "valeur_incorrecte" => "La valeur proposée n'a pas pu être retenue.",
        "deja_traite" => "Cette demande a déjà été traitée.",
        "hors_perimetre" => "Cette demande ne relève pas de la fiche de l'élève.",
        "autre" => "Voir la précision du secrétariat.",
        "retiree" => "Vous avez retiré cette demande.",
        "remplacee" => "Remplacée par une demande plus récente.",
        "expiree" => "Expirée sans décision.",
        _ => "",
    }
}

/// Un champ se demande ici seulement s'il n'exige pas de pièce : le dépôt de pièce n'est pas branché dans
/// cet écran, et on ne propose jamais une action qui échouerait.
pub fn champ_demandable(c: &ChampSignalableDto) -> bool {
    !c.piece_requise
}

pub fn champs_demandables(l: &[ChampSignalableDto]) -> Vec<&ChampSignalableDto> {
    l.iter().filter(|c| champ_demandable(c)).collect()
}

/// Type de champ HTML adapté.
pub fn type_saisie(champ: &str) -> &'static str {
    match champ {
        "date_naissance" => "date",
        "email_eleve" => "email",
        "mobile_eleve" => "tel",
        _ => "text",
    }
}

/// Valeur JSON à envoyer pour un champ, ou le message à afficher.
pub fn valeur_proposee(champ: &str, saisie: &str) -> Result<Value, String> {
    let s = saisie.trim();
    if s.is_empty() {
        return Err("Indiquez la nouvelle valeur.".to_string());
    }
    if s.chars().count() > VALEUR_MAX {
        return Err(format!(
            "La valeur ne peut pas dépasser {VALEUR_MAX} caractères."
        ));
    }
    match champ {
        "date_naissance" => NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .map(|d| json!(d.format("%Y-%m-%d").to_string()))
            .map_err(|_| "Indiquez une date valide.".to_string()),
        "sexe" => match s {
            "M" | "F" => Ok(json!(s)),
            _ => Err("Choisissez « Masculin » ou « Féminin ».".to_string()),
        },
        "prenoms" => {
            let l: Vec<&str> = s
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            if l.is_empty() {
                Err("Indiquez au moins un prénom.".to_string())
            } else {
                Ok(json!(l))
            }
        }
        _ => Ok(json!(s)),
    }
}

/// Aide sous le champ de saisie.
pub fn aide_saisie(champ: &str) -> Option<&'static str> {
    match champ {
        "prenoms" => {
            Some("Tous les prénoms, séparés par des virgules, le prénom usuel en premier.")
        }
        "date_naissance" => Some("Jour, mois et année de naissance."),
        _ => None,
    }
}

/// Ce que la famille lit après un dépôt.
pub fn message_depot(r: &ResultatDepotDto) -> String {
    if r.appliquee_auto.is_some() {
        "Votre demande a été prise en compte.".to_string()
    } else if r.en_attente.is_some() {
        "Votre demande est transmise au secrétariat. Vous verrez sa décision ici.".to_string()
    } else {
        "Votre demande n'a rien changé : la fiche contient déjà cette valeur.".to_string()
    }
}

pub fn resume_demandes(n: usize) -> String {
    match n {
        0 => "Aucune demande".to_string(),
        1 => "1 demande".to_string(),
        n => format!("{n} demandes"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_types::propositions::PropositionDto;

    fn champ(code: &str, piece: bool) -> ChampSignalableDto {
        ChampSignalableDto {
            code: code.into(),
            libelle: code.into(),
            piece_requise: piece,
            sensible: false,
        }
    }

    #[test]
    fn seuls_les_champs_sans_piece_se_demandent() {
        let l = vec![champ("email_eleve", false), champ("nom_naissance", true)];
        let d = champs_demandables(&l);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].code, "email_eleve");
    }

    #[test]
    fn valeurs_selon_le_champ() {
        assert_eq!(
            valeur_proposee("email_eleve", " a@b.fr ").unwrap(),
            json!("a@b.fr")
        );
        assert_eq!(
            valeur_proposee("prenoms", "Léa, Rose ,, ").unwrap(),
            json!(["Léa", "Rose"])
        );
        assert_eq!(
            valeur_proposee("date_naissance", "2012-03-14").unwrap(),
            json!("2012-03-14")
        );
        assert!(valeur_proposee("date_naissance", "14/03/2012").is_err());
        assert!(valeur_proposee("sexe", "X").is_err());
        assert_eq!(valeur_proposee("sexe", "F").unwrap(), json!("F"));
        assert!(valeur_proposee("email_eleve", "   ").is_err());
        assert!(valeur_proposee("prenoms", " , ").is_err());
        assert!(valeur_proposee("email_eleve", &"a".repeat(VALEUR_MAX + 1)).is_err());
        assert_eq!(type_saisie("date_naissance"), "date");
        assert_eq!(type_saisie("nom_usage"), "text");
        assert!(aide_saisie("prenoms").is_some() && aide_saisie("ine").is_none());
    }

    #[test]
    fn messages_de_depot() {
        let mut r = ResultatDepotDto::default();
        assert!(message_depot(&r).contains("rien changé"));
        let p = PropositionDto {
            id: uuid::Uuid::nil(),
            eleve_id: None,
            cible: "x".into(),
            source: "famille".into(),
            origine: None,
            depose_par: None,
            piece_document_id: None,
            commentaire: None,
            statut: "en_attente".into(),
            regle_auto: None,
            decision_code: None,
            decision_motif: None,
            decide_le: None,
            cree_le: chrono::Utc::now(),
            expire_le: None,
            champs: vec![],
        };
        r.en_attente = Some(p.clone());
        assert!(message_depot(&r).contains("secrétariat"));
        r.appliquee_auto = Some(p);
        assert!(message_depot(&r).contains("prise en compte"));
    }

    #[test]
    fn statuts_et_motifs() {
        assert_eq!(libelle_statut("appliquee_auto"), "Prise en compte");
        assert_eq!(ton_statut("refusee"), TonEtat::Mal);
        assert!(libelle_motif("piece_insuffisante").contains("insuffisante"));
        assert_eq!(libelle_motif("inconnu"), "");
        assert_eq!(resume_demandes(2), "2 demandes");
    }
}
