//! Continuité pédagogique (socle 33, lots VI6 et VI7) : plan, activation, suivi et programme du jour.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlanContinuiteEtat {
    pub id: Uuid,
    pub version: i32,
    /// `brouillon`, `valide` ou `remplace`.
    pub etat: String,
    pub publie_personnels_le: Option<DateTime<Utc>>,
    pub resume_familles: Option<String>,
    pub publie_familles_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SectionDuPlan {
    pub code: String,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlanContinuiteDetail {
    pub plan: PlanContinuiteEtat,
    pub sections: Vec<SectionDuPlan>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ActivationContinuite {
    pub id: Uuid,
    pub scenario_type: String,
    pub motif_code: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub desactivee_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApercuContinuite {
    pub eleves: i64,
    pub classes: i64,
    pub seances_proposees: i64,
    pub plan_valide: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SeanceContinuite {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub matiere_libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneClasseContinuite {
    pub classe_id: Uuid,
    pub classe: String,
    pub effectif: i64,
    pub contactes: i64,
    pub non_joints: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EleveContinuite {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JourDeContinuite {
    pub eleve_id: Uuid,
    pub scenario: String,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    pub demi_groupe: Option<String>,
    pub seances: Vec<SeanceContinuite>,
}

#[derive(Deserialize)]
struct Cree {
    id: Uuid,
}

const BASE: &str = "/visio/continuite";

impl ApiClient {
    async fn continuite_geste(
        &self,
        methode: Methode,
        chemin: String,
        corps: Value,
    ) -> Result<(), ApiError> {
        self.appel::<Value>(methode, &chemin, Some(corps))
            .await
            .map(|_| ())
    }

    async fn continuite_lire<T: serde::de::DeserializeOwned>(
        &self,
        suite: &str,
    ) -> Result<T, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}{suite}"), None)
            .await
    }

    pub async fn continuite_plan(&self) -> Result<Option<PlanContinuiteDetail>, ApiError> {
        self.continuite_lire("/plan").await
    }

    /// Crée le brouillon de l'année (reprend celui d'avant), ou rend celui qui existe.
    pub async fn continuite_preparer(&self) -> Result<PlanContinuiteDetail, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/plan"), Some(json!({})))
            .await
    }

    pub async fn continuite_section(
        &self,
        plan: Uuid,
        code: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        self.continuite_geste(
            Methode::Put,
            format!("{BASE}/plan/{plan}/section"),
            json!({ "code": code, "texte": texte }),
        )
        .await
    }

    pub async fn continuite_valider(&self, plan: Uuid) -> Result<(), ApiError> {
        self.continuite_geste(
            Methode::Post,
            format!("{BASE}/plan/{plan}/valider"),
            json!({}),
        )
        .await
    }

    pub async fn continuite_publier(
        &self,
        plan: Uuid,
        resume_familles: Option<&str>,
    ) -> Result<(), ApiError> {
        self.continuite_geste(
            Methode::Post,
            format!("{BASE}/plan/{plan}/publier"),
            json!({ "resume_familles": resume_familles }),
        )
        .await
    }

    pub async fn continuite_activations(&self) -> Result<Vec<ActivationContinuite>, ApiError> {
        self.continuite_lire("/activations").await
    }

    /// Ce que toucherait une activation de tout l'établissement ; rien n'est écrit.
    pub async fn continuite_apercu(
        &self,
        scenario: &str,
        motif: &str,
        debut: NaiveDate,
        fin: Option<NaiveDate>,
    ) -> Result<ApercuContinuite, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/apercu"),
            Some(demande(scenario, motif, debut, fin)),
        )
        .await
    }

    pub async fn continuite_activer(
        &self,
        scenario: &str,
        motif: &str,
        debut: NaiveDate,
        fin: Option<NaiveDate>,
    ) -> Result<Uuid, ApiError> {
        let mut corps = demande(scenario, motif, debut, fin);
        corps["confirme"] = json!(true);
        let c: Cree = self
            .appel(Methode::Post, &format!("{BASE}/activations"), Some(corps))
            .await?;
        Ok(c.id)
    }

    /// Fermer l'établissement un jour : tout le monde à distance ce jour-là.
    pub async fn continuite_fermeture(
        &self,
        jour: NaiveDate,
        motif: &str,
    ) -> Result<Uuid, ApiError> {
        let c: Cree = self
            .appel(
                Methode::Post,
                &format!("{BASE}/fermeture"),
                Some(json!({ "jour": jour, "motif": motif, "confirme": true })),
            )
            .await?;
        Ok(c.id)
    }

    pub async fn continuite_desactiver(&self, activation: Uuid) -> Result<(), ApiError> {
        self.continuite_geste(
            Methode::Post,
            format!("{BASE}/activations/{activation}/desactiver"),
            json!({}),
        )
        .await
    }

    pub async fn continuite_tableau(
        &self,
        activation: Uuid,
    ) -> Result<Vec<LigneClasseContinuite>, ApiError> {
        self.continuite_lire(&format!("/activations/{activation}/tableau"))
            .await
    }

    pub async fn continuite_non_joints(
        &self,
        activation: Uuid,
    ) -> Result<Vec<EleveContinuite>, ApiError> {
        self.continuite_lire(&format!("/activations/{activation}/non-joints"))
            .await
    }

    pub async fn continuite_contact(
        &self,
        activation: Uuid,
        eleve: Uuid,
        moyen: &str,
    ) -> Result<(), ApiError> {
        self.continuite_geste(
            Methode::Post,
            format!("{BASE}/activations/{activation}/contacts"),
            json!({ "eleve_id": eleve, "moyen": moyen }),
        )
        .await
    }

    /// Élèves à accueillir sur place pendant cette activation.
    pub async fn continuite_accueil(
        &self,
        activation: Uuid,
    ) -> Result<Vec<EleveContinuite>, ApiError> {
        self.continuite_lire(&format!("/activations/{activation}/accueil"))
            .await
    }

    /// Mes cours à proposer à distance (enseignant).
    pub async fn continuite_mes_seances(&self) -> Result<Vec<SeanceContinuite>, ApiError> {
        self.continuite_lire("/mes-seances").await
    }

    /// Le programme du jour de mes enfants ou le mien.
    pub async fn continuite_aujourdhui(&self) -> Result<Vec<JourDeContinuite>, ApiError> {
        self.continuite_lire("/aujourdhui").await
    }
}

fn demande(scenario: &str, motif: &str, debut: NaiveDate, fin: Option<NaiveDate>) -> Value {
    json!({
        "scenario": scenario,
        "motif": motif,
        "debut": debut,
        "fin": fin,
        "perimetres": [{ "type_perimetre": "etablissement", "cible_id": null }],
    })
}
