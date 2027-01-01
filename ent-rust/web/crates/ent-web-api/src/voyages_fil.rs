//! Fil du voyage (journal destiné aux familles) : publication par l'équipe, lecture par les familles.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PhotoFilDto {
    pub id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PublicationFilDto {
    pub id: Uuid,
    #[serde(rename = "type")]
    pub type_: String,
    pub nature_point: Option<String>,
    pub texte: String,
    pub publiee_le: DateTime<Utc>,
    pub retiree: Option<bool>,
    #[serde(default)]
    pub photos: Vec<PhotoFilDto>,
    pub photos_masquees: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FilDto {
    pub actif: bool,
    pub ferme_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub publications: Vec<PublicationFilDto>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct FilFamilleDto {
    pub sortie_id: Uuid,
    #[serde(default)]
    pub publications: Vec<PublicationFilDto>,
}

/// Une publication ; la photo est facultative : (nom, contenu en base64, élèves visibles).
#[derive(Clone, Debug)]
pub struct NouvellePublication {
    pub type_: String,
    pub nature_point: Option<String>,
    pub texte: String,
    pub aucun_eleve_identifiable: bool,
    pub photo: Option<(String, String, Vec<Uuid>)>,
}

impl ApiClient {
    pub async fn voyage_fil(&self, id: Uuid) -> Result<FilDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/journal/publications"),
            None,
        )
        .await
    }

    pub async fn voyage_fil_activer(&self, id: Uuid) -> Result<FilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/journal/activer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn voyage_fil_fermer(&self, id: Uuid) -> Result<FilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/journal/fermer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn voyage_fil_publier(
        &self,
        id: Uuid,
        p: NouvellePublication,
    ) -> Result<PublicationFilDto, ApiError> {
        let photos: Vec<_> = p
            .photo
            .into_iter()
            .map(|(nom, base64, eleves)| json!({ "nom": nom, "base64": base64, "eleves": eleves }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/journal/publications"),
            Some(json!({
                "type": p.type_,
                "nature_point": p.nature_point,
                "texte": p.texte,
                "aucun_eleve_identifiable": p.aucun_eleve_identifiable,
                "photos": photos,
            })),
        )
        .await
    }

    pub async fn voyage_fil_retirer(&self, id: Uuid, publication: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/voyages/{id}/journal/publications/{publication}/retirer"),
            Some(json!({})),
        )
        .await
    }

    /// Prévient les familles des participants qu'une publication est à lire. Rend le nombre de comptes.
    pub async fn voyage_fil_prevenir(&self, id: Uuid, publication: Uuid) -> Result<u64, ApiError> {
        #[derive(serde::Deserialize)]
        struct R {
            comptes: u64,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/voyages/{id}/journal/publications/{publication}/prevenir"),
                Some(json!({})),
            )
            .await?;
        Ok(r.comptes)
    }

    pub async fn voyage_fil_famille(&self) -> Result<Vec<FilFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/voyages/journal-famille", None)
            .await
    }

    pub async fn voyage_fil_photo(&self, id: Uuid, photo: Uuid) -> Result<Vec<u8>, ApiError> {
        self.octets_de(&format!("/voyages/{id}/journal/photos/{photo}"))
            .await
    }
}
