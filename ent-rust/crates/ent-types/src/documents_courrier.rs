//! Types JSON des routes `/documents/courrier*` du socle 7 (lots D10 et D12) : le registre du courrier.
//!
//! Aucune règle ici : le serveur décide (droits, sensibilité, visibilité des courriers C3, ordre des suites). Le
//! registre ne porte jamais le contenu d'un courrier : correspondant et objet en quelques mots, le scan est un document.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Suite donnée à un courrier arrivé. Ordre : à traiter, traité, classé ; jamais de retour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuiteCourrier {
    ATraiter,
    Traite,
    Classe,
}

impl SuiteCourrier {
    pub fn code(self) -> &'static str {
        match self {
            Self::ATraiter => "a_traiter",
            Self::Traite => "traite",
            Self::Classe => "classe",
        }
    }
}

/// Mode d'envoi d'un courrier parti.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeEnvoi {
    Lettre,
    RecommandeAr,
    Remise,
    Electronique,
}

impl ModeEnvoi {
    pub fn code(self) -> &'static str {
        match self {
            Self::Lettre => "lettre",
            Self::RecommandeAr => "recommande_ar",
            Self::Remise => "remise",
            Self::Electronique => "electronique",
        }
    }
}

/// Courrier arrivé à enregistrer (DCT-115). `date` : jour de réception (par défaut aujourd'hui, jamais futur).
/// `sensibilite` : `C1`, `C2` ou `C3` (un C3 exige une affectation à la direction).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaisieArrivee {
    #[serde(default)]
    pub date: Option<NaiveDate>,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    #[serde(default)]
    pub document_id: Option<Uuid>,
    #[serde(default)]
    pub affecte_a: Option<Uuid>,
    #[serde(default)]
    pub service: Option<String>,
}

/// Courrier parti à enregistrer (DCT-117, DCT-118). Un recommandé avec accusé porte son numéro.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaisieDepart {
    #[serde(default)]
    pub date: Option<NaiveDate>,
    pub correspondant: String,
    pub objet: String,
    pub sensibilite: String,
    #[serde(default)]
    pub document_id: Option<Uuid>,
    pub mode: ModeEnvoi,
    #[serde(default)]
    pub recommande_numero: Option<String>,
}

/// Filtre de recherche du registre (paramètres de requête, tous facultatifs).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FiltreCourrier {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sens: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suite: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub du: Option<NaiveDate>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub au: Option<NaiveDate>,
    /// Recherche libre dans le numéro, le correspondant et l'objet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texte: Option<String>,
}

/// Affectation d'un courrier arrivé : une personne du personnel et/ou un service.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AffectationCourrierBody {
    #[serde(default)]
    pub user_id: Option<Uuid>,
    #[serde(default)]
    pub service: Option<String>,
}

/// Une ligne du registre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourrierDto {
    pub id: Uuid,
    /// `arrivee` ou `depart`.
    pub sens: String,
    /// Numéro affiché, ex. `A-2026-0001`.
    pub numero: String,
    pub date_courrier: NaiveDate,
    pub correspondant: String,
    pub objet: String,
    /// `C1`, `C2` ou `C3`.
    pub sensibilite: String,
    pub document_id: Option<Uuid>,
    pub affecte_a_user_id: Option<Uuid>,
    pub service: Option<String>,
    /// `a_traiter`, `traite` ou `classe`.
    pub suite: String,
    pub traite_le: Option<DateTime<Utc>>,
    /// Départ seulement : `lettre`, `recommande_ar`, `remise` ou `electronique`.
    pub envoi_mode: Option<String>,
    pub recommande_numero: Option<String>,
    pub ar_document_id: Option<Uuid>,
    pub ar_recu_le: Option<NaiveDate>,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    fn courrier(n: u128, suite: &str, traite: bool) -> CourrierDto {
        CourrierDto {
            id: Uuid::from_u128(n),
            sens: "arrivee".into(),
            numero: format!("A-2026-{n:04}"),
            date_courrier: NaiveDate::from_ymd_opt(2026, 10, 5).unwrap(),
            correspondant: "Mairie de Poudlard".into(),
            objet: "Convention de mise à disposition de la salle".into(),
            sensibilite: "C2".into(),
            document_id: None,
            affecte_a_user_id: Some(Uuid::from_u128(900)),
            service: Some("Secrétariat".into()),
            suite: suite.into(),
            traite_le: traite.then(|| Utc.with_ymd_and_hms(2026, 12, 1, 9, 30, 0).unwrap()),
            envoi_mode: None,
            recommande_numero: None,
            ar_document_id: None,
            ar_recu_le: None,
        }
    }

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": 200, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../contrat/mobile/courrier_personnel/{nom}.json"
        ));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        verifier(
            "mon_courrier",
            "GET /documents/courrier/mon",
            serde_json::to_value(vec![
                courrier(1, "a_traiter", false),
                courrier(2, "a_traiter", false),
            ])
            .unwrap(),
        );
        verifier(
            "en_retard",
            "GET /documents/courrier/en-retard",
            serde_json::to_value(vec![courrier(3, "a_traiter", false)]).unwrap(),
        );
        verifier(
            "suite",
            "POST /documents/courrier/{id}/suite",
            serde_json::to_value(courrier(1, "traite", true)).unwrap(),
        );
    }
}
