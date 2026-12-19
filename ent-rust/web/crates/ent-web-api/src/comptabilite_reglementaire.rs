//! Réglementation comptable (socle 48, lot CG19) : routes `/comptabilite/reglementation/*`. Le serveur décide ; ce client transporte.

use ent_types::comptabilite_reglementaire::*;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /comptabilite/reglementation/parametres?date=AAAA-MM-JJ` : valeurs en vigueur à une date.
    pub async fn cg_parametres(&self, date: Option<&str>) -> Result<Vec<ParametreDto>, ApiError> {
        let u = match date.filter(|d| !d.is_empty()) {
            Some(d) => format!("/comptabilite/reglementation/parametres?date={d}"),
            None => "/comptabilite/reglementation/parametres".to_string(),
        };
        self.appel(Methode::Get, &u, None).await
    }

    /// `GET /comptabilite/reglementation/parametres/historique?cle=…`.
    pub async fn cg_parametre_historique(
        &self,
        cle: &str,
    ) -> Result<Vec<VersionParametreDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/reglementation/parametres/historique?cle={cle}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/reglementation/parametres` : nouvelle valeur datée.
    pub async fn cg_parametre_fixer(
        &self,
        b: &FixerParametreBody,
    ) -> Result<ParametreDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/reglementation/parametres",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/reglementation/initialiser` : valeurs de départ du catalogue.
    pub async fn cg_reglementation_initialiser(
        &self,
    ) -> Result<InitialisationReglementaireDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/reglementation/initialiser",
            None,
        )
        .await
    }

    /// `GET /comptabilite/reglementation/notes`.
    pub async fn cg_notes_version(&self) -> Result<Vec<NoteVersionDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/reglementation/notes", None)
            .await
    }

    /// `POST /comptabilite/reglementation/notes`.
    pub async fn cg_publier_note(&self, b: &PublierNoteBody) -> Result<NoteVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/reglementation/notes",
            Some(corps(b)?),
        )
        .await
    }
}
