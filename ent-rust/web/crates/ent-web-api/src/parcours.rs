//! Certificats de parcours (`/parcours/…`). Le serveur décide des droits et de ce que chacun voit.

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Parcours {
    pub id: Uuid,
    pub nom: String,
    pub description: String,
    pub actif: bool,
    pub eleves: i64,
    pub emis: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ListeParcours {
    pub gestionnaire: bool,
    pub parcours: Vec<Parcours>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneParcours {
    pub id: Uuid,
    pub titre: String,
    pub periode: String,
    pub description: String,
    pub auteur: String,
    pub de_moi: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SignataireParcours {
    pub user_id: Uuid,
    pub nom: String,
    pub a_signe: bool,
    pub moi: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CertificatParcours {
    pub id: Uuid,
    pub parcours: String,
    pub eleve: String,
    pub classe: Option<String>,
    pub statut: String,
    pub motif_retour: Option<String>,
    pub lignes: Vec<LigneParcours>,
    pub signataires: Vec<SignataireParcours>,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct BilanParcours {
    pub faits: usize,
    pub ignores: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct LigneSaisie {
    pub titre: String,
    pub periode: String,
    pub description: String,
}

impl ApiClient {
    pub async fn parcours_liste(&self) -> Result<ListeParcours, ApiError> {
        self.appel(Methode::Get, "/parcours", None).await
    }

    pub async fn parcours_creer(&self, nom: &str, description: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                "/parcours",
                Some(json!({ "nom": nom, "description": description })),
            )
            .await?;
        Ok(())
    }

    pub async fn parcours_supprimer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/parcours/{id}"), None)
            .await?;
        Ok(())
    }

    pub async fn parcours_certificats(
        &self,
        id: Uuid,
    ) -> Result<Vec<CertificatParcours>, ApiError> {
        self.appel(Methode::Get, &format!("/parcours/{id}/certificats"), None)
            .await
    }

    pub async fn parcours_a_traiter(&self) -> Result<Vec<CertificatParcours>, ApiError> {
        self.appel(Methode::Get, "/parcours/a-traiter", None).await
    }

    pub async fn parcours_collaborateur(&self, id: Uuid, user_id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/parcours/{id}/collaborateurs"),
                Some(json!({ "user_id": user_id })),
            )
            .await?;
        Ok(())
    }

    pub async fn parcours_inscrire(
        &self,
        id: Uuid,
        classe: Option<&str>,
        eleves: &[Uuid],
    ) -> Result<BilanParcours, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/parcours/{id}/eleves"),
            Some(json!({ "classe": classe, "eleves": eleves })),
        )
        .await
    }

    pub async fn parcours_ligne(
        &self,
        certificats: &[Uuid],
        l: &LigneSaisie,
    ) -> Result<BilanParcours, ApiError> {
        self.appel(
            Methode::Post,
            "/parcours/lignes",
            Some(json!({
                "certificats": certificats,
                "titre": l.titre,
                "periode": l.periode,
                "description": l.description,
            })),
        )
        .await
    }

    pub async fn parcours_retirer_ligne(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/parcours/lignes/{id}"), None)
            .await?;
        Ok(())
    }

    pub async fn parcours_desinscrire(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/parcours/certificats/{id}"),
                None,
            )
            .await?;
        Ok(())
    }

    pub async fn parcours_retour(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/parcours/certificats/{id}/retour"),
                Some(json!({ "motif": motif })),
            )
            .await?;
        Ok(())
    }

    /// `etape` : `soumission`, `signature` ou `validation`.
    pub async fn parcours_etape(
        &self,
        etape: &str,
        certificats: &[Uuid],
    ) -> Result<BilanParcours, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/parcours/{etape}"),
            Some(json!({ "certificats": certificats })),
        )
        .await
    }
}
