//! Internat (socle 41, lot I4) : études et activités du soir (création, inscription, pointage, absence à l'étude).
//! Routes d'`ent-api/src/internat_vie.rs`. Le serveur décide des droits et des places ; l'absence à l'étude ouvre un fait de
//! liaison, jamais un nom d'autre élève dans un texte libre.

use chrono::NaiveDate;
use ent_types::internat_vie::{
    InscriptionTempsDto, LiaisonDto, PointageTempsDto, TempsDto, TempsSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/temps?du=&au=`.
    pub async fn internat_temps(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<TempsDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/temps?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /internat/temps` : crée une étude ou une activité.
    pub async fn internat_creer_temps(
        &self,
        saisie: &TempsSaisieDto,
    ) -> Result<TempsDto, ApiError> {
        self.appel(Methode::Post, "/internat/temps", Some(corps(saisie)?))
            .await
    }

    /// `POST /internat/temps/{id}/annulation`.
    pub async fn internat_annuler_temps(&self, id: Uuid) -> Result<TempsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/temps/{id}/annulation"),
            None,
        )
        .await
    }

    /// `POST /internat/temps/{id}/{inscription|desinscription}`.
    pub async fn internat_inscrire_temps(
        &self,
        id: Uuid,
        eleve: Uuid,
        inscrire: bool,
    ) -> Result<TempsDto, ApiError> {
        let geste = if inscrire {
            "inscription"
        } else {
            "desinscription"
        };
        self.appel(
            Methode::Post,
            &format!("/internat/temps/{id}/{geste}"),
            Some(corps(&InscriptionTempsDto { eleve_id: eleve })?),
        )
        .await
    }

    /// `POST /internat/temps/{id}/pointage` : `present` ou `absent`.
    pub async fn internat_pointer_temps(
        &self,
        id: Uuid,
        p: &PointageTempsDto,
    ) -> Result<TempsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/temps/{id}/pointage"),
            Some(corps(p)?),
        )
        .await
    }

    /// `POST /internat/temps/{id}/absence` : signale l'absence d'un inscrit à l'étude (fait de liaison).
    pub async fn internat_absence_etude(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<LiaisonDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/temps/{id}/absence"),
            Some(corps(&InscriptionTempsDto { eleve_id: eleve })?),
        )
        .await
    }
}
