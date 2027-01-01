//! Dispenses de présence (socle 12, lot AS8) : décisions de l'établissement, jamais une inaptitude médicale. Routes
//! `/assiduite/dispenses*` et `/assiduite/demandes-dispense*` d'`ent-api` ; le serveur décide des droits (vie scolaire et
//! direction posent et décident ; la famille et l'élève majeur demandent). Aucune donnée de santé n'y circule.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Adresse de la liste des dispenses (vie scolaire) : actives ou toutes.
pub const ADRESSE_DISPENSES: &str = "/assiduite/dispenses";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DispensePresence {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: Option<String>,
    pub portee: String,
    #[serde(default)]
    pub cible: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub presence_requise: bool,
    #[serde(default)]
    pub intitule: Option<String>,
    pub origine: String,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeDispensePresence {
    pub id: Uuid,
    pub eleve_id: Uuid,
    #[serde(default)]
    pub eleve_nom: Option<String>,
    #[serde(default)]
    pub portee: Option<String>,
    #[serde(default)]
    pub cible: Option<String>,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    #[serde(default)]
    pub intitule: Option<String>,
    pub etat: String,
    #[serde(default)]
    pub decision_code: Option<String>,
    #[serde(default)]
    pub dispense_id: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
}

/// Une matière ou un cours que l'on peut dispenser.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CibleDispensePresence {
    pub portee: String,
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Serialize)]
struct PoseCorps<'a> {
    eleve_id: Uuid,
    portee: &'a str,
    matiere_id: Option<Uuid>,
    cours_id: Option<Uuid>,
    debut: NaiveDate,
    fin: NaiveDate,
    presence_requise: bool,
    intitule: Option<&'a str>,
}

#[derive(Serialize)]
struct DemandeCorps<'a> {
    eleve_id: Uuid,
    portee: &'a str,
    matiere_id: Option<Uuid>,
    cours_id: Option<Uuid>,
    debut: NaiveDate,
    fin: NaiveDate,
    intitule: Option<&'a str>,
}

#[derive(Serialize)]
struct DecisionCorps<'a> {
    decision: &'a str,
    presence_requise: Option<bool>,
    decision_code: Option<&'a str>,
}

fn en_json<T: Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /assiduite/dispenses` : vie scolaire et direction.
    pub async fn dispenses_presence(
        &self,
        actives: bool,
    ) -> Result<Vec<DispensePresence>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/dispenses?actives={actives}"),
            None,
        )
        .await
    }

    /// `GET /assiduite/dispenses/famille?eleve_id=` : celles de son enfant.
    pub async fn dispenses_presence_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<DispensePresence>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/dispenses/famille?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `GET /assiduite/dispenses/habitude` : à partir de combien de jours proposer « dispensé de venir ».
    pub async fn dispense_habitude(&self) -> Result<i64, ApiError> {
        self.appel(Methode::Get, "/assiduite/dispenses/habitude", None)
            .await
    }

    /// `GET /assiduite/dispenses/cibles?eleve_id=` : matières et cours de la classe de l'élève.
    pub async fn dispenses_cibles(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<CibleDispensePresence>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/assiduite/dispenses/cibles?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /assiduite/dispenses` : pose directe (vie scolaire, direction).
    pub async fn dispense_presence_poser(
        &self,
        eleve: Uuid,
        cible: &CibleDispensePresence,
        debut: NaiveDate,
        fin: NaiveDate,
        presence_requise: bool,
        intitule: Option<&str>,
    ) -> Result<DispensePresence, ApiError> {
        let (matiere_id, cours_id) = if cible.portee == "matiere" {
            (Some(cible.id), None)
        } else {
            (None, Some(cible.id))
        };
        let c = en_json(&PoseCorps {
            eleve_id: eleve,
            portee: &cible.portee,
            matiere_id,
            cours_id,
            debut,
            fin,
            presence_requise,
            intitule,
        })?;
        self.appel(Methode::Post, "/assiduite/dispenses", Some(c))
            .await
    }

    /// `POST /assiduite/dispenses/{id}/terminer` : aujourd'hui, ou à partir de la date donnée.
    /// `POST /assiduite/dispenses` (portée `seance`) : dispense ponctuelle posée depuis la feuille d'appel.
    pub async fn dispense_seance_poser(
        &self,
        appel: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
        presence_requise: bool,
    ) -> Result<DispensePresence, ApiError> {
        let c = serde_json::json!({
            "eleve_id": eleve, "portee": "seance", "seance_id": appel,
            "debut": jour, "fin": jour, "presence_requise": presence_requise,
        });
        self.appel(Methode::Post, "/assiduite/dispenses", Some(c))
            .await
    }

    pub async fn dispense_presence_terminer(
        &self,
        id: Uuid,
        a_partir_du: Option<NaiveDate>,
    ) -> Result<DispensePresence, ApiError> {
        let c = serde_json::json!({ "a_partir_du": a_partir_du });
        self.appel(
            Methode::Post,
            &format!("/assiduite/dispenses/{id}/terminer"),
            Some(c),
        )
        .await
    }

    /// `GET /assiduite/demandes-dispense` : la file (personnel) ou celles de l'enfant (`eleve`).
    pub async fn demandes_dispense_presence(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DemandeDispensePresence>, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("/assiduite/demandes-dispense?eleve_id={e}"),
            None => "/assiduite/demandes-dispense".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /assiduite/demandes-dispense` : demande de la famille ou de l'élève majeur.
    pub async fn dispense_presence_demander(
        &self,
        eleve: Uuid,
        cible: &CibleDispensePresence,
        debut: NaiveDate,
        fin: NaiveDate,
        intitule: Option<&str>,
    ) -> Result<DemandeDispensePresence, ApiError> {
        let (matiere_id, cours_id) = if cible.portee == "matiere" {
            (Some(cible.id), None)
        } else {
            (None, Some(cible.id))
        };
        let c = en_json(&DemandeCorps {
            eleve_id: eleve,
            portee: &cible.portee,
            matiere_id,
            cours_id,
            debut,
            fin,
            intitule,
        })?;
        self.appel(Methode::Post, "/assiduite/demandes-dispense", Some(c))
            .await
    }

    /// `POST /assiduite/demandes-dispense/{id}/decision` : `accordee` (présence requise ou non) ou `refusee` (code `refusee_*`).
    pub async fn dispense_presence_decider(
        &self,
        id: Uuid,
        decision: &str,
        presence_requise: Option<bool>,
        decision_code: Option<&str>,
    ) -> Result<DemandeDispensePresence, ApiError> {
        let c = en_json(&DecisionCorps {
            decision,
            presence_requise,
            decision_code,
        })?;
        self.appel(
            Methode::Post,
            &format!("/assiduite/demandes-dispense/{id}/decision"),
            Some(c),
        )
        .await
    }
}
