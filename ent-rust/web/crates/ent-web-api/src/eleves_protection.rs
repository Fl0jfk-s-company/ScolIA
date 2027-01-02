//! E7 — élève protégé, photos et coordonnées propres de l'élève. Routes `/eleves/*` d'`ent-api`.

use ent_types::eleve_protection::{
    AjouterCoordonneeBody, CodeBody, CoordonneeEleveDto, DecisionCoordonneeBody, DeposerPhotoBody,
    ElevesDto, LeveeResultatDto, LeverConfidentialiteBody, MesureConfidentialiteDto, MotifBody,
    PhotoDto, PoserConfidentialiteBody, VerificationEnvoyeeDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Adresse de l'image d'une photo (proposée ou validée), pour une balise `<img>`.
pub fn adresse_contenu_photo(photo: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/eleves/photos/{photo}/contenu")
}

impl ApiClient {
    pub async fn eleves_proteges(&self) -> Result<Vec<MesureConfidentialiteDto>, ApiError> {
        self.appel(Methode::Get, "/eleves/confidentialite", None)
            .await
    }

    pub async fn mesures_confidentialite(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<MesureConfidentialiteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/confidentialite"),
            None,
        )
        .await
    }

    /// Pose (`remplacer` faux) ou remplace la mesure en vigueur.
    pub async fn poser_confidentialite(
        &self,
        eleve: Uuid,
        b: &PoserConfidentialiteBody,
        remplacer: bool,
    ) -> Result<MesureConfidentialiteDto, ApiError> {
        let methode = if remplacer {
            Methode::Put
        } else {
            Methode::Post
        };
        self.appel(
            methode,
            &format!("/eleves/{eleve}/confidentialite"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn lever_confidentialite(
        &self,
        eleve: Uuid,
        motif_code: &str,
    ) -> Result<LeveeResultatDto, ApiError> {
        let b = LeverConfidentialiteBody {
            motif_code: motif_code.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/confidentialite/lever"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn photos_eleve(&self, eleve: Uuid) -> Result<Vec<PhotoDto>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/photos"), None)
            .await
    }

    pub async fn deposer_photo_eleve(
        &self,
        eleve: Uuid,
        b: &DeposerPhotoBody,
    ) -> Result<PhotoDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/photos"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn photos_a_valider(&self) -> Result<Vec<PhotoDto>, ApiError> {
        self.appel(Methode::Get, "/eleves/photos/a-valider", None)
            .await
    }

    pub async fn photos_manquantes(&self) -> Result<ElevesDto, ApiError> {
        self.appel(Methode::Get, "/eleves/photos/manquantes", None)
            .await
    }

    pub async fn valider_photo(&self, photo: Uuid) -> Result<PhotoDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/photos/{photo}/valider"),
            None,
        )
        .await
    }

    /// `rejeter` (photo proposée) ou `retirer` (photo validée), motif codé.
    pub async fn ecarter_photo(
        &self,
        photo: Uuid,
        rejeter: bool,
        motif_code: &str,
    ) -> Result<PhotoDto, ApiError> {
        let geste = if rejeter { "rejeter" } else { "retirer" };
        let b = MotifBody {
            motif_code: motif_code.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/photos/{photo}/{geste}"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn regler_refus_photo(&self, eleve: Uuid, refus: bool) -> Result<(), ApiError> {
        let methode = if refus {
            Methode::Post
        } else {
            Methode::Delete
        };
        self.appel::<()>(methode, &format!("/eleves/{eleve}/photo/refus"), None)
            .await
    }

    pub async fn ajouter_coordonnee(
        &self,
        eleve: Uuid,
        b: &AjouterCoordonneeBody,
    ) -> Result<CoordonneeEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/coordonnees"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /eleves/coordonnees/{coord}/usages` : remplace les usages d'une coordonnée active.
    pub async fn modifier_usages_coordonnee(
        &self,
        coordonnee: Uuid,
        usages: Vec<String>,
    ) -> Result<CoordonneeEleveDto, ApiError> {
        let b = ent_types::eleve_protection::UsagesBody { usages };
        self.appel(
            Methode::Post,
            &format!("/eleves/coordonnees/{coordonnee}/usages"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn decider_coordonnee(
        &self,
        coordonnee: Uuid,
        accepter: bool,
        motif_code: Option<&str>,
    ) -> Result<CoordonneeEleveDto, ApiError> {
        let b = DecisionCoordonneeBody {
            accepter,
            motif_code: motif_code.map(str::to_string),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/coordonnees/{coordonnee}/decision"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn envoyer_code_coordonnee(
        &self,
        coordonnee: Uuid,
    ) -> Result<VerificationEnvoyeeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/coordonnees/{coordonnee}/verification"),
            None,
        )
        .await
    }

    pub async fn verifier_coordonnee(
        &self,
        coordonnee: Uuid,
        code: &str,
    ) -> Result<CoordonneeEleveDto, ApiError> {
        let b = CodeBody {
            code: code.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/eleves/coordonnees/{coordonnee}/verifier"),
            Some(corps(&b)?),
        )
        .await
    }
}
