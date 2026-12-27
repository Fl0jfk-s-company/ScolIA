//! Anniversaires : routes `/anniversaires` d'`ent-api`. Aucune date de naissance ne circule.

use ent_types::anniversaires::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `du` : « AAAA-MM-JJ », vide = aujourd'hui.
    pub async fn anniversaires(&self, du: &str, jours: u32) -> Result<AnniversairesDto, ApiError> {
        let du = if du.is_empty() {
            String::new()
        } else {
            format!("du={du}&")
        };
        self.appel(
            Methode::Get,
            &format!("/anniversaires?{du}jours={jours}"),
            None,
        )
        .await
    }

    pub async fn mon_anniversaire(&self) -> Result<MonAnniversaireDto, ApiError> {
        self.appel(Methode::Get, "/anniversaires/moi", None).await
    }

    pub async fn regler_mon_anniversaire(
        &self,
        date: Option<JourMoisBody>,
    ) -> Result<MonAnniversaireDto, ApiError> {
        match date {
            Some(d) => {
                self.appel(Methode::Put, "/anniversaires/moi", corps(&d)?)
                    .await
            }
            None => {
                self.appel(Methode::Delete, "/anniversaires/moi", None)
                    .await
            }
        }
    }

    /// `quoi` : « eleves » ou « agents ». `retirer = None` : lire seulement.
    pub async fn retrait_anniversaire(
        &self,
        quoi: &str,
        id: Uuid,
        retirer: Option<bool>,
    ) -> Result<RetraitAnniversaireDto, ApiError> {
        let methode = match retirer {
            None => Methode::Get,
            Some(true) => Methode::Put,
            Some(false) => Methode::Delete,
        };
        self.appel(
            methode,
            &format!("/anniversaires/retraits/{quoi}/{id}"),
            None,
        )
        .await
    }

    pub async fn importer_anniversaires(
        &self,
        b: &ImportAnniversairesBody,
    ) -> Result<ImportAnniversairesResultat, ApiError> {
        self.appel(Methode::Post, "/anniversaires/agents/import", corps(b)?)
            .await
    }
}
