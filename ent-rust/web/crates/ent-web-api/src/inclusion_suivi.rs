//! Inclusion (socle 35, IN3 et IN4) : suivi des mesures en classe et accompagnement humain. Routes `/inclusion/…`
//! d'`ent-api`, inchangées ; le serveur juge les droits et les listes de valeurs.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct VersionSansLectureInclusion {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub en_vigueur_du: NaiveDate,
    pub jours: i32,
    pub a_relancer: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SyntheseApplicationInclusion {
    pub nom: String,
    pub prenom: String,
    pub libelle: String,
    pub appliquees: i64,
    pub impossibles: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SignalementInclusion {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub libelle: String,
    pub origine: String,
    pub signale_le: DateTime<Utc>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct MonSignalementInclusion {
    pub libelle: String,
    pub signale_le: DateTime<Utc>,
    pub reponse: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PlageAesh {
    pub nature: String,
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Accompagnement {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub agent_nom: String,
    pub type_accompagnement: String,
    pub minutes_notifiees: i32,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub temporaire: bool,
    #[serde(default)]
    pub fin_prevue: Option<NaiveDate>,
    #[serde(default)]
    pub plages: Vec<PlageAesh>,
    pub minutes_planifiees: i64,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConflitPlageAesh {
    pub jour_semaine: i16,
    pub autre_eleve_nom: String,
    pub autre_eleve_prenom: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct PlagesEnregistrees {
    #[serde(default)]
    pub conflits: Vec<ConflitPlageAesh>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct SyntheseAesh {
    pub nom: String,
    pub prenom: String,
    pub minutes_notifiees: i64,
    pub minutes_planifiees: i64,
}

impl ApiClient {
    pub async fn inclusion_non_lues(&self) -> Result<Vec<VersionSansLectureInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mesures/non-lues", None)
            .await
    }

    pub async fn inclusion_synthese_application(
        &self,
    ) -> Result<Vec<SyntheseApplicationInclusion>, ApiError> {
        self.appel(
            Methode::Get,
            "/inclusion/mesures/application/synthese",
            None,
        )
        .await
    }

    /// `statut` : `appliquee` (sans motif) ou `impossible` (avec motif).
    pub async fn inclusion_noter_application(
        &self,
        eleve: Uuid,
        code: &str,
        statut: &str,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let corps = json!({ "eleve_id": eleve, "code": code, "statut": statut, "motif": motif });
        self.appel(Methode::Post, "/inclusion/mesures/application", Some(corps))
            .await
    }

    pub async fn inclusion_signalements(&self) -> Result<Vec<SignalementInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mesures/signalements", None)
            .await
    }

    pub async fn inclusion_signaler_non_application(
        &self,
        eleve: Uuid,
        code: &str,
    ) -> Result<(), ApiError> {
        let corps = json!({ "eleve_id": eleve, "code": code });
        let _: Value = self
            .appel(
                Methode::Post,
                "/inclusion/mesures/signalements",
                Some(corps),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_mes_signalements(
        &self,
    ) -> Result<Vec<MonSignalementInclusion>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mesures/mes-signalements", None)
            .await
    }

    /// `reponse` : `corrigee`, `expliquee` ou `sans_suite`.
    pub async fn inclusion_traiter_signalement(
        &self,
        id: Uuid,
        reponse: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/mesures/signalements/{id}/reponse"),
            Some(json!({ "reponse": reponse })),
        )
        .await
    }

    pub async fn inclusion_accompagnements(
        &self,
        clos: bool,
    ) -> Result<Vec<Accompagnement>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/accompagnements?clos={clos}"),
            None,
        )
        .await
    }

    pub async fn inclusion_synthese_aesh(&self) -> Result<Vec<SyntheseAesh>, ApiError> {
        self.appel(Methode::Get, "/inclusion/accompagnement-synthese", None)
            .await
    }

    pub async fn inclusion_affecter_accompagnant(
        &self,
        eleve: Uuid,
        agent: Uuid,
        type_accompagnement: &str,
        minutes: i32,
        temporaire: bool,
    ) -> Result<(), ApiError> {
        let corps = json!({ "eleve_id": eleve, "agent_id": agent, "type_accompagnement": type_accompagnement,
            "minutes_notifiees": minutes, "du": null, "temporaire": temporaire });
        let _: Value = self
            .appel(Methode::Post, "/inclusion/accompagnements", Some(corps))
            .await?;
        Ok(())
    }

    /// Remplace toutes les plages ; `plages` : (nature, jour 1 à 7, début, fin).
    pub async fn inclusion_definir_plages(
        &self,
        id: Uuid,
        plages: &[(String, i16, NaiveTime, NaiveTime)],
    ) -> Result<PlagesEnregistrees, ApiError> {
        let plages: Vec<Value> = plages
            .iter()
            .map(|(n, j, d, f)| json!({ "nature": n, "jour_semaine": j, "debut": d, "fin": f }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/inclusion/accompagnements/{id}/plages"),
            Some(json!({ "plages": plages })),
        )
        .await
    }

    /// Remplacement d'un accompagnant absent : ses plages reprises jusqu'à la date donnée.
    pub async fn inclusion_remplacer_accompagnant(
        &self,
        id: Uuid,
        agent: Uuid,
        jusqu_au: NaiveDate,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/accompagnements/{id}/remplacement"),
                Some(json!({ "agent_id": agent, "jusqu_au": jusqu_au })),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_terminer_accompagnement(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/accompagnements/{id}/fin"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
}
