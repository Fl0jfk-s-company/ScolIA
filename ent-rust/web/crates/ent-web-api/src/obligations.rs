//! Contrôle d'honorabilité et listes aux mairies : routes `/obligations…` d'`ent-api`. Le serveur décide de tout.

use chrono::NaiveDate;
use ent_types::obligations::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn honorabilite_adultes(&self) -> Result<Vec<AdulteHonorabiliteDto>, ApiError> {
        self.appel(Methode::Get, "/obligations/honorabilite", None)
            .await
    }

    pub async fn honorabilite_verifier(
        &self,
        b: &VerificationHonorabiliteBody,
    ) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/honorabilite", Some(corps(b)?))
            .await
    }

    pub async fn honorabilite_reglage(&self) -> Result<ReglageHonorabiliteDto, ApiError> {
        self.appel(Methode::Get, "/obligations/honorabilite/reglages", None)
            .await
    }

    pub async fn honorabilite_regler(&self, r: &ReglageHonorabiliteDto) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/honorabilite/reglages", Some(corps(r)?))
            .await
    }

    pub async fn honorabilite_ajouter_adulte(&self, b: &NouvelAdulteBody) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/honorabilite/adultes", Some(corps(b)?))
            .await
    }

    pub async fn honorabilite_retirer_adulte(&self, id: Uuid) -> Result<(), ApiError> {
        self.obligations_envoyer(
            &format!("/obligations/honorabilite/adultes/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn mairie_liste(
        &self,
        nature: &str,
        periode: NaiveDate,
    ) -> Result<ListeMairieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/obligations/mairie?nature={nature}&periode={periode}"),
            None,
        )
        .await
    }

    pub async fn mairie_noter_envoi(&self, b: &EnvoiMairieBody) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/mairie/envois", Some(corps(b)?))
            .await
    }

    pub async fn envoi_ddfip(&self, exercice: Uuid) -> Result<EnvoiDdfipDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/obligations/comptes-ddfip/{exercice}"),
            None,
        )
        .await
    }

    pub async fn noter_envoi_ddfip(
        &self,
        exercice: Uuid,
        b: &NoterEnvoiDdfipBody,
    ) -> Result<(), ApiError> {
        self.obligations_envoyer(
            &format!("/obligations/comptes-ddfip/{exercice}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn accessibilite_registres(&self) -> Result<Vec<RegistreAccessibiliteDto>, ApiError> {
        self.appel(Methode::Get, "/obligations/accessibilite", None)
            .await
    }

    pub async fn accessibilite_creer(&self, b: &NouveauRegistreBody) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/accessibilite", Some(corps(b)?))
            .await
    }

    pub async fn accessibilite_saisir(
        &self,
        registre: Uuid,
        b: &RubriqueAccessibiliteBody,
    ) -> Result<(), ApiError> {
        self.obligations_envoyer(
            &format!("/obligations/accessibilite/{registre}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn accessibilite_retirer(&self, registre: Uuid) -> Result<(), ApiError> {
        self.obligations_envoyer(
            &format!("/obligations/accessibilite/{registre}/retrait"),
            None,
        )
        .await
    }

    pub async fn accessibilite_pdf(
        &self,
        registre: Uuid,
    ) -> Result<FichierObligationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/obligations/accessibilite/{registre}/registre.pdf"),
            None,
        )
        .await
    }

    pub async fn professions(&self, recherche: &str) -> Result<ListePcsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/obligations/professions?q={}",
                crate::communication::encoder_requete(recherche)
            ),
            None,
        )
        .await
    }

    pub async fn profession_saisir(&self, b: &SaisiePcsBody) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/professions", Some(corps(b)?))
            .await
    }

    pub async fn professions_export(&self) -> Result<FichierObligationDto, ApiError> {
        self.appel(Methode::Get, "/obligations/professions/export.csv", None)
            .await
    }

    pub async fn constats_effectifs(&self) -> Result<Vec<ConstatResumeDto>, ApiError> {
        self.appel(Methode::Get, "/obligations/effectifs", None)
            .await
    }

    pub async fn constat_effectifs(&self, id: Uuid) -> Result<ConstatDto, ApiError> {
        self.appel(Methode::Get, &format!("/obligations/effectifs/{id}"), None)
            .await
    }

    pub async fn constat_figer(&self, b: &NouveauConstatBody) -> Result<(), ApiError> {
        self.obligations_envoyer("/obligations/effectifs", Some(corps(b)?))
            .await
    }

    async fn obligations_envoyer(
        &self,
        chemin: &str,
        b: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, b).await?;
        Ok(())
    }
}
