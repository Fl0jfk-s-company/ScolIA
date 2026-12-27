//! Socle 50 : photos de classe et liste de l'ATSEM.

use ent_types::ecole::{ClasseAtsemDto, ElevePhotoClasseDto, PhotoClasseDto, PhotoClasseSaisieDto};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Image d'une photo de classe ; `eleve` pour la lecture par sa famille.
pub fn lien_photo_classe(photo: Uuid, eleve: Option<Uuid>) -> String {
    let base = format!("{PREFIXE_RELAIS}/ecoles/photos/{photo}/contenu");
    match eleve {
        Some(e) => format!("{base}?eleve={e}"),
        None => base,
    }
}

impl ApiClient {
    pub async fn classes_atsem(&self) -> Result<Vec<ClasseAtsemDto>, ApiError> {
        self.appel(Methode::Get, "/ecoles/atsem/classes", None)
            .await
    }

    pub async fn eleves_photo_classe(
        &self,
        classe: Uuid,
    ) -> Result<Vec<ElevePhotoClasseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/classes/{classe}/photos/eleves"),
            None,
        )
        .await
    }

    pub async fn photos_classe(&self, classe: Uuid) -> Result<Vec<PhotoClasseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/classes/{classe}/photos"),
            None,
        )
        .await
    }

    pub async fn publier_photo_classe(
        &self,
        classe: Uuid,
        saisie: &PhotoClasseSaisieDto,
    ) -> Result<PhotoClasseDto, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Invalide(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/ecoles/classes/{classe}/photos"),
            Some(corps),
        )
        .await
    }

    pub async fn photos_classe_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<PhotoClasseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/famille/photos/{eleve}"),
            None,
        )
        .await
    }

    pub async fn retirer_photo_classe(&self, photo: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ecoles/photos/{photo}/retirer"),
            None,
        )
        .await
    }
}
