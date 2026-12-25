//! Alertes de suivi (socle 12, lot AS9b) : routes `/assiduite/alertes-suivi*` d'`ent-api`. Le serveur décide des droits
//! (`assiduite.suivre`) ; une alerte n'écrit jamais à la famille et ne crée aucun signalement.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Issues d'une alerte (code, libellé), liste fermée.
pub const ISSUES_ALERTE_SUIVI: [(&str, &str); 4] = [
    ("entretien_prevu", "Entretien prévu"),
    ("famille_contactee", "Famille contactée"),
    ("dossier_ouvert", "Dossier annuel ouvert"),
    ("sans_suite", "Sans suite"),
];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AlerteSuivi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature: String,
    pub libelle: String,
    pub mois: NaiveDate,
    pub valeur: i32,
    pub seuil: i32,
    pub etat: String,
    pub issue_code: Option<String>,
    pub issue_libelle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanRecalculAlertes {
    pub creees_ou_mises_a_jour: u64,
    pub rendues_caduques: u64,
}

/// Adresse de l'export d'un signalement (`csv` ou `pdf`) : un lien de téléchargement, jamais d'appel JSON.
pub fn adresse_export_signalement(signalement: Uuid, format: &str) -> String {
    format!(
        "{}/vs/signalements/{signalement}/export.{format}",
        crate::PREFIXE_RELAIS
    )
}

impl ApiClient {
    /// `POST /assiduite/alertes-suivi/recalcul?mois=` : recalcule (idempotent) les alertes du mois.
    pub async fn alertes_suivi_recalculer(
        &self,
        mois: NaiveDate,
    ) -> Result<BilanRecalculAlertes, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/assiduite/alertes-suivi/recalcul?mois={mois}"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /assiduite/alertes-suivi?mois=&ouvertes=` : alertes du mois.
    pub async fn alertes_suivi(
        &self,
        mois: NaiveDate,
        ouvertes: bool,
    ) -> Result<Vec<AlerteSuivi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/alertes-suivi?mois={mois}&ouvertes={ouvertes}"),
            None,
        )
        .await
    }

    /// `POST /assiduite/alertes-suivi/{id}/traitement` : traite l'alerte avec une issue de la liste fermée.
    pub async fn alerte_suivi_traiter(&self, id: Uuid, issue: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/assiduite/alertes-suivi/{id}/traitement"),
                Some(serde_json::json!({ "issue": issue })),
            )
            .await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adresses_et_issues() {
        let id = Uuid::nil();
        assert_eq!(
            adresse_export_signalement(id, "pdf"),
            "/web/api/vs/signalements/00000000-0000-0000-0000-000000000000/export.pdf"
        );
        assert_eq!(ISSUES_ALERTE_SUIVI.len(), 4);
    }
}
