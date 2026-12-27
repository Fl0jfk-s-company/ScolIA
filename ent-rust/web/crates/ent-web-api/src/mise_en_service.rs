//! Mise en service (socle 28) : portes, modules, activation des comptes, contrat. Routes d'`ent-api/src/mise_en_service.rs`.

use ent_types::mise_en_service::*;
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/mise-en-service";

fn corps<T: Serialize>(b: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(b)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn mise_en_service(&self) -> Result<MiseEnServiceVue, ApiError> {
        self.appel(Methode::Get, BASE, None).await
    }

    pub async fn mise_en_service_regler(&self, b: &ReglageMiseEnService) -> Result<(), ApiError> {
        self.appel(Methode::Put, &format!("{BASE}/reglage"), corps(b)?)
            .await
    }

    pub async fn porte_changer(&self, porte: &str, b: &ChangerPorte) -> Result<(), ApiError> {
        self.appel(Methode::Put, &format!("{BASE}/portes/{porte}"), corps(b)?)
            .await
    }

    pub async fn porte_planifier(&self, porte: &str, b: &PlanifierPorte) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("{BASE}/portes/{porte}/date"),
            corps(b)?,
        )
        .await
    }

    pub async fn prerequis_declarer(
        &self,
        code: &str,
        b: &AttesterPrerequis,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Put, &format!("{BASE}/prerequis/{code}"), corps(b)?)
            .await
    }

    pub async fn etape_cocher(&self, code: &str, faite: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("{BASE}/etapes/{code}"),
            corps(&CocherEtape { faite })?,
        )
        .await
    }

    pub async fn essai_avis_envoyer(&self) -> Result<TestAvis, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/essai-avis"), None)
            .await
    }

    pub async fn essai_avis_repondre(&self, id: Uuid, recu: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("{BASE}/essai-avis/{id}"),
            corps(&CocherEtape { faite: recu })?,
        )
        .await
    }

    pub async fn mise_en_service_journal(&self) -> Result<Vec<LigneJournalMes>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/journal"), None)
            .await
    }

    pub async fn modules_etablissement(&self) -> Result<Vec<ModuleVue>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/modules"), None)
            .await
    }

    pub async fn module_regler(&self, code: &str, b: &ReglerModule) -> Result<(), ApiError> {
        self.appel(Methode::Put, &format!("{BASE}/modules/{code}"), corps(b)?)
            .await
    }

    pub async fn activation_suivi(&self) -> Result<SuiviActivation, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/activation"), None)
            .await
    }

    pub async fn guichet_chercher(&self, q: &str) -> Result<Vec<CompteGuichet>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "{BASE}/guichet?q={}",
                crate::communication::encoder_requete(q)
            ),
            None,
        )
        .await
    }

    pub async fn guichet_activer(
        &self,
        compte: Uuid,
        b: &ActiverGuichet,
    ) -> Result<LienGuichet, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/guichet/{compte}"),
            corps(b)?,
        )
        .await
    }

    pub async fn contrat_plateforme(&self) -> Result<ContratVue, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/contrat"), None)
            .await
    }
}
