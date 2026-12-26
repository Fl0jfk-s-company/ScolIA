//! Gestes d'ouverture du module santé (socle 34, lot S1) : routes `/sante/module/*` d'`ent-api/src/sante_s1.rs`.
//! Demande et activation d'un niveau, attestation du DPO, cercle de soins. Aucune donnée de santé ici ; les droits
//! (`sante.module.*`, `sante.cercle.gerer`) et les verrous (avis du DPO, cercle non vide) sont décidés par le serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AttestationSante {
    pub id: Uuid,
    pub niveau: String,
    pub avis: String,
    pub reference: String,
    pub avis_le: NaiveDate,
    pub atteste_le: DateTime<Utc>,
    pub revoquee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreCercleSante {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub retire_le: Option<DateTime<Utc>>,
    pub actif: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneJournalSante {
    pub action: String,
    pub motif: Option<String>,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EtatModuleSante {
    pub niveau: String,
    pub demande: Option<String>,
    pub attestation_en_vigueur: Option<Uuid>,
    pub attestations: Vec<AttestationSante>,
    pub cercle: Vec<MembreCercleSante>,
    pub cercle_vide: bool,
    pub mode_sans_infirmiere: bool,
    pub journal: Vec<LigneJournalSante>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DroitSanteParRole {
    pub role: String,
    pub droits: Vec<String>,
}

/// `GET /sante/module/dossier-dpo` : ce que le DPO lit pour rendre son avis (SAN-324).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierAvisDpoSante {
    pub donnees_n1: Vec<String>,
    pub jamais_en_n1: Vec<String>,
    pub matrice: Vec<DroitSanteParRole>,
    pub donnees_indirectes: Vec<String>,
    pub hebergement: String,
    pub garanties: Vec<String>,
}

impl ApiClient {
    pub async fn sante_module_etat(&self) -> Result<EtatModuleSante, ApiError> {
        self.appel(Methode::Get, "/sante/module/etat", None).await
    }

    pub async fn sante_module_demander(&self, niveau: &str) -> Result<EtatModuleSante, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/module/demande",
            Some(json!({ "niveau": niveau })),
        )
        .await
    }

    pub async fn sante_module_activer(&self, niveau: &str) -> Result<EtatModuleSante, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/module/activation",
            Some(json!({ "niveau": niveau })),
        )
        .await
    }

    pub async fn sante_module_desactiver(&self, motif: &str) -> Result<EtatModuleSante, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/module/desactivation",
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /sante/module/attestations` : l'avis écrit du DPO (`favorable` ou `defavorable`).
    pub async fn sante_module_attester(
        &self,
        niveau: &str,
        avis: &str,
        reference: &str,
        avis_le: NaiveDate,
    ) -> Result<AttestationSante, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/module/attestations",
            Some(
                json!({ "niveau": niveau, "avis": avis, "reference": reference, "avis_le": avis_le,
                         "document_id": null }),
            ),
        )
        .await
    }

    pub async fn sante_module_revoquer(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<EtatModuleSante, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/module/attestations/{id}/revocation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn sante_module_dossier_dpo(&self) -> Result<DossierAvisDpoSante, ApiError> {
        self.appel(Methode::Get, "/sante/module/dossier-dpo", None)
            .await
    }

    pub async fn sante_cercle_ajouter(
        &self,
        user_id: Uuid,
        fonction: &str,
        du: NaiveDate,
        au: Option<NaiveDate>,
    ) -> Result<MembreCercleSante, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/module/cercle",
            Some(json!({ "user_id": user_id, "fonction": fonction, "du": du, "au": au })),
        )
        .await
    }

    /// `POST /sante/module/cercle/{id}/retrait` (204).
    pub async fn sante_cercle_retirer(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/module/cercle/{id}/retrait"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
}
