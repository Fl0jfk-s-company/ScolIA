//! Examens (socle 38, EX16) : listes reçues pour un centre d'examen, purges, registre des traitements, données d'un
//! élève et journal des lectures d'aménagements.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CandidatExterne {
    pub numero: String,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurveillantCentre {
    #[serde(default)]
    pub user_id: Option<Uuid>,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RapportPurge {
    pub session_id: Uuid,
    pub candidats: i32,
    pub surveillants: i32,
    pub purgee_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LigneRegistreExamens {
    pub table: String,
    pub domaine: String,
    pub donnees_personnelles: bool,
    pub sante: bool,
    pub export_portabilite: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RubriqueDonneesExamens {
    pub rubrique: String,
    pub nombre: i64,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct LectureAmenagement {
    pub decision_id: Uuid,
    pub lecteur_id: Uuid,
    pub lu_le: DateTime<Utc>,
}

#[derive(Deserialize)]
struct Ajoutes {
    ajoutes: usize,
}

impl ApiClient {
    pub async fn examens_centre_candidats(
        &self,
        session: Uuid,
    ) -> Result<Vec<CandidatExterne>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/centre/sessions/{session}/candidats"),
            None,
        )
        .await
    }

    pub async fn examens_centre_candidats_recevoir(
        &self,
        session: Uuid,
        liste: &[CandidatExterne],
    ) -> Result<usize, ApiError> {
        self.appel::<Ajoutes>(
            Methode::Post,
            &format!("/examens/centre/sessions/{session}/candidats"),
            Some(serde_json::json!(liste)),
        )
        .await
        .map(|a| a.ajoutes)
    }

    pub async fn examens_centre_surveillants(
        &self,
        session: Uuid,
    ) -> Result<Vec<SurveillantCentre>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/centre/sessions/{session}/surveillants"),
            None,
        )
        .await
    }

    pub async fn examens_centre_surveillants_recevoir(
        &self,
        session: Uuid,
        liste: &[SurveillantCentre],
    ) -> Result<usize, ApiError> {
        self.appel::<Ajoutes>(
            Methode::Post,
            &format!("/examens/centre/sessions/{session}/surveillants"),
            Some(serde_json::json!(liste)),
        )
        .await
        .map(|a| a.ajoutes)
    }

    pub async fn examens_purges(&self) -> Result<Vec<RapportPurge>, ApiError> {
        self.appel(Methode::Get, "/examens/purges", None).await
    }

    pub async fn examens_registre_traitements(
        &self,
    ) -> Result<Vec<LigneRegistreExamens>, ApiError> {
        self.appel(Methode::Get, "/examens/registre-traitements", None)
            .await
    }

    pub async fn examens_donnees_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<RubriqueDonneesExamens>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/donnees"),
            None,
        )
        .await
    }

    pub async fn examens_lectures_amenagement(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<LectureAmenagement>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/amenagements/lectures"),
            None,
        )
        .await
    }
}
