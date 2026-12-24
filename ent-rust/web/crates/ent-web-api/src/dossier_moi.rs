//! Service « mes coordonnées » (socle 4, lot A2) : routes `/dossier/moi/coordonnees…` d'`ent-api`. La
//! personne gère ses propres coordonnées ; le serveur contrôle la valeur, l'historique et les droits.

use ent_types::dossier::{
    CoordonneeBody, CoordonneeDto, CoordonneeRemplacementBody, CoordonneeRetraitBody,
    CoordonneeUsagesBody, CoordonneesDto, HistoriqueCoordonneeDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /dossier/moi/coordonnees` : mes coordonnées en vigueur.
    pub async fn mes_coordonnees(&self) -> Result<CoordonneesDto, ApiError> {
        self.appel(Methode::Get, "/dossier/moi/coordonnees", None)
            .await
    }

    /// `GET /dossier/moi/coordonnees/historique` : qui a changé quoi, jamais les valeurs.
    pub async fn mon_historique_coordonnees(
        &self,
    ) -> Result<Vec<HistoriqueCoordonneeDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/moi/coordonnees/historique", None)
            .await
    }

    /// `POST /dossier/moi/coordonnees` : ajoute une coordonnée.
    pub async fn ajouter_ma_coordonnee(
        &self,
        b: &CoordonneeBody,
    ) -> Result<CoordonneeDto, ApiError> {
        self.appel(Methode::Post, "/dossier/moi/coordonnees", Some(corps(b)?))
            .await
    }

    /// `PUT /dossier/moi/coordonnees/{id}` : nouvelle valeur (l'ancienne est conservée à l'historique).
    pub async fn remplacer_ma_coordonnee(
        &self,
        id: Uuid,
        b: &CoordonneeRemplacementBody,
    ) -> Result<CoordonneeDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/dossier/moi/coordonnees/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /dossier/moi/coordonnees/{id}/retirer` (204).
    pub async fn retirer_ma_coordonnee(
        &self,
        id: Uuid,
        b: &CoordonneeRetraitBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/dossier/moi/coordonnees/{id}/retirer"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /dossier/moi/coordonnees/{id}/usages` : à quoi sert cette coordonnée.
    pub async fn usages_ma_coordonnee(
        &self,
        id: Uuid,
        b: &CoordonneeUsagesBody,
    ) -> Result<CoordonneeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/moi/coordonnees/{id}/usages"),
            Some(corps(b)?),
        )
        .await
    }
}
