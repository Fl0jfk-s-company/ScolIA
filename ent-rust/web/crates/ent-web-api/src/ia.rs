//! Socle 30 (assistant IA) : routes `/ia/*` d'`ent-api` ; types d'`ent-types::ia`.

use ent_types::ia::*;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /ia/etat` : l'assistant est-il actif, quelles tâches sont ouvertes (tout le personnel).
    pub async fn ia_etat(&self) -> Result<EtatIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/etat", None).await
    }

    /// `GET /ia/reglages`.
    pub async fn ia_reglages(&self) -> Result<ReglagesIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/reglages", None).await
    }

    /// `PUT /ia/reglages` (`ia.parametrer`).
    pub async fn ia_modifier_reglages(
        &self,
        b: &ModifReglagesIaBody,
    ) -> Result<ReglagesIaDto, ApiError> {
        self.appel(Methode::Put, "/ia/reglages", corps(b)?).await
    }

    /// `POST /ia/coupe-circuit` : coupe l'assistant tout de suite, sans rien effacer.
    pub async fn ia_coupe_circuit(&self) -> Result<ReglagesIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/coupe-circuit", None).await
    }

    /// `PUT /ia/taches-ouvertes` : ouvre ou ferme une tâche pour un profil.
    pub async fn ia_ouvrir_tache(&self, b: &OuvrirTacheIaBody) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/ia/taches-ouvertes", corps(b)?)
            .await
    }

    /// `GET /ia/fournisseur`.
    pub async fn ia_fournisseur(&self) -> Result<FournisseurIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/fournisseur", None).await
    }

    /// `PUT /ia/fournisseur` : branche ou coupe le fournisseur de l'établissement.
    pub async fn ia_regler_fournisseur(
        &self,
        b: &ReglerFournisseurIaBody,
    ) -> Result<FournisseurIaDto, ApiError> {
        self.appel(Methode::Put, "/ia/fournisseur", corps(b)?).await
    }

    /// `POST /ia/taches/{tache}` : lance une tâche ; la réponse n'est conservée nulle part.
    pub async fn ia_lancer_tache(
        &self,
        tache: &str,
        b: &DemandeTacheIaBody,
    ) -> Result<ReponseTacheIaDto, ApiError> {
        self.appel(Methode::Post, &format!("/ia/taches/{tache}"), corps(b)?)
            .await
    }
}
