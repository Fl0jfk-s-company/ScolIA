//! Attestation de stage, semaines et accueil (socle 39, lot ST5).

use ent_types::stages::{CodeEnvoyeDto, SignerLienBody};
use ent_types::stages_attestation::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn lien(jeton: &str, suite: &str, etab: Option<Uuid>) -> String {
    let q = etab.map(|e| format!("?e={e}")).unwrap_or_default();
    format!("/suivi-stage/{jeton}/attestation{suite}{q}")
}

/// Le libellé d'une classe voyage dans l'adresse : tout ce qui n'est pas sûr est encodé.
fn encoder(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl ApiClient {
    async fn attestation_envoyer<T: serde::Serialize>(
        &self,
        chemin: &str,
        b: Option<&T>,
    ) -> Result<(), ApiError> {
        let b = b
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self.appel(Methode::Post, chemin, b).await?;
        Ok(())
    }

    pub async fn stages_attestation(&self, id: Uuid) -> Result<DossierAttestationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/attestation"),
            None,
        )
        .await
    }

    pub async fn stages_preparer_attestation(
        &self,
        id: Uuid,
        b: &PreparerAttestationBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(&format!("/stages/dossiers/{id}/attestation"), Some(b))
            .await
    }

    pub async fn stages_papier_attestation(
        &self,
        id: Uuid,
        b: &PapierAttestationBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(
            &format!("/stages/dossiers/{id}/attestation/papier"),
            Some(b),
        )
        .await
    }

    pub async fn stages_attestation_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/dossiers/{id}/attestation/pdf"))
            .await
    }

    pub async fn stages_contester_attestation(
        &self,
        id: Uuid,
        b: &ContesterAttestationBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(
            &format!("/stages/dossiers/{id}/attestation/contestations"),
            Some(b),
        )
        .await
    }

    pub async fn stages_traiter_contestation(
        &self,
        id: Uuid,
        contestation: Uuid,
        b: &TraiterContestationBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(
            &format!("/stages/dossiers/{id}/attestation/contestations/{contestation}/traitement"),
            Some(b),
        )
        .await
    }

    pub async fn stages_accueil_organismes(&self) -> Result<Vec<AccueilOrganismeDto>, ApiError> {
        self.appel(Methode::Get, "/stages/accueil-organismes", None)
            .await
    }

    pub async fn stages_classes_semaines(&self) -> Result<Vec<ClasseStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/semaines/classes", None)
            .await
    }

    pub async fn stages_semaines(&self, classe: &str) -> Result<SemainesClasseDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/semaines?classe={}", encoder(classe)),
            None,
        )
        .await
    }

    pub async fn stages_fixer_semaines(
        &self,
        classe: &str,
        b: &SemainesDuesBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(
            &format!("/stages/semaines?classe={}", encoder(classe)),
            Some(b),
        )
        .await
    }

    pub async fn stages_certifier_semaines(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.attestation_envoyer::<()>(
            &format!("/stages/semaines/eleves/{eleve}/certification"),
            None,
        )
        .await
    }

    pub async fn stages_mes_attestations(&self) -> Result<Vec<MonAttestationDto>, ApiError> {
        self.appel(Methode::Get, "/stages/mes-attestations", None)
            .await
    }

    pub async fn stages_avis_accueil_eleve(
        &self,
        id: Uuid,
        b: &AvisAccueilBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(&format!("/stages/mes-attestations/{id}/accueil"), Some(b))
            .await
    }

    pub async fn stages_lien_attestation(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<Option<LienAttestationDto>, ApiError> {
        self.appel(Methode::Get, &lien(jeton, "", etab), None).await
    }

    pub async fn stages_lien_attestation_pdf(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&lien(jeton, "/pdf", etab)).await
    }

    pub async fn stages_lien_attestation_code(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<CodeEnvoyeDto, ApiError> {
        self.appel(Methode::Post, &lien(jeton, "/code", etab), None)
            .await
    }

    pub async fn stages_lien_attestation_signer(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
        b: &SignerLienBody,
    ) -> Result<(), ApiError> {
        self.attestation_envoyer(&lien(jeton, "/signature", etab), Some(b))
            .await
    }
}
