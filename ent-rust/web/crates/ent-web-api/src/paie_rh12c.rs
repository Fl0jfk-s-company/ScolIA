//! Socle 49 (paie), RH12c : les routes `/paie/liaisons-absences*` et `/paie/periodes/{id}/apercu-calcul|calcul` d'`ent-api`, inchangées.

use ent_types::paie_rh::CalculPaieDto;
use ent_types::paie_rh12c::{ApercuPeriodeDto, LiaisonAbsenceDto};
use ent_types::paie_rh13a::RegleAbsenceDto;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paie/liaisons-absences` : les natures d'absence liées à un traitement de paie.
    pub async fn paie_liaisons_absence(&self) -> Result<Vec<LiaisonAbsenceDto>, ApiError> {
        self.appel(Methode::Get, "/paie/liaisons-absences", None)
            .await
    }

    /// `PUT /paie/liaisons-absences/{nature}` : lie (ou re-lie) une nature à un traitement.
    pub async fn paie_definir_liaison_absence(
        &self,
        nature: &str,
        traitement: &str,
    ) -> Result<LiaisonAbsenceDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/paie/liaisons-absences/{nature}"),
            Some(json!({ "traitement": traitement })),
        )
        .await
    }

    /// `GET /paie/periodes/{id}/apercu-calcul` : ce qui reste à traiter avant de calculer un mois arrêté.
    pub async fn paie_apercu_periode(&self, periode: Uuid) -> Result<ApercuPeriodeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/periodes/{periode}/apercu-calcul"),
            None,
        )
        .await
    }

    /// `POST /paie/periodes/{id}/calcul` : calcule la paie d'un mois arrêté.
    pub async fn paie_calculer_periode(&self, periode: Uuid) -> Result<CalculPaieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/periodes/{periode}/calcul"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /paie/regles-absences` : méthode de retenue et maintien de chaque nature d'absence.
    pub async fn paie_regles_absence(&self) -> Result<Vec<RegleAbsenceDto>, ApiError> {
        self.appel(Methode::Get, "/paie/regles-absences", None)
            .await
    }

    /// `PUT /paie/regles-absences/{nature}` : définit la règle d'une nature.
    pub async fn paie_definir_regle_absence(
        &self,
        nature: &str,
        methode_retenue: &str,
        maintien: &str,
    ) -> Result<RegleAbsenceDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/paie/regles-absences/{nature}"),
            Some(json!({ "methode_retenue": methode_retenue, "maintien": maintien })),
        )
        .await
    }
}
