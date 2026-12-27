//! Sécurité des locaux (socle 44, lot RM7) : routes `/materiel/securite/*` d'`ent-api`. Les droits sont vérifiés par le
//! serveur.

use ent_types::materiel_securite::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn securite_tableau(&self) -> Result<SecuTableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/securite/tableau", None)
            .await
    }

    pub async fn securite_controles(&self) -> Result<Vec<SecuControleDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/securite/controles", None)
            .await
    }

    pub async fn securite_prescriptions(&self) -> Result<Vec<SecuPrescriptionDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/securite/prescriptions", None)
            .await
    }

    pub async fn securite_registre(&self) -> Result<SecuRegistreDto, ApiError> {
        self.appel(Methode::Get, "/materiel/securite/registre", None)
            .await
    }

    pub async fn securite_responsables(&self) -> Result<Vec<SecuPersonneDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/securite/responsables", None)
            .await
    }

    pub async fn securite_dgi(&self) -> Result<Vec<SecuDgiDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/securite/dgi", None)
            .await
    }

    pub async fn securite_regler(&self, s: &SecuReglageDto) -> Result<SecuReglageDto, ApiError> {
        self.appel(Methode::Post, "/materiel/securite/reglage", Some(corps(s)?))
            .await
    }

    pub async fn securite_controle_creer(
        &self,
        s: &SecuControleSaisieDto,
    ) -> Result<SecuControleDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/securite/controles",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_commission_creer(
        &self,
        s: &SecuCommissionSaisieDto,
    ) -> Result<SecuCommissionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/securite/commissions",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_prescription_creer(
        &self,
        s: &SecuPrescriptionSaisieDto,
    ) -> Result<SecuPrescriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/securite/prescriptions",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_entree_creer(
        &self,
        s: &SecuEntreeSaisieDto,
    ) -> Result<SecuEntreeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/securite/registre/entrees",
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_dgi_signaler(
        &self,
        s: &SecuDgiSaisieDto,
    ) -> Result<SecuDgiDto, ApiError> {
        self.appel(Methode::Post, "/materiel/securite/dgi", Some(corps(s)?))
            .await
    }

    pub async fn securite_controle_modifier(
        &self,
        id: Uuid,
        s: &SecuControleModifDto,
    ) -> Result<SecuControleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/securite/controles/{id}"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_verifier(
        &self,
        id: Uuid,
        s: &SecuVerificationSaisieDto,
    ) -> Result<SecuVerificationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/securite/controles/{id}/verifications"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_prescription_lever(
        &self,
        id: Uuid,
        s: &SecuLeveeDto,
    ) -> Result<SecuPrescriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/securite/prescriptions/{id}/levee"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_entree_annuler(
        &self,
        id: Uuid,
        s: &SecuAnnulationDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/securite/registre/entrees/{id}/annuler"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn securite_dgi_suivre(&self, id: Uuid, s: &SecuDgiSuiviDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/securite/dgi/{id}/suivi"),
            Some(corps(s)?),
        )
        .await
    }
}
