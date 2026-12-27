//! Orientation (socle 37, OR8) : suivi des élèves sans solution et demandes de réorientation. Le serveur juge les droits et la portée.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviOri {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// `affelnet` ou `parcoursup`.
    pub origine: String,
    /// `ouvert` ou `clos`.
    pub etat: String,
    pub responsable_user_id: Option<Uuid>,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub clos_motif: Option<String>,
    pub clos_precision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActionSuiviOri {
    pub nature: String,
    pub le: NaiveDate,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReorientationOri {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demande_origine: String,
    pub motif: String,
    /// `demandee`, `instruite`, `procedure_ouverte`, `refusee` ou `abandonnee`.
    pub etat: String,
    pub avis_equipe: Option<String>,
    pub decision_motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    /// Demandée par le lecteur : lui seul la retire.
    #[serde(default)]
    pub la_mienne: bool,
}

#[derive(Deserialize)]
struct CalculBrut {
    ouverts_affelnet: i64,
    ouverts_parcoursup: i64,
}

impl ApiClient {
    async fn ori8_ordre(&self, chemin: &str, corps: serde_json::Value) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, Some(corps)).await?;
        Ok(())
    }

    /// `GET /orientation/suivis?etat=`.
    pub async fn ori_suivis(&self, etat: Option<&str>) -> Result<Vec<SuiviOri>, ApiError> {
        let chemin = match etat {
            Some(e) => format!("/orientation/suivis?etat={e}"),
            None => "/orientation/suivis".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /orientation/sans-solution/calcul` : renvoie les suivis ouverts (Affelnet, Parcoursup).
    pub async fn ori_sans_solution_calculer(&self) -> Result<(i64, i64), ApiError> {
        let c: CalculBrut = self
            .appel(
                Methode::Post,
                "/orientation/sans-solution/calcul",
                Some(serde_json::json!({})),
            )
            .await?;
        Ok((c.ouverts_affelnet, c.ouverts_parcoursup))
    }

    /// `POST /orientation/suivis/{id}/responsable`.
    pub async fn ori_suivi_responsable(&self, id: Uuid, user: Uuid) -> Result<(), ApiError> {
        self.ori8_ordre(
            &format!("/orientation/suivis/{id}/responsable"),
            serde_json::json!({ "user_id": user }),
        )
        .await
    }

    /// `GET /orientation/suivis/{id}/actions`.
    pub async fn ori_suivi_actions(&self, id: Uuid) -> Result<Vec<ActionSuiviOri>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/orientation/suivis/{id}/actions"),
            None,
        )
        .await
    }

    /// `POST /orientation/suivis/{id}/actions`.
    pub async fn ori_suivi_action(
        &self,
        id: Uuid,
        nature: &str,
        le: NaiveDate,
        note: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori8_ordre(
            &format!("/orientation/suivis/{id}/actions"),
            serde_json::json!({ "nature": nature, "le": le, "note": note }),
        )
        .await
    }

    /// `POST /orientation/suivis/{id}/cloture`.
    pub async fn ori_suivi_clore(
        &self,
        id: Uuid,
        motif: &str,
        precision: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori8_ordre(
            &format!("/orientation/suivis/{id}/cloture"),
            serde_json::json!({ "motif": motif, "precision": precision }),
        )
        .await
    }

    /// `GET /orientation/reorientations`.
    pub async fn ori_reorientations(&self) -> Result<Vec<ReorientationOri>, ApiError> {
        self.appel(Methode::Get, "/orientation/reorientations", None)
            .await
    }

    /// `POST /orientation/reorientations/{id}/instruction`.
    pub async fn ori_reorientation_instruire(&self, id: Uuid, avis: &str) -> Result<(), ApiError> {
        self.ori8_ordre(
            &format!("/orientation/reorientations/{id}/instruction"),
            serde_json::json!({ "avis": avis }),
        )
        .await
    }

    /// `POST /orientation/reorientations/{id}/decision` : `procedure_ouverte` ou `refusee` (motif obligatoire).
    pub async fn ori_reorientation_decider(
        &self,
        id: Uuid,
        issue: &str,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.ori8_ordre(
            &format!("/orientation/reorientations/{id}/decision"),
            serde_json::json!({ "issue": issue, "motif": motif }),
        )
        .await
    }
}
