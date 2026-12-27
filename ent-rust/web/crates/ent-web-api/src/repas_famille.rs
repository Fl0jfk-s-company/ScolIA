//! Repas d'un élève (socle 40, lot R4) : calendrier, réservations et prévenances. Routes d'`ent-api`
//! (`repas_famille.rs` et, pour les dispenses, le lot R0). Le serveur juge les droits et les heures limites.

use chrono::{NaiveDate, NaiveDateTime};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JourRepasDto {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    pub statut: String,
    pub explication: String,
    #[serde(default)]
    pub formule: Option<String>,
    pub peut_reserver: bool,
    #[serde(default)]
    pub reservation_id: Option<Uuid>,
    pub peut_annuler_reservation: bool,
    pub peut_prevenir: bool,
    #[serde(default)]
    pub dispense_id: Option<Uuid>,
    pub peut_reprendre: bool,
    #[serde(default)]
    pub limite: Option<NaiveDateTime>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatReservationDto {
    pub jour: NaiveDate,
    pub reservee: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

impl ApiClient {
    /// `GET /eleves/{id}/repas/calendrier?du=&au=`.
    pub async fn repas_calendrier(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<JourRepasDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/calendrier?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/repas/reservations`.
    pub async fn repas_reserver(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jours: &[NaiveDate],
    ) -> Result<Vec<ResultatReservationDto>, ApiError> {
        let corps = serde_json::json!({ "activite_id": activite_id, "jours": jours });
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/reservations"),
            Some(corps),
        )
        .await
    }

    /// `POST /eleves/{id}/repas/reservations/{reservation}/annuler`.
    pub async fn repas_reservation_annuler(
        &self,
        eleve: Uuid,
        reservation: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/reservations/{reservation}/annuler"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/repas/dispenses` : « il ne mangera pas ce jour-là ».
    pub async fn repas_prevenir_absence(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jour: NaiveDate,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "activite_id": activite_id, "jour": jour });
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/eleves/{eleve}/repas/dispenses"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// `POST /eleves/{id}/repas/dispenses/{dispense}/annuler` : « finalement il mange ».
    pub async fn repas_reprendre(&self, eleve: Uuid, dispense: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/eleves/{eleve}/repas/dispenses/{dispense}/annuler"),
                None,
            )
            .await?;
        Ok(())
    }
}
