//! Internat (socle 41, lot I1) : zones, chambres, lits et réglages de l'internat. Routes
//! d'`ent-api/src/internat.rs`. Le serveur décide des droits et des règles (public de la chambre,
//! fermeture, relogement) ; ce client n'en suppose aucune.

use ent_types::internat::{
    ChambreEtendueDto, ChambreSaisieDto, LitDto, NeutraliserLitDto, ParametresInternatDto,
    ParametresInternatModifDto, ZoneDto, ZoneModifDto, ZoneModifieeDto, ZoneSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/zones`.
    pub async fn zones_internat(&self) -> Result<Vec<ZoneDto>, ApiError> {
        self.appel(Methode::Get, "/internat/zones", None).await
    }

    /// `POST /internat/zones`.
    pub async fn creer_zone_internat(&self, body: &ZoneSaisieDto) -> Result<ZoneDto, ApiError> {
        self.appel(Methode::Post, "/internat/zones", Some(corps(body)?))
            .await
    }

    /// `PATCH /internat/zones/{id}` : libellé, public, fermeture ou réouverture. La réponse donne
    /// le nombre d'occupants à reloger si la zone ferme.
    pub async fn modifier_zone_internat(
        &self,
        zone: Uuid,
        body: &ZoneModifDto,
    ) -> Result<ZoneModifieeDto, ApiError> {
        self.appel(
            Methode::Patch,
            &format!("/internat/zones/{zone}"),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /internat/chambres`.
    pub async fn chambres_internat(&self) -> Result<Vec<ChambreEtendueDto>, ApiError> {
        self.appel(Methode::Get, "/internat/chambres", None).await
    }

    /// `POST /internat/chambres`.
    pub async fn creer_chambre_internat(
        &self,
        body: &ChambreSaisieDto,
    ) -> Result<ChambreEtendueDto, ApiError> {
        self.appel(Methode::Post, "/internat/chambres", Some(corps(body)?))
            .await
    }

    /// `PATCH /internat/chambres/{id}` : modifie, ferme ou retire une chambre.
    pub async fn modifier_chambre_internat(
        &self,
        id: Uuid,
        body: &ent_types::internat::ChambreModifDto,
    ) -> Result<ChambreEtendueDto, ApiError> {
        self.appel(
            Methode::Patch,
            &format!("/internat/chambres/{id}"),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /internat/chambres/{id}/lits`.
    pub async fn lits_internat(&self, chambre: Uuid) -> Result<Vec<LitDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/chambres/{chambre}/lits"),
            None,
        )
        .await
    }

    /// `PUT /internat/lits/{id}/neutralisation`.
    pub async fn neutraliser_lit_internat(
        &self,
        lit: Uuid,
        body: &NeutraliserLitDto,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/internat/lits/{lit}/neutralisation"),
                Some(corps(body)?),
            )
            .await?;
        Ok(())
    }

    /// `DELETE /internat/lits/{id}/neutralisation`.
    pub async fn retablir_lit_internat(&self, lit: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/internat/lits/{lit}/neutralisation"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `GET /internat/parametres`.
    pub async fn parametres_internat(&self) -> Result<ParametresInternatDto, ApiError> {
        self.appel(Methode::Get, "/internat/parametres", None).await
    }

    /// `PUT /internat/parametres`.
    pub async fn modifier_parametres_internat(
        &self,
        body: &ParametresInternatModifDto,
    ) -> Result<ParametresInternatDto, ApiError> {
        self.appel(Methode::Put, "/internat/parametres", Some(corps(body)?))
            .await
    }
}
