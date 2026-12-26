//! Envois de documents par lot (socle 7, lot D7). Types d'`ent-types::documents_lots` ; le serveur décide de tout.

use ent_types::documents_acces::{AccesTemporaireDto, DemandeAccesDto, DossierControleDto};
use ent_types::documents_lots::{
    ApercuLotDto, CreationLotDto, DemandeLotDto, DetailLotDto, LotDto, TraitementLotDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

/// Adresse de l'archive des plis à poster (téléchargement par le navigateur avec le cookie de session).
pub fn lien_impression_envoi(id: Uuid, sans_compte: bool) -> String {
    format!("{PREFIXE_RELAIS}/documents/lots/{id}/impression?sans_compte={sans_compte}")
}

/// Adresse du PDF filigrané d'un accès temporaire.
pub fn lien_document_acces(acces: Uuid, document: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/documents/acces/{acces}/documents/{document}")
}

fn corps<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or_else(|_| json!({}))
}

impl ApiClient {
    pub async fn envoi_apercu(&self, d: &DemandeLotDto) -> Result<ApercuLotDto, ApiError> {
        self.appel(Methode::Post, "/documents/lots/apercu", Some(corps(d)))
            .await
    }

    pub async fn envoi_creer(&self, d: &DemandeLotDto) -> Result<CreationLotDto, ApiError> {
        self.appel(Methode::Post, "/documents/lots", Some(corps(d)))
            .await
    }

    pub async fn envois_documents(&self) -> Result<Vec<LotDto>, ApiError> {
        self.appel(Methode::Get, "/documents/lots", None).await
    }

    pub async fn envoi_detail(&self, id: Uuid) -> Result<DetailLotDto, ApiError> {
        self.appel(Methode::Get, &format!("/documents/lots/{id}"), None)
            .await
    }

    pub async fn envoi_traiter(&self, id: Uuid) -> Result<TraitementLotDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/documents/lots/{id}/traitement"),
            None,
        )
        .await
    }

    pub async fn envoi_annuler(&self, id: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/lots/{id}/annulation"),
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn acces_temporaires(&self) -> Result<Vec<AccesTemporaireDto>, ApiError> {
        self.appel(Methode::Get, "/documents/acces", None).await
    }

    pub async fn acces_ouvrir(&self, d: &DemandeAccesDto) -> Result<CreationLotDto, ApiError> {
        self.appel(Methode::Post, "/documents/acces", Some(corps(d)))
            .await
    }

    /// L'archive des documents choisis avec leur index : octets du fichier ZIP.
    pub async fn dossier_controle(&self, d: &DossierControleDto) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets_post(
            &self.url("/documents/dossier-controle"),
            self.auth(),
            Some(corps(d)),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn acces_clore(&self, id: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/documents/acces/{id}/cloture"),
                None,
            )
            .await?;
        Ok(())
    }
}
