//! Visites d'une journée et accès de secours (socle 6, lot P10, PRS-120 et PRS-125). Types d'`ent-types`.

use ent_types::personnels_temporaires::{
    ContenuVisiteDto, OuvrirSecoursBody, OuvrirVisiteBody, SecoursEtatDto, SecoursOuvertDto,
    SecoursOuvertLigneDto, VisiteDto, VisiteLectureDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// Toutes les visites pour qui les ouvre, celles qui le concernent pour un enseignant.
    pub async fn visites(&self) -> Result<Vec<VisiteDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/visites", None).await
    }

    pub async fn visite_ouvrir(&self, b: &OuvrirVisiteBody) -> Result<VisiteDto, ApiError> {
        self.appel(Methode::Post, "/personnels/visites", Some(json!(b)))
            .await
    }

    /// Un jour de plus, cinq au total.
    pub async fn visite_prolonger(&self, id: Uuid) -> Result<VisiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/visites/{id}/prolongation"),
            None,
        )
        .await
    }

    pub async fn visite_clore(&self, id: Uuid) -> Result<VisiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/visites/{id}/cloture"),
            None,
        )
        .await
    }

    /// Ce que le visiteur a lu.
    pub async fn visite_lectures(&self, id: Uuid) -> Result<Vec<VisiteLectureDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/visites/{id}/lectures"),
            None,
        )
        .await
    }

    /// Visites dont je suis le visiteur.
    pub async fn mes_visites(&self) -> Result<Vec<VisiteDto>, ApiError> {
        self.appel(Methode::Get, "/visites", None).await
    }

    /// `lecture` : `cahier`, `progression`, `edt` ou `liste_classe`. Chaque lecture est notée.
    pub async fn visite_lire(
        &self,
        id: Uuid,
        cours: Uuid,
        lecture: &str,
    ) -> Result<ContenuVisiteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/visites/{id}/cours/{cours}/{lecture}"),
            None,
        )
        .await
    }

    pub async fn secours_ouverts(&self) -> Result<Vec<SecoursOuvertLigneDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/acces-secours", None)
            .await
    }

    pub async fn secours_etat(&self, user: Uuid) -> Result<SecoursEtatDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/acces/{user}/secours"),
            None,
        )
        .await
    }

    /// Le code rendu ne sera plus jamais affiché.
    pub async fn secours_ouvrir(
        &self,
        user: Uuid,
        b: &OuvrirSecoursBody,
    ) -> Result<SecoursOuvertDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/acces/{user}/secours"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn secours_clore(&self, user: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/personnels/acces/{user}/secours"),
            None,
        )
        .await
    }
}
