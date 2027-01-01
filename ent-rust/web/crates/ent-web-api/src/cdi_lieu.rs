//! Le CDI comme lieu (socle 45, lot BIB6) : routes `/cdi/lieu/*` d'`ent-api`. Les règles d'accueil sont jugées par le serveur.

use chrono::NaiveDate;
use ent_types::cdi_lieu::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cdi_journee(&self, jour: NaiveDate) -> Result<JourneeCdiDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/lieu/journee?jour={jour}"),
            None,
        )
        .await
    }

    pub async fn cdi_frequentation(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<FrequentationCdiDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/cdi/lieu/frequentation?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn cdi_reglage_non_arrives(&self) -> Result<ReglageNonArrivesDto, ApiError> {
        self.appel(Methode::Get, "/cdi/lieu/reglage-non-arrives", None)
            .await
    }

    pub async fn cdi_reglage_non_arrives_poser(
        &self,
        r: &ReglageNonArrivesDto,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Post, "/cdi/lieu/reglage-non-arrives", corps(r)?)
            .await
    }

    pub async fn cdi_creneaux(&self) -> Result<Vec<CreneauCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/lieu/creneaux", None).await
    }

    pub async fn cdi_ajouter_creneau(
        &self,
        n: &NouveauCreneauCdi,
    ) -> Result<CreneauCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/lieu/creneaux", corps(n)?)
            .await
    }

    pub async fn cdi_retirer_creneau(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/lieu/creneaux/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_fermer(&self, n: &NouvelleFermetureCdi) -> Result<FermetureCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/lieu/fermetures", corps(n)?)
            .await
    }

    pub async fn cdi_declarer_responsable(
        &self,
        d: &DeclarerResponsableCdi,
    ) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/cdi/lieu/responsables", corps(d)?)
            .await
    }

    pub async fn cdi_retirer_responsable(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/lieu/responsables/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_annuler_fermeture(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/lieu/fermetures/{id}/annulation"),
            None,
        )
        .await
    }

    pub async fn cdi_ajouter_venues(
        &self,
        n: &NouvelleVenueCdi,
    ) -> Result<Vec<VenueCdiDto>, ApiError> {
        self.appel(Methode::Post, "/cdi/lieu/venues", corps(n)?)
            .await
    }

    pub async fn cdi_pointer_venue(&self, id: Uuid, p: &PointageVenueCdi) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/lieu/venues/{id}/pointage"),
            corps(p)?,
        )
        .await
    }

    pub async fn cdi_pertes(&self) -> Result<Vec<PerteCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/pertes", None).await
    }

    pub async fn cdi_constater_perte(&self, n: &NouvellePerteCdi) -> Result<PerteCdiDto, ApiError> {
        self.appel(Methode::Post, "/cdi/pertes", corps(n)?).await
    }

    /// `POST /cdi/pertes/{id}/somme`.
    pub async fn cdi_somme_perte(&self, id: Uuid, d: &SommePerteCdiDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/pertes/{id}/somme"),
            Some(serde_json::json!(d)),
        )
        .await
    }

    /// `GET /cdi/bareme`.
    pub async fn cdi_bareme(&self) -> Result<BaremeCdiDto, ApiError> {
        self.appel(Methode::Get, "/cdi/bareme", None).await
    }

    /// `PUT /cdi/bareme`.
    pub async fn cdi_regler_bareme(&self, d: &BaremeCdiDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/cdi/bareme", Some(serde_json::json!(d)))
            .await
    }

    /// Porte le barème en vigueur à l'ordre du jour d'une séance.
    pub async fn cdi_inscrire_bareme(&self, seance: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/bareme/seances/{seance}"),
            None,
        )
        .await
    }

    pub async fn cdi_clore_perte(&self, id: Uuid, i: &IssuePerteCdi) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &format!("/cdi/pertes/{id}/issue"), corps(i)?)
            .await
    }

    pub async fn cdi_mes_places(&self) -> Result<Vec<PlaceCdiDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/places", None).await
    }

    pub async fn cdi_reserver_place(&self, d: &ReserverPlaceDto) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/cdi/moi/places", corps(d)?)
            .await
            .map(|_| ())
    }

    pub async fn cdi_annuler_place(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/cdi/moi/places/{id}/annulation"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }
}
