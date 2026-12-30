//! Examens (socle 38, EX5) : campagne de demandes d'aménagement et bilan des mesures. Routes d'`ent-api/src/examens_ex5.rs`.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CampagneDto {
    pub id: Uuid,
    pub examen_code: String,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub vises: i64,
    pub informes: i64,
    pub deposes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EleveViseDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub informe_le: Option<DateTime<Utc>>,
    pub depose_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaDemandeExamenDto {
    pub campagne_id: Uuid,
    pub libelle: String,
    pub date_limite: NaiveDate,
    pub consignes: Option<String>,
    pub depose_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MesureServieDto {
    pub code: String,
    pub candidats: i64,
}

#[derive(Deserialize)]
struct Ouverte {
    #[allow(dead_code)]
    id: Uuid,
}

#[derive(Deserialize)]
struct Traites {
    n: usize,
}

impl ApiClient {
    pub async fn examens_campagnes(&self) -> Result<Vec<CampagneDto>, ApiError> {
        self.appel(Methode::Get, "/examens/campagnes-amenagement", None)
            .await
    }

    pub async fn examens_campagne_ouvrir(
        &self,
        examen_code: &str,
        libelle: &str,
        date_limite: NaiveDate,
        consignes: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({
            "examen_code": examen_code, "libelle": libelle, "date_limite": date_limite, "consignes": consignes
        });
        let _: Ouverte = self
            .appel(Methode::Post, "/examens/campagnes-amenagement", Some(corps))
            .await?;
        Ok(())
    }

    pub async fn examens_campagne_eleves(&self, id: Uuid) -> Result<Vec<EleveViseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/campagnes-amenagement/{id}/eleves"),
            None,
        )
        .await
    }

    pub async fn examens_campagne_ajouter(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/campagnes-amenagement/{id}/eleves"),
            Some(serde_json::json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn examens_campagne_retirer(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/examens/campagnes-amenagement/{id}/eleves/{eleve}"),
            None,
        )
        .await
    }

    pub async fn examens_campagne_informer(&self, id: Uuid) -> Result<usize, ApiError> {
        let r: Traites = self
            .appel(
                Methode::Post,
                &format!("/examens/campagnes-amenagement/{id}/information"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(r.n)
    }

    pub async fn examens_campagne_deposer(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/campagnes-amenagement/{id}/eleves/{eleve}/depot"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn examens_mes_demandes(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<MaDemandeExamenDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/demandes-amenagement"),
            None,
        )
        .await
    }

    pub async fn examens_bilan_mesures(
        &self,
        session: Uuid,
    ) -> Result<Vec<MesureServieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/sessions/{session}/mesures-bilan"),
            None,
        )
        .await
    }
}
