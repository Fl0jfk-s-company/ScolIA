//! Pilotage (socle 47, lots PI1 à PI4) : routes `/pilotage/*` d'`ent-api`. Droits `pilotage.lire` et `pilotage.parametrer`, seuils de
//! secret statistique et masquage sont décidés par le serveur ; ce client transporte. Une cellule masquée n'a aucun nombre dans la réponse.

use ent_types::pilotage::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /pilotage/indicateurs`.
    pub async fn pil_indicateurs(&self) -> Result<Vec<IndicateurDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/indicateurs", None)
            .await
    }

    /// `POST /pilotage/periodes` : ouvre (ou retrouve) une période.
    pub async fn pil_ouvrir_periode(&self, b: &OuvrirPeriodeBody) -> Result<PeriodeDto, ApiError> {
        self.appel(Methode::Post, "/pilotage/periodes", Some(corps(b)?))
            .await
    }

    /// `POST /pilotage/calculs` : demande de recalcul (droit `pilotage.parametrer`).
    pub async fn pil_recalculer(&self, b: &RecalculerBody) -> Result<CalculDto, ApiError> {
        self.appel(Methode::Post, "/pilotage/calculs", Some(corps(b)?))
            .await
    }

    /// `GET /pilotage/valeurs`.
    pub async fn pil_valeurs(&self, code: &str, periode: Uuid) -> Result<ValeursDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/valeurs?code={code}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /pilotage/comparaison` : la période et l'équivalente de l'an dernier.
    pub async fn pil_comparaison(
        &self,
        code: &str,
        periode: Uuid,
    ) -> Result<ComparaisonDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/comparaison?code={code}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /pilotage/tableau`.
    pub async fn pil_tableau(&self, profil: &str, periode: Uuid) -> Result<TableauDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/tableau?profil={profil}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /pilotage/epingles`.
    pub async fn pil_epingler(&self, code: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/pilotage/epingles",
            Some(corps(&EpingleBody { code: code.into() })?),
        )
        .await
    }

    /// `DELETE /pilotage/epingles/{code}`.
    pub async fn pil_desepingler(&self, code: &str) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/pilotage/epingles/{code}"), None)
            .await
    }

    /// `GET /pilotage/parametrage` (droit `pilotage.parametrer`).
    pub async fn pil_parametrage(&self) -> Result<Vec<ReglageIndicateurDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/parametrage", None)
            .await
    }

    /// `PUT /pilotage/indicateurs/{code}`.
    pub async fn pil_parametrer(
        &self,
        code: &str,
        b: &ParametrerIndicateurBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/indicateurs/{code}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /pilotage/modeles/{profil}`.
    pub async fn pil_modele(&self, profil: &str) -> Result<ModeleDto, ApiError> {
        self.appel(Methode::Get, &format!("/pilotage/modeles/{profil}"), None)
            .await
    }

    /// `PUT /pilotage/modeles/{profil}`.
    pub async fn pil_definir_modele(
        &self,
        profil: &str,
        b: &DefinirModeleBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/modeles/{profil}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `DELETE /pilotage/modeles/{profil}` : revient au modèle par défaut.
    pub async fn pil_reinitialiser_modele(&self, profil: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/pilotage/modeles/{profil}"),
            None,
        )
        .await
    }
}
