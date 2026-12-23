//! Évaluations, lot V14 « cohabitation de l'an 1 » (socle 21, EVA-233 à EVA-237, CE-89) : dépôt des bulletins PDF du
//! logiciel tiers, rapprochement, contrôle puis distribution aux familles, bandeau « où sont les notes », export de
//! l'assiduité. Routes `/eva/v14/*` d'`ent-api/src/evaluations_v14.rs` ; types d'`ent-types::evaluations_v14`.
//! Les droits, les destinataires (relus à la distribution) et la règle « jamais distribué sans rapprochement » sont
//! décidés par le serveur.

use ent_types::evaluations_v14::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::communication::base64_encoder;
use crate::transport::envoyer_octets;
use crate::{ApiClient, ApiError, Methode};

/// Réponse de `GET /eva/v14/lots/{id}` (structure locale du serveur, non partagée dans `ent-types`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct LotDetailTiersDto {
    pub lot: LotTiersDto,
    pub bulletins: Vec<BulletinTiersDto>,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

fn resultat_octets(statut: u16, octets: Vec<u8>) -> Result<Vec<u8>, ApiError> {
    if (200..300).contains(&statut) {
        Ok(octets)
    } else {
        Err(ApiError::depuis_statut(
            statut,
            String::from_utf8_lossy(&octets).into_owned(),
        ))
    }
}

impl ApiClient {
    /// `GET /eva/v14/lots?periode_id=`.
    pub async fn eva14_lots(&self, periode: Uuid) -> Result<Vec<LotTiersDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v14/lots?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /eva/v14/lots` : ouvre un dépôt pour une période.
    pub async fn eva14_ouvrir_lot(&self, b: &OuvrirLotBody) -> Result<LotTiersDto, ApiError> {
        self.appel(Methode::Post, "/eva/v14/lots", corps(b)?).await
    }

    /// `GET /eva/v14/lots/{id}`.
    pub async fn eva14_lot(&self, id: Uuid) -> Result<LotDetailTiersDto, ApiError> {
        self.appel(Methode::Get, &format!("/eva/v14/lots/{id}"), None)
            .await
    }

    /// `POST /eva/v14/lots/{id}/fichiers` : dépose un bulletin PDF (base64) ; le serveur lit l'INE dans le nom.
    pub async fn eva14_deposer(
        &self,
        lot: Uuid,
        nom_fichier: &str,
        octets: &[u8],
    ) -> Result<BulletinTiersDto, ApiError> {
        let b = DeposerBulletinTiersBody {
            nom_fichier: nom_fichier.to_string(),
            contenu_base64: base64_encoder(octets),
            ine: None,
            nom: None,
            prenom: None,
            date_naissance: None,
        };
        self.appel(
            Methode::Post,
            &format!("/eva/v14/lots/{lot}/fichiers"),
            corps(&b)?,
        )
        .await
    }

    /// `GET /eva/v14/lots/{id}/controle` (EVA-246) : rien n'est écrit.
    pub async fn eva14_controle(&self, lot: Uuid) -> Result<RapportDistributionDto, ApiError> {
        self.appel(Methode::Get, &format!("/eva/v14/lots/{lot}/controle"), None)
            .await
    }

    /// `POST /eva/v14/lots/{id}/distribuer` (EVA-235) : destinataires relus et figés par le serveur.
    pub async fn eva14_distribuer(&self, lot: Uuid) -> Result<RapportDistributionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v14/lots/{lot}/distribuer"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /eva/v14/bulletins/{id}/rapprocher`.
    pub async fn eva14_rapprocher(
        &self,
        bulletin: Uuid,
        eleve_id: Uuid,
    ) -> Result<BulletinTiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v14/bulletins/{bulletin}/rapprocher"),
            corps(&RapprocherBulletinBody { eleve_id })?,
        )
        .await
    }

    /// `POST /eva/v14/bulletins/{id}/ecarter` (motif de 3 à 500 caractères).
    pub async fn eva14_ecarter(
        &self,
        bulletin: Uuid,
        motif: &str,
    ) -> Result<BulletinTiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v14/bulletins/{bulletin}/ecarter"),
            corps(&MotifBulletinTiersBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `POST /eva/v14/bulletins/{id}/retirer` (bulletin distribué, motif de 3 à 500 caractères).
    pub async fn eva14_retirer(
        &self,
        bulletin: Uuid,
        motif: &str,
    ) -> Result<BulletinTiersDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v14/bulletins/{bulletin}/retirer"),
            corps(&MotifBulletinTiersBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `GET /eva/v14/bulletins/{id}/apercu` : PDF avant rapprochement (consultation du personnel).
    pub async fn eva14_apercu(&self, bulletin: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = envoyer_octets(
            &self.url(&format!("/eva/v14/bulletins/{bulletin}/apercu")),
            self.auth(),
        )
        .await?;
        resultat_octets(statut, octets)
    }

    /// `GET /eva/v14/cohabitation` : bandeau « où sont les notes » (`None` si rien n'est réglé).
    pub async fn eva14_cohabitation(&self) -> Result<Option<CohabitationDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v14/cohabitation", None)
            .await
    }

    /// `PUT /eva/v14/cohabitation` (direction).
    pub async fn eva14_regler_cohabitation(
        &self,
        b: &ReglerCohabitationBody,
    ) -> Result<CohabitationDto, ApiError> {
        self.appel(Methode::Put, "/eva/v14/cohabitation", corps(b)?)
            .await
    }

    /// `GET /eva/v14/assiduite?periode_id=&classe_id=` : export JSON de l'assiduité pour le logiciel tiers.
    pub async fn eva14_assiduite(
        &self,
        periode: Uuid,
        classe: Uuid,
    ) -> Result<ExportAssiduiteTiersDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v14/assiduite?periode_id={periode}&classe_id={classe}"),
            None,
        )
        .await
    }
}
