//! Examens (socle 38), gestes de gestion : aménagements (EX5), voisins à séparer (EX3), incidents (EX6), questions et
//! rattrapage des oraux (EX10). Le serveur décide des droits.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MesureDecision {
    pub code: String,
    /// Fraction (majoration) ou minutes (pause) ; absente pour les autres mesures.
    pub valeur: Option<f64>,
    /// `accordee` ou `refusee`.
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct NouvelleDecision {
    pub eleve_id: Uuid,
    pub examen_code: String,
    pub session_libelle: Option<String>,
    pub autorite: String,
    pub decide_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub mesures: Vec<MesureDecision>,
    pub remplace: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MesureLue {
    pub code: String,
    #[serde(default)]
    pub valeur: Option<f64>,
    #[serde(default)]
    pub statut: String,
    /// `decision` ou `pap_pps` (mesures appliquées à une épreuve).
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecisionAmenagement {
    pub id: Uuid,
    pub examen_code: String,
    #[serde(default)]
    pub session_libelle: Option<String>,
    pub autorite: String,
    pub decide_le: NaiveDate,
    #[serde(default)]
    pub valable_jusqu_au: Option<NaiveDate>,
    #[serde(default)]
    pub recours_depose_le: Option<NaiveDate>,
    #[serde(default)]
    pub recours_issue: Option<String>,
    pub remplacee: bool,
    pub mesures: Vec<MesureLue>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MesuresCandidat {
    pub candidat_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mesures: Vec<MesureLue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PaireASeparer {
    pub eleve_a_id: Uuid,
    pub nom_a: String,
    pub eleve_b_id: Uuid,
    pub nom_b: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IncidentExamen {
    pub id: Uuid,
    pub nature: String,
    pub description: String,
    pub signale_le: DateTime<Utc>,
    #[serde(default)]
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct Compte {
    candidats_avec_mesures: i64,
}

#[derive(Deserialize)]
struct Cree {
    #[allow(dead_code)]
    id: Uuid,
}

impl ApiClient {
    pub async fn examens_decisions(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DecisionAmenagement>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/eleves/{eleve}/amenagements/decisions"),
            None,
        )
        .await
    }

    pub async fn examens_decision_enregistrer(
        &self,
        n: &NouvelleDecision,
    ) -> Result<(), ApiError> {
        let corps = serde_json::to_value(n).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<Cree>(
            Methode::Post,
            "/examens/amenagements/decisions",
            Some(corps),
        )
        .await
        .map(|_| ())
    }

    /// `issue` : `maintenue`, `modifiee`, `annulee`, ou absente tant qu'elle n'est pas connue.
    pub async fn examens_decision_recours(
        &self,
        id: Uuid,
        depose_le: NaiveDate,
        issue: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/amenagements/decisions/{id}/recours"),
            Some(serde_json::json!({ "depose_le": depose_le, "issue": issue })),
        )
        .await
    }

    pub async fn examens_mesures_appliquer(&self, epreuve: Uuid) -> Result<i64, ApiError> {
        self.appel::<Compte>(
            Methode::Post,
            &format!("/examens/epreuves/{epreuve}/mesures/application"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|c| c.candidats_avec_mesures)
    }

    pub async fn examens_mesures_appliquees(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<MesuresCandidat>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/mesures"),
            None,
        )
        .await
    }

    pub async fn examens_voisins(&self, session: Uuid) -> Result<Vec<PaireASeparer>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/sessions/{session}/voisins"),
            None,
        )
        .await
    }

    pub async fn examens_voisins_ajouter(
        &self,
        session: Uuid,
        a: Uuid,
        b: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{session}/voisins"),
            Some(serde_json::json!({ "eleve_a_id": a, "eleve_b_id": b })),
        )
        .await
    }

    pub async fn examens_voisins_retirer(
        &self,
        session: Uuid,
        a: Uuid,
        b: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/sessions/{session}/voisins/retrait"),
            Some(serde_json::json!({ "eleve_a_id": a, "eleve_b_id": b })),
        )
        .await
    }

    pub async fn examens_incidents(
        &self,
        epreuve: Uuid,
    ) -> Result<Vec<IncidentExamen>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/examens/epreuves/{epreuve}/incidents"),
            None,
        )
        .await
    }

    pub async fn examens_incident_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/examens/incidents/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    pub async fn examens_oral_question_deposer(
        &self,
        candidat: Uuid,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/candidats/{candidat}/oral/questions"),
            Some(serde_json::json!({ "texte": texte })),
        )
        .await
        .map(|_| ())
    }

    pub async fn examens_oral_rattrapage(
        &self,
        passage: Uuid,
        jury: Uuid,
        salle: Option<Uuid>,
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
    ) -> Result<(), ApiError> {
        self.appel::<Cree>(
            Methode::Post,
            &format!("/examens/oral/passages/{passage}/rattrapage"),
            Some(serde_json::json!({ "jury_id": jury, "salle_epreuve_id": salle, "debut": debut, "fin": fin })),
        )
        .await
        .map(|_| ())
    }
}
