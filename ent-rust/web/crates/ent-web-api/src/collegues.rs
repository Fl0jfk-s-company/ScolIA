//! Messagerie entre membres du personnel (`/messagerie/collegues` d'`ent-api`). Droits et règles restent au serveur.

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CollegueAnnuaire {
    pub user_id: Uuid,
    pub nom: String,
    pub role: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConversationCollegue {
    pub id: Uuid,
    /// `direct` ou `salon`.
    pub nature: String,
    pub nom: String,
    #[serde(default)]
    pub description: String,
    pub visibilite: String,
    #[serde(default)]
    pub general: bool,
    pub dernier_message_le: String,
    #[serde(default)]
    pub dernier_extrait: Option<String>,
    pub non_lus: i64,
    /// `tout` ou `rien`.
    pub avis: String,
    pub membre: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreCollegue {
    pub user_id: Uuid,
    pub nom: String,
    #[serde(default)]
    pub gerant: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DetailCollegue {
    pub conversation: ConversationCollegue,
    pub membres: Vec<MembreCollegue>,
    pub peut_gerer: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PieceCollegue {
    pub id: Uuid,
    pub nom: String,
    pub mime: String,
    pub taille: i64,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageCollegue {
    pub id: Uuid,
    pub auteur_nom: String,
    pub corps: String,
    #[serde(default)]
    pub reponse_a: Option<Uuid>,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    #[serde(default)]
    pub modifie_le: Option<String>,
    pub retire: bool,
    pub de_moi: bool,
    #[serde(default)]
    pub pieces: Vec<PieceCollegue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageCollegues {
    pub salons_libres: bool,
    pub email_secours: bool,
    pub email_delai_minutes: i32,
    pub conservation_mois: i32,
}

#[derive(Deserialize)]
struct Cree {
    id: Uuid,
}

const BASE: &str = "/messagerie/collegues";

impl ApiClient {
    /// Écriture sans corps de réponse (204).
    async fn appel_vide(
        &self,
        m: Methode,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        self.appel::<()>(m, chemin, corps).await
    }

    pub async fn collegues_telecharger(&self, piece: Uuid) -> Result<Vec<u8>, ApiError> {
        let url = self.url(&format!("{BASE}/pieces/{piece}"));
        let (statut, octets) = crate::transport::envoyer_octets(&url, self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn collegues_annuaire(&self) -> Result<Vec<CollegueAnnuaire>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/annuaire"), None)
            .await
    }
    pub async fn collegues_conversations(&self) -> Result<Vec<ConversationCollegue>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/conversations"), None)
            .await
    }
    pub async fn collegues_detail(&self, id: Uuid) -> Result<DetailCollegue, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/conversations/{id}"), None)
            .await
    }
    pub async fn collegues_messages(
        &self,
        id: Uuid,
        limite: u32,
        avant: Option<Uuid>,
    ) -> Result<Vec<MessageCollegue>, ApiError> {
        let avant = avant.map(|a| format!("&avant={a}")).unwrap_or_default();
        self.appel(
            Methode::Get,
            &format!("{BASE}/conversations/{id}/messages?limite={limite}{avant}"),
            None,
        )
        .await
    }
    pub async fn collegues_ouvrir(&self, user_id: Uuid) -> Result<ConversationCollegue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/directes"),
            Some(json!({ "user_id": user_id })),
        )
        .await
    }
    pub async fn collegues_creer_salon(
        &self,
        nom: &str,
        visibilite: &str,
        membres: &[Uuid],
    ) -> Result<ConversationCollegue, ApiError> {
        let corps = json!({ "nom": nom, "visibilite": visibilite, "membres": membres });
        self.appel(Methode::Post, &format!("{BASE}/salons"), Some(corps))
            .await
    }
    pub async fn collegues_ecrire(
        &self,
        conv: Uuid,
        id: Uuid,
        corps: &str,
        reponse_a: Option<Uuid>,
        avec_pieces: bool,
    ) -> Result<Uuid, ApiError> {
        let b =
            json!({ "id": id, "corps": corps, "reponse_a": reponse_a, "avec_pieces": avec_pieces });
        let r: Cree = self
            .appel(
                Methode::Post,
                &format!("{BASE}/conversations/{conv}/messages"),
                Some(b),
            )
            .await?;
        Ok(r.id)
    }
    pub async fn collegues_joindre(
        &self,
        message: Uuid,
        nom: &str,
        mime: &str,
        contenu_base64: &str,
    ) -> Result<(), ApiError> {
        let b = json!({ "nom": nom, "mime": mime, "contenu_base64": contenu_base64 });
        let _: PieceCollegue = self
            .appel(
                Methode::Post,
                &format!("{BASE}/messages/{message}/pieces"),
                Some(b),
            )
            .await?;
        Ok(())
    }
    pub async fn collegues_lu(&self, conv: Uuid, jusqua: Uuid) -> Result<(), ApiError> {
        self.appel_vide(
            Methode::Post,
            &format!("{BASE}/conversations/{conv}/lu"),
            Some(json!({ "message_id": jusqua })),
        )
        .await
    }
    pub async fn collegues_avis(&self, conv: Uuid, avis: &str) -> Result<(), ApiError> {
        self.appel_vide(
            Methode::Put,
            &format!("{BASE}/conversations/{conv}/avis"),
            Some(json!({ "avis": avis })),
        )
        .await
    }
    pub async fn collegues_corriger(&self, message: Uuid, corps: &str) -> Result<(), ApiError> {
        self.appel_vide(
            Methode::Put,
            &format!("{BASE}/messages/{message}"),
            Some(json!({ "corps": corps })),
        )
        .await
    }
    pub async fn collegues_retirer(&self, message: Uuid) -> Result<(), ApiError> {
        self.appel_vide(Methode::Delete, &format!("{BASE}/messages/{message}"), None)
            .await
    }
    pub async fn collegues_ajouter(&self, conv: Uuid, users: &[Uuid]) -> Result<(), ApiError> {
        let b = json!({ "user_ids": users });
        self.appel_vide(
            Methode::Post,
            &format!("{BASE}/conversations/{conv}/membres"),
            Some(b),
        )
        .await
    }
    pub async fn collegues_retirer_membre(&self, conv: Uuid, user: Uuid) -> Result<(), ApiError> {
        self.appel_vide(
            Methode::Delete,
            &format!("{BASE}/conversations/{conv}/membres/{user}"),
            None,
        )
        .await
    }
    pub async fn collegues_fermer(&self, conv: Uuid) -> Result<(), ApiError> {
        self.appel_vide(
            Methode::Delete,
            &format!("{BASE}/conversations/{conv}"),
            None,
        )
        .await
    }
    pub async fn collegues_reglage(&self) -> Result<ReglageCollegues, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/reglage"), None)
            .await
    }
    pub async fn collegues_definir_reglage(
        &self,
        r: &ReglageCollegues,
    ) -> Result<ReglageCollegues, ApiError> {
        let b = serde_json::to_value(r).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, &format!("{BASE}/reglage"), Some(b))
            .await
    }
}
