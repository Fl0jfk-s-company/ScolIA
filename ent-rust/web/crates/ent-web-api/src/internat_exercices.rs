//! Internat (socle 41, lot I5) : exercices de sécurité (évacuation, confinement, alerte réelle). Routes d'`ent-api/src/internat_securite.rs`.
//! Le serveur décide des droits et du calcul des écarts ; l'écran n'enregistre que ce que l'acteur a constaté.

use chrono::NaiveDate;
use ent_types::internat_securite::{ExerciceDto, ExerciceSaisieDto, ExercicesAFaireDto};

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /internat/securite/exercices?du=&au=` : le registre des exercices.
    pub async fn internat_exercices(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ExerciceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/securite/exercices?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /internat/securite/exercices/a-faire` : ce qui reste à faire, par bâtiment.
    pub async fn internat_exercices_a_faire(&self) -> Result<Vec<ExercicesAFaireDto>, ApiError> {
        self.appel(Methode::Get, "/internat/securite/exercices/a-faire", None)
            .await
    }

    /// `POST /internat/securite/exercices` : enregistre un exercice.
    pub async fn internat_enregistrer_exercice(
        &self,
        saisie: &ExerciceSaisieDto,
    ) -> Result<ExerciceDto, ApiError> {
        let v = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/internat/securite/exercices", Some(v))
            .await
    }
}
