//! Internat (socle 41, palier I5) : présents de nuit, exercices d'évacuation et de confinement,
//! obligations de l'année, fiche de nuit d'un interne. Routes d'`ent-api/src/internat_securite.rs`.
//! Le périmètre du demandeur et le masquage des élèves protégés sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::internat_securite::{
    ExerciceDto, ExerciceSaisieDto, ExercicesAFaireDto, FicheNuitDto, PresentsNuitDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /internat/securite/presents` : la liste des présents de nuit, horodatée.
    pub async fn presents_nuit_internat(&self) -> Result<PresentsNuitDto, ApiError> {
        self.appel(Methode::Get, "/internat/securite/presents", None)
            .await
    }

    /// `GET /internat/securite/exercices?du=&au=`.
    pub async fn exercices_internat(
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

    /// `POST /internat/securite/exercices` (ajout seul : une correction remplace une ligne).
    pub async fn enregistrer_exercice_internat(
        &self,
        body: &ExerciceSaisieDto,
    ) -> Result<ExerciceDto, ApiError> {
        let corps = serde_json::to_value(body).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/internat/securite/exercices", Some(corps))
            .await
    }

    /// `GET /internat/securite/exercices/a-faire`.
    pub async fn exercices_a_faire_internat(&self) -> Result<Vec<ExercicesAFaireDto>, ApiError> {
        self.appel(Methode::Get, "/internat/securite/exercices/a-faire", None)
            .await
    }

    /// `GET /internat/eleves/{id}/fiche-nuit` : numéros à joindre, personnes à ne pas laisser sortir.
    pub async fn fiche_nuit_internat(&self, eleve: Uuid) -> Result<FicheNuitDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/fiche-nuit"),
            None,
        )
        .await
    }
}
