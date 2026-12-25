//! Socle 27, palier G12 : effacements accordés et accès après la sortie d'un élève.

use ent_types::rgpd_effacement::*;
use ent_types::sortie_acces::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /rgpd/demandes/{id}/effacement` : ce qui peut être effacé, ce qui l'a été, ce qui se conserve.
    pub async fn rgpd_effacement(&self, demande: Uuid) -> Result<EffacementVueDto, ApiError> {
        let uri = format!("/rgpd/demandes/{demande}/effacement");
        self.appel(Methode::Get, &uri, None).await
    }

    /// `POST /rgpd/demandes/{id}/effacement` : préparer, sans rien effacer.
    pub async fn rgpd_effacement_preparer(
        &self,
        demande: Uuid,
        b: &PreparerEffacementReq,
    ) -> Result<EffacementVueDto, ApiError> {
        let uri = format!("/rgpd/demandes/{demande}/effacement");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `POST /rgpd/demandes/{id}/effacement/validation` : une autre personne valide, l'effacement est définitif.
    pub async fn rgpd_effacement_valider(
        &self,
        demande: Uuid,
    ) -> Result<EffacementVueDto, ApiError> {
        let uri = format!("/rgpd/demandes/{demande}/effacement/validation");
        self.appel(Methode::Post, &uri, None).await
    }

    /// `POST /rgpd/demandes/{id}/effacement/annulation`.
    pub async fn rgpd_effacement_annuler(
        &self,
        demande: Uuid,
        b: &AnnulerEffacementReq,
    ) -> Result<EffacementVueDto, ApiError> {
        let uri = format!("/rgpd/demandes/{demande}/effacement/annulation");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }

    /// `GET /conservation/sorties` : réglage de l'établissement et élèves partis.
    pub async fn sorties_acces(&self) -> Result<SortiesAccesDto, ApiError> {
        self.appel(Methode::Get, "/conservation/sorties", None)
            .await
    }

    /// `PUT /conservation/sorties/reglage`.
    pub async fn sorties_acces_regler(
        &self,
        b: &ReglageSortieDto,
    ) -> Result<ReglageSortieDto, ApiError> {
        self.appel(Methode::Put, "/conservation/sorties/reglage", corps(b)?)
            .await
    }

    /// `POST /conservation/sorties/{eleve}/dates`.
    pub async fn sorties_acces_dates(
        &self,
        eleve: Uuid,
        b: &ChoisirDatesSortieReq,
    ) -> Result<SortiesAccesDto, ApiError> {
        let uri = format!("/conservation/sorties/{eleve}/dates");
        self.appel(Methode::Post, &uri, corps(b)?).await
    }
}
