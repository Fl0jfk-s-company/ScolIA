//! Attestations (socle 22, lot C5) : routes `/competences/attestations*` et `/eleves/{id}/attestations`. Le serveur
//! décide de tout (droits, validité, journal).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct TypeAttestation {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub national: Option<String>,
    pub duree_validite_mois: Option<i16>,
    pub archive: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Attestation {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_id: Uuid,
    pub type_libelle: String,
    pub statut: String,
    pub obtenue_le: Option<NaiveDate>,
    pub valable_au: Option<NaiveDate>,
    pub reference_externe: Option<String>,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct ARenouveler {
    pub attestation_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub type_libelle: String,
    pub valable_au: NaiveDate,
    pub expiree: bool,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Manquante {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NouveauType {
    pub code: String,
    pub libelle: String,
    pub duree_validite_mois: Option<i16>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneSaisie {
    pub eleve_id: Uuid,
    pub statut: String,
    pub obtenue_le: Option<NaiveDate>,
    pub reference_externe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Saisie {
    pub type_id: Uuid,
    pub origine: Option<String>,
    pub lignes: Vec<LigneSaisie>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Correction {
    pub version: i32,
    pub statut: String,
    pub obtenue_le: Option<NaiveDate>,
    pub reference_externe: Option<String>,
    pub motif: String,
    pub renouvellement: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Annulation {
    pub version: i32,
    pub motif: String,
}

fn corps<T: Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn att_types(&self) -> Result<Vec<TypeAttestation>, ApiError> {
        self.appel(Methode::Get, "/competences/attestations/types", None)
            .await
    }

    pub async fn att_creer_type(&self, t: &NouveauType) -> Result<TypeAttestation, ApiError> {
        self.appel(Methode::Post, "/competences/attestations/types", corps(t)?)
            .await
    }

    pub async fn att_archiver_type(&self, id: Uuid) -> Result<TypeAttestation, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/competences/attestations/types/{id}/archive"),
            None,
        )
        .await
    }

    pub async fn att_saisir(&self, s: &Saisie) -> Result<Vec<Attestation>, ApiError> {
        self.appel(Methode::Post, "/competences/attestations", corps(s)?)
            .await
    }

    pub async fn att_manquantes(
        &self,
        type_id: Uuid,
        classe_id: Uuid,
    ) -> Result<Vec<Manquante>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/competences/attestations/manquantes?type_id={type_id}&classe_id={classe_id}"
            ),
            None,
        )
        .await
    }

    pub async fn att_a_renouveler(&self, dans_jours: i64) -> Result<Vec<ARenouveler>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/attestations/a-renouveler?dans_jours={dans_jours}"),
            None,
        )
        .await
    }

    pub async fn att_de_l_eleve(&self, eleve: Uuid) -> Result<Vec<Attestation>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/attestations"), None)
            .await
    }

    pub async fn att_corriger(&self, id: Uuid, c: &Correction) -> Result<Attestation, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/competences/attestations/{id}"),
            corps(c)?,
        )
        .await
    }

    pub async fn att_annuler(&self, id: Uuid, a: &Annulation) -> Result<Attestation, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/competences/attestations/{id}/annulation"),
            corps(a)?,
        )
        .await
    }
}
