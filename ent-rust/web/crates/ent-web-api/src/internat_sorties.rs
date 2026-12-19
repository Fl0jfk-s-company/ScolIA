//! Internat (socle 41, lot I3) : absences annoncées, sorties individuelles, liste de remise du
//! jour, contrôles de départ et de retour. Routes d'`ent-api/src/internat_sorties.rs`. Les droits,
//! le masquage des élèves protégés et le moteur d'autorisations sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::internat_sorties::{
    AbsenceDto, ControleDepartDto, ControleRetourDto, DecisionDto, ListeRemiseLigneDto,
    OppositionDto, SortieDecisionDto, SortieDto, SortieDuSoirDto, TrancheDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/absences/a-traiter` : annonces tardives, désaccords, blocages.
    pub async fn absences_internat_a_traiter(&self) -> Result<Vec<AbsenceDto>, ApiError> {
        self.appel(Methode::Get, "/internat/absences/a-traiter", None)
            .await
    }

    /// `POST /internat/absences/{id}/decision` (`accepter`, `refuser`, `regulariser`).
    pub async fn decider_absence_internat(
        &self,
        absence: Uuid,
        body: &DecisionDto,
    ) -> Result<AbsenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{absence}/decision"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/absences/{id}/arbitrage` : la direction tranche un désaccord.
    pub async fn trancher_absence_internat(
        &self,
        absence: Uuid,
        body: &TrancheDto,
    ) -> Result<AbsenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{absence}/arbitrage"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/absences/{id}/opposition`.
    pub async fn opposer_absence_internat(
        &self,
        absence: Uuid,
        body: &OppositionDto,
    ) -> Result<AbsenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{absence}/opposition"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/absences/{id}/depart` : départ contrôlé au portail.
    pub async fn depart_absence_internat(
        &self,
        absence: Uuid,
        body: &ControleDepartDto,
    ) -> Result<AbsenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{absence}/depart"),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /internat/sorties/a-traiter`.
    pub async fn sorties_internat_a_traiter(&self) -> Result<Vec<SortieDto>, ApiError> {
        self.appel(Methode::Get, "/internat/sorties/a-traiter", None)
            .await
    }

    /// `POST /internat/sorties/{id}/decision` (`autoriser`, `refuser`, `accepter_retard`,
    /// `refuser_retard`).
    pub async fn decider_sortie_internat(
        &self,
        sortie: Uuid,
        body: &SortieDecisionDto,
    ) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{sortie}/decision"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/arbitrage`.
    pub async fn trancher_sortie_internat(
        &self,
        sortie: Uuid,
        body: &TrancheDto,
    ) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{sortie}/arbitrage"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/depart`.
    pub async fn depart_sortie_internat(
        &self,
        sortie: Uuid,
        body: &ControleDepartDto,
    ) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{sortie}/depart"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/retour`.
    pub async fn retour_sortie_internat(&self, sortie: Uuid) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{sortie}/retour"),
            Some(corps(&ControleRetourDto::default())?),
        )
        .await
    }

    /// `GET /internat/departs/{jour}/remise` : qui part, qui peut le prendre, qui ne le peut pas.
    pub async fn liste_remise_internat(
        &self,
        jour: NaiveDate,
    ) -> Result<Vec<ListeRemiseLigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/departs/{jour}/remise"),
            None,
        )
        .await
    }

    /// `GET /internat/nuits/{nuit}/sorties-du-soir` : sorties courtes, élèves encore attendus.
    pub async fn sorties_du_soir_internat(
        &self,
        nuit: NaiveDate,
    ) -> Result<Vec<SortieDuSoirDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/nuits/{nuit}/sorties-du-soir"),
            None,
        )
        .await
    }
}
