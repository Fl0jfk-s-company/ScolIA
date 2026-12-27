//! Livret scolaire du lycée (socle 23, lot B11). Le serveur décide des droits ; ce client ne fait qu'appeler.

use ent_types::lsl::{
    LslAppreciationSaisieDto, LslClasseDto, LslCoursDto, LslEngagementSaisieDto, LslMoiDto,
    LslSuiviDto, LslTexteDto, LslVisaSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn lsl_ecrire<T: serde::Serialize>(
        &self,
        methode: Methode,
        chemin: String,
        corps: Option<&T>,
    ) -> Result<(), ApiError> {
        let corps = corps
            .map(serde_json::to_value)
            .transpose()
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        let _: serde_json::Value = self.appel(methode, &chemin, corps).await?;
        Ok(())
    }

    pub async fn lsl_mes_cours(&self) -> Result<Vec<LslCoursDto>, ApiError> {
        self.appel(Methode::Get, "/lsl/mes-cours", None).await
    }

    pub async fn lsl_appreciation(&self, s: &LslAppreciationSaisieDto) -> Result<(), ApiError> {
        self.lsl_ecrire(Methode::Post, "/lsl/appreciations".into(), Some(s))
            .await
    }

    pub async fn lsl_classes(&self) -> Result<Vec<LslClasseDto>, ApiError> {
        self.appel(Methode::Get, "/lsl/classes", None).await
    }

    pub async fn lsl_suivi(&self, classe: Uuid) -> Result<LslSuiviDto, ApiError> {
        self.appel(Methode::Get, &format!("/lsl/classes/{classe}"), None)
            .await
    }

    pub async fn lsl_tableur(&self, classe: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/lsl/classes/{classe}/tableur")),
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

    pub async fn lsl_engagement_ajouter(
        &self,
        eleve: Uuid,
        libelle: String,
    ) -> Result<(), ApiError> {
        self.lsl_ecrire(
            Methode::Post,
            format!("/lsl/eleves/{eleve}/engagements"),
            Some(&LslEngagementSaisieDto { libelle }),
        )
        .await
    }

    pub async fn lsl_engagement_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.lsl_ecrire(
            Methode::Delete,
            format!("/lsl/engagements/{id}"),
            None::<&()>,
        )
        .await
    }

    pub async fn lsl_viser(&self, eleve: Uuid, avis: String) -> Result<(), ApiError> {
        self.lsl_ecrire(
            Methode::Post,
            format!("/lsl/eleves/{eleve}/visa"),
            Some(&LslVisaSaisieDto { avis }),
        )
        .await
    }

    pub async fn lsl_moi(&self) -> Result<Vec<LslMoiDto>, ApiError> {
        self.appel(Methode::Get, "/lsl/moi", None).await
    }

    pub async fn lsl_demander_explication(
        &self,
        eleve: Uuid,
        texte: String,
    ) -> Result<(), ApiError> {
        self.lsl_ecrire(
            Methode::Post,
            format!("/lsl/eleves/{eleve}/explications"),
            Some(&LslTexteDto { texte }),
        )
        .await
    }

    pub async fn lsl_repondre(&self, demande: Uuid, texte: String) -> Result<(), ApiError> {
        self.lsl_ecrire(
            Methode::Post,
            format!("/lsl/explications/{demande}/reponse"),
            Some(&LslTexteDto { texte }),
        )
        .await
    }
}
