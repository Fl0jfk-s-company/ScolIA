//! Lettres d'activation et séances en classe (socle 28, MS6). Routes d'`ent-api/src/activation_lettre.rs`.

use ent_types::activation_lettre::*;
use serde::Serialize;
use uuid::Uuid;

use crate::transport::envoyer_octets_post;
use crate::{ApiClient, ApiError, Methode};

const LETTRES: &str = "/mise-en-service/lettres";
const SEANCES: &str = "/mise-en-service/seances";

fn corps<T: Serialize>(b: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(b)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// Public : le code de la lettre, et celui du tableau si la personne est en classe.
    pub async fn lettre_saisir(&self, b: &SaisirLettre) -> Result<SuiteLettre, ApiError> {
        self.appel(Methode::Post, "/activation/lettre", corps(b)?)
            .await
    }

    /// Public : le code reçu par SMS ou par courriel.
    pub async fn lettre_confirmer(&self, b: &ConfirmerLettre) -> Result<SuiteLettre, ApiError> {
        self.appel(Methode::Post, "/activation/lettre/confirmer", corps(b)?)
            .await
    }

    pub async fn lettres_vue(&self) -> Result<LettresVue, ApiError> {
        self.appel(Methode::Get, LETTRES, None).await
    }

    /// Octets du PDF. Chaque impression crée de nouveaux codes.
    pub async fn lettres_imprimer(&self, b: &ImprimerLettres) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            envoyer_octets_post(&self.url(LETTRES), self.auth(), corps(b)?).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn seances_activation(&self) -> Result<Vec<ClasseSeance>, ApiError> {
        self.appel(Methode::Get, SEANCES, None).await
    }

    pub async fn seance_activation_ouvrir(&self, classe: Uuid) -> Result<SeanceOuverte, ApiError> {
        self.appel(
            Methode::Post,
            SEANCES,
            corps(&OuvrirSeance { classe_id: classe })?,
        )
        .await
    }

    pub async fn seance_activation_fermer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("{SEANCES}/{id}"), None)
            .await
    }
}
