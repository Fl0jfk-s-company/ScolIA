//! Inclusion (socle 35, IN5) : réunions (équipe éducative, ESS), comptes rendus et bilans des professeurs.
//! Routes `/inclusion/…` d'`ent-api` ; le serveur juge les droits, les étapes et les listes de valeurs.

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, Deserialize)]
pub struct DecisionReunion {
    pub decision: String,
    pub mesure_libelle: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct ConvoqueReunion {
    pub id: Uuid,
    pub qualite: String,
    pub libelle: Option<String>,
    pub present: Option<bool>,
    #[serde(default)]
    pub droit_perdu: bool,
    #[serde(default)]
    pub accuse_convocation: bool,
    #[serde(default)]
    pub accuse_releve: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Reunion {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub nature: String,
    pub jour: NaiveDate,
    pub heure: Option<NaiveTime>,
    pub lieu: Option<String>,
    pub statut: String,
    pub diffuse_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub convoques: Vec<ConvoqueReunion>,
    #[serde(default)]
    pub decisions: Vec<DecisionReunion>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Convocable {
    pub user_id: Uuid,
    pub qualite: String,
    pub libelle: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CompteRendu {
    pub le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct CompteRenduAjoute {
    pub avertissement: bool,
}

#[derive(Clone, Debug, Deserialize)]
pub struct DemandeBilans {
    pub limite: Option<NaiveDate>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Bilan {
    pub matiere: String,
    pub texte: String,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BilansReunion {
    pub demande: Option<DemandeBilans>,
    pub bilans: Vec<Bilan>,
}

#[derive(Clone, Debug, Deserialize)]
pub struct BilanARediger {
    pub reunion_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub jour: NaiveDate,
    pub limite: Option<NaiveDate>,
    pub deja_rediges: Vec<String>,
}

/// Qui l'on convoque : un compte (famille, élève), un agent ou un intervenant extérieur nommé.
pub enum QuiConvoquer {
    Compte(Uuid),
    Agent(Uuid),
    Externe(String),
}

/// Délai de convocation de l'établissement quand la date choisie ne le laisse pas.
fn preavis_court(reunion: &Value) -> Option<i32> {
    reunion["preavis_court"]
        .as_i64()
        .and_then(|j| j.try_into().ok())
}

impl ApiClient {
    pub async fn inclusion_reunions(&self, eleve: Uuid) -> Result<Vec<Reunion>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/reunions?eleve={eleve}"),
            None,
        )
        .await
    }

    pub async fn inclusion_reunion_planifier(
        &self,
        eleve: Uuid,
        nature: &str,
        jour: NaiveDate,
        heure: Option<NaiveTime>,
        lieu: Option<&str>,
    ) -> Result<Option<i32>, ApiError> {
        let corps = json!({ "eleve_id": eleve, "nature": nature, "jour": jour, "heure": heure, "lieu": lieu, "dossier_id": null });
        let r: Value = self
            .appel(Methode::Post, "/inclusion/reunions", Some(corps))
            .await?;
        Ok(preavis_court(&r))
    }

    pub async fn inclusion_reunion_reporter(
        &self,
        id: Uuid,
        jour: NaiveDate,
        heure: Option<NaiveTime>,
    ) -> Result<Option<i32>, ApiError> {
        let r: Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/reunions/{id}/report"),
                Some(json!({ "jour": jour, "heure": heure })),
            )
            .await?;
        Ok(preavis_court(&r))
    }

    pub async fn inclusion_reunion_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/reunions/{id}/annulation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn inclusion_reunion_convocables(
        &self,
        id: Uuid,
    ) -> Result<Vec<Convocable>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/reunions/{id}/convocables"),
            None,
        )
        .await
    }

    pub async fn inclusion_reunion_convoquer(
        &self,
        id: Uuid,
        qualite: &str,
        qui: QuiConvoquer,
    ) -> Result<(), ApiError> {
        let (user, agent, externe) = match qui {
            QuiConvoquer::Compte(u) => (Some(u), None, None),
            QuiConvoquer::Agent(a) => (None, Some(a), None),
            QuiConvoquer::Externe(n) => (None, None, Some(n)),
        };
        let corps = json!({ "qualite": qualite, "user_id": user, "agent_id": agent, "nom_externe": externe });
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/reunions/{id}/convoques"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_reunion_deconvoquer(
        &self,
        id: Uuid,
        participant: Uuid,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/inclusion/reunions/{id}/convoques/{participant}"),
            None,
        )
        .await
    }

    /// `presences` : (convoqué, présent) ; `decisions` : (code de décision, code de mesure du catalogue).
    pub async fn inclusion_reunion_tenir(
        &self,
        id: Uuid,
        presences: &[(Uuid, bool)],
        decisions: &[(String, Option<String>)],
    ) -> Result<(), ApiError> {
        let presences: Vec<Value> = presences
            .iter()
            .map(|(p, v)| json!({ "participant_id": p, "present": v }))
            .collect();
        let decisions: Vec<Value> = decisions
            .iter()
            .map(|(d, c)| json!({ "decision": d, "mesure_code": c }))
            .collect();
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/reunions/{id}/tenue"),
                Some(json!({ "presences": presences, "decisions": decisions })),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_comptes_rendus(&self, id: Uuid) -> Result<Vec<CompteRendu>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/reunions/{id}/comptes-rendus"),
            None,
        )
        .await
    }

    pub async fn inclusion_compte_rendu_ajouter(
        &self,
        id: Uuid,
        texte: &str,
    ) -> Result<CompteRenduAjoute, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/reunions/{id}/comptes-rendus"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    pub async fn inclusion_reunion_diffuser(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inclusion/reunions/{id}/diffusion"),
            None,
        )
        .await
    }

    pub async fn inclusion_bilans(&self, id: Uuid) -> Result<BilansReunion, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inclusion/reunions/{id}/bilans"),
            None,
        )
        .await
    }

    pub async fn inclusion_bilans_demander(
        &self,
        id: Uuid,
        limite: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/reunions/{id}/bilans/demande"),
                Some(json!({ "limite": limite })),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_bilan_saisir(
        &self,
        id: Uuid,
        matiere: &str,
        texte: &str,
    ) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Post,
                &format!("/inclusion/reunions/{id}/bilans"),
                Some(json!({ "matiere": matiere, "texte": texte })),
            )
            .await?;
        Ok(())
    }

    pub async fn inclusion_bilans_a_rediger(&self) -> Result<Vec<BilanARediger>, ApiError> {
        self.appel(Methode::Get, "/inclusion/mes-bilans-a-rediger", None)
            .await
    }
}
