//! Espace famille d'une sortie : routes d'`ent-api/src/voyages_familles.rs`.

use ent_types::voyages_familles::{
    GestionFamilleDto, InfoFamilleDto, PageFamilleDto, PieceDemandeeSaisieDto, ReponseFamilleDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};
use ent_types::cahier::FichierDepotBody;

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    async fn octets_famille(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// `GET /voyages/{id}/espace-famille` : page d'information, pièces demandées, réponses (organisateur).
    pub async fn voyage_espace_famille(&self, id: Uuid) -> Result<GestionFamilleDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/espace-famille"), None)
            .await
    }

    pub async fn voyage_info_famille_ecrire(
        &self,
        id: Uuid,
        info: &InfoFamilleDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages/{id}/espace-famille/information"),
            corps(info)?,
        )
        .await
    }

    pub async fn voyage_piece_demander(
        &self,
        id: Uuid,
        p: &PieceDemandeeSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/pieces-demandees"),
            corps(p)?,
        )
        .await
    }

    pub async fn voyage_piece_retirer(&self, id: Uuid, piece: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/pieces-demandees/{piece}/retrait"),
            None,
        )
        .await
    }

    pub async fn voyage_piece_deposee(&self, id: Uuid, depot: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_famille(&format!("/voyages/{id}/pieces-deposees/{depot}"))
            .await
    }

    /// `GET /voyages-familles/{id}` : la page de la famille.
    pub async fn voyage_page_famille(&self, id: Uuid) -> Result<PageFamilleDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages-familles/{id}"), None)
            .await
    }

    pub async fn voyage_famille_repondre(
        &self,
        id: Uuid,
        participant: Uuid,
        r: &ReponseFamilleDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages-familles/{id}/enfants/{participant}/reponse"),
            corps(r)?,
        )
        .await
    }

    pub async fn voyage_famille_deposer(
        &self,
        id: Uuid,
        participant: Uuid,
        piece: Uuid,
        fichier: &FichierDepotBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/voyages-familles/{id}/enfants/{participant}/pieces/{piece}"),
            corps(fichier)?,
        )
        .await
    }

    pub async fn voyage_famille_relire(
        &self,
        id: Uuid,
        participant: Uuid,
        piece: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        self.octets_famille(&format!(
            "/voyages-familles/{id}/enfants/{participant}/pieces/{piece}"
        ))
        .await
    }
}
