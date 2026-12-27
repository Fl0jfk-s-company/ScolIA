//! Sorties et voyages (socle 42) : fin de campagne, attestations papier, désaccord déclaré, ordres de mission et
//! réunion d'information des parents. Aucune règle ici : le serveur décide des droits, des états et des refus.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::voyages::MatriceExigencesDto;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Un document d'adulte (ordre de mission, autorisation écrite) émis pour une sortie.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentAdulteDto {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_: String,
    pub nom: String,
    pub personne_id: Uuid,
    pub sha256: String,
    pub emis_le: DateTime<Utc>,
}

/// Réunion d'information des parents.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReunionDto {
    pub planifiee_le: DateTime<Utc>,
    pub lieu: String,
    pub modifie_le: DateTime<Utc>,
    pub version: i32,
}

impl ApiClient {
    /// `POST /voyages/{id}/campagne/clore` : ferme la campagne d'autorisations.
    pub async fn voyage_campagne_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/campagne/clore"),
            None,
        )
        .await
    }

    /// `POST /voyages/{id}/autorisations/attestations` : attestation en masse (`lignes` : participant, signataire).
    pub async fn voyage_attestations_papier(
        &self,
        id: Uuid,
        lignes: &[(Uuid, Uuid)],
        signee_le: NaiveDate,
        confirme: bool,
    ) -> Result<MatriceExigencesDto, ApiError> {
        let lignes: Vec<_> = lignes
            .iter()
            .map(|(p, s)| json!({ "participant_id": p, "signataire_personne_id": s }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/autorisations/attestations"),
            Some(json!({ "lignes": lignes, "signee_le": signee_le, "confirme": confirme })),
        )
        .await
    }

    /// `POST /voyages/{id}/desaccords` : déclare le désaccord d'un titulaire (l'élève est bloqué).
    pub async fn voyage_desaccord_declarer(
        &self,
        id: Uuid,
        participant: Uuid,
        titulaire: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/desaccords"),
            Some(json!({ "participant_id": participant, "titulaire_personne_id": titulaire })),
        )
        .await
    }

    /// `GET /voyages/{id}/ordres-mission`.
    pub async fn voyage_ordres_lister(&self, id: Uuid) -> Result<Vec<DocumentAdulteDto>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/ordres-mission"), None)
            .await
    }

    /// `POST /voyages/{id}/ordres-mission` : émet l'ordre de mission de chaque adulte.
    pub async fn voyage_ordres_emettre(
        &self,
        id: Uuid,
        prise_en_charge: Option<&str>,
    ) -> Result<Vec<DocumentAdulteDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/ordres-mission"),
            Some(json!({ "prise_en_charge": prise_en_charge })),
        )
        .await
    }

    /// `GET /voyages/{id}/ordres-mission/{did}` : PDF (droits contrôlés par le serveur).
    pub async fn voyage_ordre_lire(&self, id: Uuid, document: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/voyages/{id}/ordres-mission/{document}")),
            self.auth(),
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

    /// `GET /voyages/{id}/reunion` : `null` tant qu'aucune réunion n'est planifiée.
    pub async fn voyage_reunion(&self, id: Uuid) -> Result<Option<ReunionDto>, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/reunion"), None)
            .await
    }

    /// `POST /voyages/{id}/reunion` : planifie ou déplace la réunion.
    pub async fn voyage_reunion_planifier(
        &self,
        id: Uuid,
        planifiee_le: DateTime<Utc>,
        lieu: &str,
    ) -> Result<ReunionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/reunion"),
            Some(json!({ "planifiee_le": planifiee_le, "lieu": lieu })),
        )
        .await
    }
}
