//! Fils de classe et de délégués animés (`/messagerie/classes` d'`ent-api`). Droits et règles restent au serveur.

use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilClasse {
    pub id: Uuid,
    pub classe: String,
    /// `classe` ou `delegues`.
    pub nature: String,
    pub titre: String,
    pub animateur: String,
    pub dernier_message_le: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub extrait: Option<String>,
    pub non_lus: i64,
    pub clos: bool,
    pub muet: bool,
    pub quitte: bool,
    pub reponses_ouvertes: bool,
    #[serde(default)]
    pub signalements: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ParticipantFilClasse {
    pub nom: String,
    pub eleve: bool,
    pub animateur: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DetailFilClasse {
    pub fil: FilClasse,
    pub participants: Vec<ParticipantFilClasse>,
    pub peut_ecrire: bool,
    #[serde(default)]
    pub raison_lecture_seule: Option<String>,
    pub peut_moderer: bool,
    pub peut_quitter: bool,
    pub mention: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageFilClasse {
    pub id: Uuid,
    pub auteur: String,
    pub auteur_eleve: bool,
    pub de_moi: bool,
    pub corps: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub retire: bool,
    #[serde(default)]
    pub signalements: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ClasseOuvrableFil {
    pub classe_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub fil_classe_id: Option<Uuid>,
    #[serde(default)]
    pub fil_delegues_id: Option<Uuid>,
    pub delegues: i64,
}

#[derive(Deserialize)]
struct Cree {
    id: Uuid,
}

const BASE: &str = "/messagerie/classes";

impl ApiClient {
    pub async fn fils_classe(&self) -> Result<Vec<FilClasse>, ApiError> {
        self.appel(Methode::Get, BASE, None).await
    }
    pub async fn fils_classe_ouvrables(&self) -> Result<Vec<ClasseOuvrableFil>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/ouvrables"), None)
            .await
    }
    pub async fn fils_classe_ouvrir(
        &self,
        classe_id: Uuid,
        nature: &str,
        titre: &str,
        message: &str,
    ) -> Result<Uuid, ApiError> {
        let corps =
            json!({ "classe_id": classe_id, "nature": nature, "titre": titre, "message": message });
        let r: Cree = self.appel(Methode::Post, BASE, Some(corps)).await?;
        Ok(r.id)
    }
    pub async fn fils_classe_detail(&self, id: Uuid) -> Result<DetailFilClasse, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/{id}"), None)
            .await
    }
    pub async fn fils_classe_messages(
        &self,
        id: Uuid,
        avant: Option<Uuid>,
    ) -> Result<Vec<MessageFilClasse>, ApiError> {
        let q = avant.map(|a| format!("?avant={a}")).unwrap_or_default();
        self.appel(Methode::Get, &format!("{BASE}/{id}/messages{q}"), None)
            .await
    }
    pub async fn fils_classe_ecrire(
        &self,
        id: Uuid,
        message_id: Uuid,
        corps: &str,
    ) -> Result<(), ApiError> {
        let b = json!({ "id": message_id, "corps": corps });
        let _: Cree = self
            .appel(Methode::Post, &format!("{BASE}/{id}/messages"), Some(b))
            .await?;
        Ok(())
    }
    pub async fn fils_classe_lu(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &format!("{BASE}/{id}/lu"), Some(json!({})))
            .await
    }
    pub async fn fils_classe_sourdine(&self, id: Uuid, muet: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            &format!("{BASE}/{id}/sourdine"),
            Some(json!({ "muet": muet })),
        )
        .await
    }
    pub async fn fils_classe_presence(&self, id: Uuid, quitte: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            &format!("{BASE}/{id}/presence"),
            Some(json!({ "quitte": quitte })),
        )
        .await
    }
    pub async fn fils_classe_reponses(&self, id: Uuid, ouvertes: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            &format!("{BASE}/{id}/reponses"),
            Some(json!({ "ouvertes": ouvertes })),
        )
        .await
    }
    pub async fn fils_classe_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("{BASE}/{id}/cloture"),
            Some(json!({})),
        )
        .await
    }
    pub async fn fils_classe_retirer(&self, message: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Delete, &format!("{BASE}/messages/{message}"), None)
            .await
    }
    pub async fn fils_classe_signaler(&self, message: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("{BASE}/messages/{message}/signalement"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
    pub async fn fils_classe_classer_signalements(&self, message: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Delete,
            &format!("{BASE}/messages/{message}/signalement"),
            None,
        )
        .await
    }
}
