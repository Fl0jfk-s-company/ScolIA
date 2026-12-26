//! Registre d'appel, statistiques d'assiduité et exports (socle 12, lot AS11b). Routes `/assiduite/registre*`,
//! `/assiduite/statistiques` et `/assiduite/eleves/{id}/export-employeur.csv` d'`ent-api` ; le serveur décide des droits
//! (consultation : vie scolaire, direction, secrétariat ; exports : direction et secrétariat, jamais le professeur).

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::communication::encoder_requete;
use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneRegistreAppel {
    pub jour: NaiveDate,
    #[serde(default)]
    pub heure_debut: Option<String>,
    #[serde(default)]
    pub heure_fin: Option<String>,
    pub classe: String,
    #[serde(default)]
    pub matiere: Option<String>,
    pub type_activite: String,
    pub etat_appel: String,
    pub eleve_nom: String,
    pub etat: String,
    #[serde(default)]
    pub minutes_retard: Option<i32>,
    #[serde(default)]
    pub lieu_code: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StatClasseAssiduite {
    pub classe: String,
    pub niveau: String,
    pub effectif: i64,
    pub demi_journees_classe: i64,
    pub demi_journees_absence: i64,
    pub dont_non_justifiees: i64,
    pub eleves_concernes: i64,
    #[serde(default)]
    pub taux: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StatNiveauAssiduite {
    pub niveau: String,
    pub effectif: i64,
    pub demi_journees_absence: i64,
    pub dont_non_justifiees: i64,
    #[serde(default)]
    pub taux: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StatJourAssiduite {
    pub jour_semaine: i32,
    pub matin: i64,
    pub apres_midi: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StatistiquesAssiduite {
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub classes: Vec<StatClasseAssiduite>,
    pub niveaux: Vec<StatNiveauAssiduite>,
    pub jours: Vec<StatJourAssiduite>,
    pub effectif: i64,
    pub demi_journees_absence: i64,
    pub dont_non_justifiees: i64,
    #[serde(default)]
    pub taux: Option<f64>,
}

/// Adresse de l'export CSV du registre d'une classe.
pub fn adresse_registre_csv(classe: &str, du: NaiveDate, au: NaiveDate) -> String {
    format!(
        "{}/assiduite/registre.csv?classe={}&du={du}&au={au}",
        crate::PREFIXE_RELAIS,
        encoder_requete(classe.trim())
    )
}

/// Adresse de l'export des absences d'un apprenti pour son employeur.
pub fn adresse_export_employeur(eleve: Uuid, du: NaiveDate, au: NaiveDate) -> String {
    format!(
        "{}/assiduite/eleves/{eleve}/export-employeur.csv?du={du}&au={au}",
        crate::PREFIXE_RELAIS
    )
}

impl ApiClient {
    /// `GET /assiduite/registre` : registre d'appel d'une classe, 31 jours au plus.
    pub async fn registre_appel(
        &self,
        classe: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<LigneRegistreAppel>, ApiError> {
        let chemin = format!(
            "/assiduite/registre?classe={}&du={du}&au={au}",
            encoder_requete(classe.trim())
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /assiduite/statistiques` : par classe, niveau et jour ; jamais un nom.
    pub async fn statistiques_assiduite(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<StatistiquesAssiduite, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/statistiques?du={du}&au={au}"),
            None,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_adresses_d_export_encodent_la_classe() {
        let d = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
        let f = NaiveDate::from_ymd_opt(2026, 12, 20).unwrap();
        assert_eq!(
            adresse_registre_csv("2nde 3", d, f),
            "/web/api/assiduite/registre.csv?classe=2nde%203&du=2026-12-01&au=2026-12-20"
        );
        assert!(adresse_export_employeur(Uuid::nil(), d, f)
            .ends_with("export-employeur.csv?du=2026-12-01&au=2026-12-20"));
    }
}
