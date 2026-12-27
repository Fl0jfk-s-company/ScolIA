//! Astreinte technique (socle 44). Droits, horaires et délais : le serveur.

use ent_types::materiel_astreinte::*;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn materiel_astreinte_reglages(&self) -> Result<ReglagesAstreinteDto, ApiError> {
        self.appel(Methode::Get, "/materiel/astreintes/reglages", None)
            .await
    }

    pub async fn materiel_astreinte_reglages_definir(
        &self,
        r: &ReglagesAstreinteDto,
    ) -> Result<ReglagesAstreinteDto, ApiError> {
        let c = serde_json::to_value(r).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/materiel/astreintes/reglages", Some(c))
            .await
    }

    pub async fn materiel_astreintes(&self) -> Result<Vec<SemaineAstreinteDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/astreintes", None).await
    }

    pub async fn materiel_astreinte_agents(&self) -> Result<Vec<AgentChoixDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/astreintes/agents", None)
            .await
    }

    pub async fn materiel_astreinte_declarer(
        &self,
        agent: Uuid,
        debut: &str,
        fin: &str,
        telephone: &str,
        remplacer: bool,
    ) -> Result<SemaineAstreinteDto, ApiError> {
        let c = json!({ "agent_id": agent, "debut": debut, "fin": fin, "telephone_service": telephone, "remplacer": remplacer });
        self.appel(Methode::Post, "/materiel/astreintes", Some(c))
            .await
    }

    pub async fn materiel_consignes(&self) -> Result<ConsignesDto, ApiError> {
        self.appel(Methode::Get, "/materiel/astreintes/consignes", None)
            .await
    }

    pub async fn materiel_appels(&self) -> Result<Vec<AppelDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/astreintes/appels", None)
            .await
    }

    pub async fn materiel_accuser(&self, intervention: Uuid) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/interventions/{intervention}/accuser"),
            Some(json!({})),
        )
        .await
    }

    pub async fn materiel_astreinte_annuler(&self, id: Uuid) -> Result<Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/astreintes/{id}/annuler"),
            Some(json!({})),
        )
        .await
    }

    /// Demandes ouvertes au même endroit depuis sept jours (doublon probable).
    pub async fn materiel_similaires(&self, lieu: &str) -> Result<Vec<DemandeProcheDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/materiel/interventions/similaires?lieu={}",
                crate::voyages::encoder(lieu.trim())
            ),
            None,
        )
        .await
    }
}
