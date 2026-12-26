//! Ateliers à inscription (socle 10, T14 : EDT-209, 210). Routes de `ent-api/src/edt_ateliers.rs`.
//! Les droits (`edt.choix_eleves`, élève, responsable) sont décidés par le serveur.

use ent_types::edt_ateliers::{
    AffectationAtelierBody, BilanRepartitionDto, CampagneAtelierDto, DetailCampagneAtelierDto,
    MaCampagneAtelierDto, NouvelAtelierBody, NouvelleCampagneAtelierBody, VoeuxAtelierBody,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/edt/ateliers-inscription";

impl ApiClient {
    async fn atelier_ecrire(
        &self,
        methode: Methode,
        chemin: String,
        corps: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(methode, &chemin, corps).await?;
        Ok(())
    }

    /// `GET /edt/ateliers-inscription/campagnes`.
    pub async fn ateliers_campagnes(&self) -> Result<Vec<CampagneAtelierDto>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/campagnes"), None)
            .await
    }

    /// `POST /edt/ateliers-inscription/campagnes`.
    pub async fn ateliers_creer_campagne(
        &self,
        b: &NouvelleCampagneAtelierBody,
    ) -> Result<CampagneAtelierDto, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/campagnes"), Some(json!(b)))
            .await
    }

    /// `GET /edt/ateliers-inscription/campagnes/{id}`.
    pub async fn ateliers_campagne(&self, id: Uuid) -> Result<DetailCampagneAtelierDto, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/campagnes/{id}"), None)
            .await
    }

    pub async fn ateliers_ajouter(
        &self,
        campagne: Uuid,
        b: &NouvelAtelierBody,
    ) -> Result<(), ApiError> {
        self.atelier_ecrire(
            Methode::Post,
            format!("{BASE}/campagnes/{campagne}/ateliers"),
            Some(json!(b)),
        )
        .await
    }

    pub async fn ateliers_retirer(&self, atelier: Uuid) -> Result<(), ApiError> {
        self.atelier_ecrire(Methode::Delete, format!("{BASE}/ateliers/{atelier}"), None)
            .await
    }

    /// `etape` : `ouvrir`, `clore` ou `publier`.
    pub async fn ateliers_etape(&self, campagne: Uuid, etape: &str) -> Result<(), ApiError> {
        self.atelier_ecrire(
            Methode::Post,
            format!("{BASE}/campagnes/{campagne}/{etape}"),
            None,
        )
        .await
    }

    pub async fn ateliers_repartir(&self, campagne: Uuid) -> Result<BilanRepartitionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/campagnes/{campagne}/repartir"),
            None,
        )
        .await
    }

    pub async fn ateliers_affecter(
        &self,
        campagne: Uuid,
        b: &AffectationAtelierBody,
    ) -> Result<(), ApiError> {
        self.atelier_ecrire(
            Methode::Put,
            format!("{BASE}/campagnes/{campagne}/affectations"),
            Some(json!(b)),
        )
        .await
    }

    /// `GET /edt/ateliers-inscription/mes` : mes campagnes (ou celles d'un enfant).
    pub async fn ateliers_mes(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<MaCampagneAtelierDto>, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("{BASE}/mes?eleve_id={e}"),
            None => format!("{BASE}/mes"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn ateliers_saisir_voeux(
        &self,
        campagne: Uuid,
        b: &VoeuxAtelierBody,
    ) -> Result<(), ApiError> {
        self.atelier_ecrire(
            Methode::Put,
            format!("{BASE}/campagnes/{campagne}/voeux"),
            Some(json!(b)),
        )
        .await
    }
}
