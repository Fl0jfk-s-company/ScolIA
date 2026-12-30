//! Orientation (socle 37) : intervenants extérieurs, questionnaire de devenir et liens sans compte.
//! Le serveur juge les droits ; les routes `lien-externe` sont publiques et ne rendent rien de personnel.

use chrono::{DateTime, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IntervenantOri {
    pub id: Uuid,
    pub nom: String,
    pub structure: Option<String>,
    pub domaine: Option<String>,
    pub courriel: Option<String>,
    pub telephone: Option<String>,
    pub archive: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InvitationIntervenantOri {
    pub id: Uuid,
    pub intervenant_id: Uuid,
    pub nom: String,
    pub structure: Option<String>,
    /// `attente`, `confirme` ou `decline`.
    pub reponse: String,
    pub lien_envoye_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EnvoiQuestionnaireOri {
    pub envoyes: i64,
    pub ignores: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienExterneOri {
    /// `devenir` ou `intervenant`.
    pub nature: String,
    pub etablissement: String,
    pub expire_le: DateTime<Utc>,
    pub titre: Option<String>,
    pub debut: Option<DateTime<Utc>>,
    pub lieu: Option<String>,
    pub effectif: Option<i64>,
}

impl ApiClient {
    async fn ori_ext_ordre(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    /// `GET /orientation/intervenants`.
    pub async fn ori_intervenants(&self) -> Result<Vec<IntervenantOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/intervenants", None)
            .await
    }

    /// `POST /orientation/intervenants`.
    pub async fn ori_intervenant_ajouter(
        &self,
        nom: &str,
        structure: &str,
        domaine: &str,
        courriel: &str,
        telephone: &str,
    ) -> Result<(), ApiError> {
        self.ori_ext_ordre(
            "/orientation/intervenants",
            serde_json::json!({
                "nom": nom, "structure": structure, "domaine": domaine,
                "courriel": courriel, "telephone": telephone,
            }),
        )
        .await
    }

    /// `POST /orientation/intervenants/{id}/archivage`.
    pub async fn ori_intervenant_archiver(&self, id: Uuid, archiver: bool) -> Result<(), ApiError> {
        self.ori_ext_ordre(
            &format!("/orientation/intervenants/{id}/archivage"),
            serde_json::json!({ "archiver": archiver }),
        )
        .await
    }

    /// `GET /orientation/activites/{id}/intervenants`.
    pub async fn ori_invitations(
        &self,
        activite: Uuid,
    ) -> Result<Vec<InvitationIntervenantOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/activites/{activite}/intervenants"),
            None,
        )
        .await
    }

    /// `POST /orientation/activites/{id}/intervenants` ; vrai si le courriel est parti.
    pub async fn ori_intervenant_inviter(
        &self,
        activite: Uuid,
        intervenant: Uuid,
    ) -> Result<bool, ApiError> {
        #[derive(Deserialize)]
        struct Parti {
            envoye: bool,
        }
        let p: Parti = self
            .appel(
                Methode::Post,
                &format!("/orientation/activites/{activite}/intervenants"),
                Some(serde_json::json!({ "intervenant_id": intervenant })),
            )
            .await?;
        Ok(p.envoye)
    }

    /// `POST /orientation/invitations-intervenants/{id}/retrait`.
    pub async fn ori_intervenant_desinviter(&self, invitation: Uuid) -> Result<(), ApiError> {
        self.ori_ext_ordre(
            &format!("/orientation/invitations-intervenants/{invitation}/retrait"),
            serde_json::json!({}),
        )
        .await
    }

    /// `POST /orientation/devenir/questionnaire`.
    pub async fn ori_questionnaire_envoyer(&self) -> Result<EnvoiQuestionnaireOri, ApiError> {
        self.appel(
            Methode::Post,
            "/orientation/devenir/questionnaire",
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /orientation/lien-externe/{id}/consulter` (sans compte).
    pub async fn ori_lien_externe(
        &self,
        id: Uuid,
        jeton: &str,
    ) -> Result<LienExterneOri, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/orientation/lien-externe/{id}/consulter"),
            Some(serde_json::json!({ "jeton": jeton })),
        )
        .await
    }

    /// `POST /orientation/lien-externe/{id}/intervenant`.
    pub async fn ori_lien_venue(&self, id: Uuid, jeton: &str, vient: bool) -> Result<(), ApiError> {
        self.ori_ext_ordre(
            &format!("/orientation/lien-externe/{id}/intervenant"),
            serde_json::json!({ "jeton": jeton, "vient": vient }),
        )
        .await
    }

    /// `POST /orientation/lien-externe/{id}/devenir`.
    pub async fn ori_lien_devenir(
        &self,
        id: Uuid,
        jeton: &str,
        situation: &str,
        formation: &str,
        uai: &str,
    ) -> Result<(), ApiError> {
        self.ori_ext_ordre(
            &format!("/orientation/lien-externe/{id}/devenir"),
            serde_json::json!({ "jeton": jeton, "situation": situation, "formation": formation, "uai": uai }),
        )
        .await
    }
}
