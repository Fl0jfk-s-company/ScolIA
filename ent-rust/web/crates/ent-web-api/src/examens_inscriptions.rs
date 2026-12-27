//! Examens (socle 38, EX12) : inscriptions aux examens nationaux (secrétariat) et signature de la confirmation par la
//! famille ou le candidat. Rien n'est transmis à Cyclades : les états sont déclarés.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct InscriptionExamen {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub examen: String,
    #[serde(default)]
    pub serie: Option<String>,
    pub etat: String,
    /// `nature:code`.
    pub options: Vec<String>,
    #[serde(default)]
    pub confirmation_version: Option<i32>,
    pub signatures: i64,
    pub signee: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OptionInscription {
    pub nature: String,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NouvelleInscription {
    pub eleve_id: Uuid,
    pub examen: String,
    pub serie: Option<String>,
    pub options: Vec<OptionInscription>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AnomalieInscription {
    pub inscription_id: Uuid,
    pub code: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ConfirmationNonSignee {
    pub inscription_id: Uuid,
    pub signatures: i64,
    #[serde(default)]
    pub limite: Option<NaiveDate>,
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CorrectionInscription {
    pub id: Uuid,
    pub inscription_id: Uuid,
    pub nature: String,
    pub texte: String,
    pub demandee_le: DateTime<Utc>,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MonInscription {
    pub inscription_id: Uuid,
    pub eleve_id: Uuid,
    pub examen: String,
    #[serde(default)]
    pub serie: Option<String>,
    pub etat: String,
    pub options: Vec<String>,
    #[serde(default)]
    pub a_signer: Option<Uuid>,
    pub deja_signee_par_moi: bool,
    pub signee: bool,
    pub peut_signer: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SignatureConfirmation {
    pub complete: bool,
}

#[derive(Deserialize)]
struct Cree {
    #[allow(dead_code)]
    id: Uuid,
}

impl ApiClient {
    async fn inscription_action(
        &self,
        id: Uuid,
        action: &str,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/inscriptions/{id}/{action}"),
            Some(corps),
        )
        .await
    }

    pub async fn examens_inscriptions(&self) -> Result<Vec<InscriptionExamen>, ApiError> {
        self.appel(Methode::Get, "/examens/inscriptions", None)
            .await
    }

    pub async fn examens_inscription_preparer(
        &self,
        n: &NouvelleInscription,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            "/examens/inscriptions",
            Some(serde_json::json!(n)),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_inscriptions_controle(
        &self,
    ) -> Result<Vec<AnomalieInscription>, ApiError> {
        self.appel(Methode::Get, "/examens/inscriptions/controle", None)
            .await
    }

    pub async fn examens_inscriptions_non_signees(
        &self,
    ) -> Result<Vec<ConfirmationNonSignee>, ApiError> {
        self.appel(Methode::Get, "/examens/inscriptions/non-signees", None)
            .await
    }

    pub async fn examens_inscriptions_corrections(
        &self,
    ) -> Result<Vec<CorrectionInscription>, ApiError> {
        self.appel(
            Methode::Get,
            "/examens/inscriptions/corrections?ouvertes=true",
            None,
        )
        .await
    }

    pub async fn examens_inscription_correction_traiter(
        &self,
        id: Uuid,
        acceptee: bool,
        reponse: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/inscriptions/corrections/{id}/traitement"),
            Some(serde_json::json!({ "acceptee": acceptee, "reponse": reponse })),
        )
        .await
    }

    pub async fn examens_inscription_option_ajouter(
        &self,
        id: Uuid,
        o: &OptionInscription,
    ) -> Result<(), ApiError> {
        self.inscription_action(id, "options", serde_json::json!(o))
            .await
    }

    pub async fn examens_inscription_option_retirer(
        &self,
        id: Uuid,
        o: &OptionInscription,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/examens/inscriptions/{id}/options"),
            Some(serde_json::json!(o)),
        )
        .await
    }

    pub async fn examens_inscription_saisie(&self, id: Uuid) -> Result<(), ApiError> {
        self.inscription_action(id, "saisie", serde_json::json!({}))
            .await
    }

    pub async fn examens_inscription_confirmation(
        &self,
        id: Uuid,
        fichier_ref: &str,
        empreinte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/inscriptions/{id}/confirmation"),
            Some(serde_json::json!({ "fichier_ref": fichier_ref, "empreinte": empreinte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_inscription_reprise(&self, id: Uuid) -> Result<(), ApiError> {
        self.inscription_action(id, "reprise", serde_json::json!({}))
            .await
    }

    pub async fn examens_inscription_relance(&self, id: Uuid) -> Result<(), ApiError> {
        self.inscription_action(id, "relance", serde_json::json!({}))
            .await
    }

    pub async fn examens_inscription_depot(&self, id: Uuid) -> Result<(), ApiError> {
        self.inscription_action(id, "depot", serde_json::json!({}))
            .await
    }

    pub async fn examens_inscription_retrait(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.inscription_action(id, "retrait", serde_json::json!({ "motif": motif }))
            .await
    }

    pub async fn examens_inscription_correction_demander(
        &self,
        id: Uuid,
        nature: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/inscriptions/{id}/corrections"),
            Some(serde_json::json!({ "nature": nature, "texte": texte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_mes_inscriptions(&self) -> Result<Vec<MonInscription>, ApiError> {
        self.appel(Methode::Get, "/examens/mes-inscriptions", None)
            .await
    }

    pub async fn examens_confirmation_signer(
        &self,
        confirmation: Uuid,
    ) -> Result<SignatureConfirmation, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/confirmations/{confirmation}/signature"),
            Some(serde_json::json!({})),
        )
        .await
    }
}
