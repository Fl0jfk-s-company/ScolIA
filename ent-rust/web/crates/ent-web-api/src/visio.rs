//! Visio (socle 33, lot VI1) : les routes d'`ent-api` sous `/visio`.
//! L'établissement et l'acteur viennent de la session ; le serveur vérifie les droits et applique les règles.
//! Seule l'entrée d'un invité sans compte se fait sans session : le lien et le code font foi.

use chrono::{DateTime, NaiveDate, Utc};
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réponse à une demande d'entrée. Le jeton vaut 2 minutes : on le passe au client média et on le laisse tomber ;
/// `Debug` le masque et le type n'est ni `Clone` ni `Serialize`.
#[derive(Deserialize)]
pub struct EntreeVisio {
    /// `attente` ou `admis`.
    pub etat: String,
    /// Absent pour un invité.
    #[serde(default)]
    pub session_id: Option<Uuid>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub jeton: Option<String>,
    #[serde(default)]
    pub role: Option<String>,
}

impl std::fmt::Debug for EntreeVisio {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EntreeVisio")
            .field("etat", &self.etat)
            .field("role", &self.role)
            .field("jeton", &self.jeton.as_ref().map(|_| "(masqué)"))
            .finish_non_exhaustive()
    }
}

/// Une salle du jour où la personne est attendue.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SalleDuJourVisio {
    /// `seance`, `rdv`, `conseil`…
    pub contexte: String,
    pub contexte_id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub hote: bool,
}

/// Un appel qui sonne pour la personne.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AppelEntrantVisio {
    pub appel_id: Uuid,
    pub conversation_id: Uuid,
    pub appelant: String,
    pub le: DateTime<Utc>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct ParticipantSalleVisio {
    pub personne_id: Uuid,
    pub nom: String,
    pub role: String,
    pub invite: bool,
    pub admis: bool,
    #[serde(default)]
    pub main_levee: bool,
    #[serde(default)]
    pub parole_retiree: bool,
    #[serde(default)]
    pub partage_autorise: bool,
    #[serde(default)]
    pub interprete: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageSalleVisio {
    pub id: Uuid,
    pub auteur_id: Uuid,
    pub destinataire_id: Option<Uuid>,
    /// `message`, `reaction` ou `annonce`.
    pub nature: String,
    pub texte: String,
    pub le: DateTime<Utc>,
}

/// État d'une session (les personnes en attente ne sont listées qu'à l'hôte).
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct EtatSessionVisio {
    pub participants: Vec<ParticipantSalleVisio>,
    /// `hote`, `cohote`, `participant` ou `observateur`.
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub verrouillee: bool,
    #[serde(default)]
    pub chat_ouvert: bool,
    #[serde(default)]
    pub micros_verrouilles: bool,
    #[serde(default)]
    pub cameras_verrouillees: bool,
    #[serde(default)]
    pub messages: Vec<MessageSalleVisio>,
    /// Signalements non traités (hôtes seulement) : identifiant et motif.
    #[serde(default)]
    pub signalements: Vec<(Uuid, String)>,
    #[serde(default)]
    pub sous_groupe_id: Option<Uuid>,
}

/// Invitation envoyée : ni le lien ni le code ne sont rendus à l'invitant.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct InvitationEnvoyeeVisio {
    pub id: Uuid,
    pub destinataire: String,
    pub envoye: bool,
}

impl ApiClient {
    async fn visio_entree(&self, chemin: &str, corps: Value) -> Result<EntreeVisio, ApiError> {
        self.appel(Methode::Post, chemin, Some(corps)).await
    }

    async fn visio_geste(&self, chemin: &str, corps: Value) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Post, chemin, Some(corps))
            .await
            .map(|_| ())
    }

    /// `POST /visio/salles/{contexte}/{id}/rejoindre` : on peut redemander (salle d'attente).
    pub async fn visio_rejoindre(&self, contexte: &str, id: Uuid) -> Result<EntreeVisio, ApiError> {
        self.visio_entree(
            &format!("/visio/salles/{contexte}/{id}/rejoindre"),
            json!({}),
        )
        .await
    }

    /// `POST /visio/appels/conversation/{id}` : appeler les collègues d'une conversation.
    pub async fn visio_appeler(&self, conversation: Uuid) -> Result<EntreeVisio, ApiError> {
        self.visio_entree(
            &format!("/visio/appels/conversation/{conversation}"),
            json!({}),
        )
        .await
    }

    /// `POST /visio/appels/{id}/reponse` avec `accepte` : répondre et entrer.
    pub async fn visio_decrocher(&self, appel: Uuid) -> Result<EntreeVisio, ApiError> {
        self.visio_entree(
            &format!("/visio/appels/{appel}/reponse"),
            json!({ "accepte": true }),
        )
        .await
    }

    pub async fn visio_refuser_appel(&self, appel: Uuid) -> Result<(), ApiError> {
        self.visio_geste(
            &format!("/visio/appels/{appel}/reponse"),
            json!({ "accepte": false }),
        )
        .await
    }

    /// `POST /visio/invitation/entrer` : sans session, avec le lien reçu et le code.
    pub async fn visio_entrer_invite(
        &self,
        lien: &str,
        code: &str,
    ) -> Result<EntreeVisio, ApiError> {
        self.visio_entree(
            "/visio/invitation/entrer",
            json!({ "lien": lien, "code": code }),
        )
        .await
    }

    pub async fn visio_du_jour(&self, jour: NaiveDate) -> Result<Vec<SalleDuJourVisio>, ApiError> {
        self.appel(Methode::Get, &format!("/visio/du-jour?jour={jour}"), None)
            .await
    }

    pub async fn visio_appels_entrants(&self) -> Result<Vec<AppelEntrantVisio>, ApiError> {
        self.appel(Methode::Get, "/visio/appels/entrants", None)
            .await
    }

    pub async fn visio_etat_session(&self, session: Uuid) -> Result<EtatSessionVisio, ApiError> {
        self.appel(Methode::Get, &format!("/visio/sessions/{session}"), None)
            .await
    }

    /// Admettre ou refuser, nominativement (hôte).
    pub async fn visio_admission(
        &self,
        session: Uuid,
        personne: Uuid,
        admettre: bool,
    ) -> Result<(), ApiError> {
        self.visio_geste(
            &format!("/visio/sessions/{session}/admission"),
            json!({ "personne_id": personne, "admettre": admettre }),
        )
        .await
    }

    /// Sortie de la personne (heure de sortie notée).
    pub async fn visio_quitter(&self, session: Uuid) -> Result<(), ApiError> {
        self.visio_geste(&format!("/visio/sessions/{session}/quitter"), json!({}))
            .await
    }

    /// Terminer pour tous (hôte).
    pub async fn visio_terminer(&self, session: Uuid) -> Result<(), ApiError> {
        self.visio_geste(&format!("/visio/sessions/{session}/terminer"), json!({}))
            .await
    }

    /// Inviter par son adresse une personne sans compte (hôte, droit `visio.inviter_externe`).
    pub async fn visio_inviter(
        &self,
        contexte: &str,
        id: Uuid,
        nom: &str,
        adresse: &str,
        interprete: bool,
    ) -> Result<InvitationEnvoyeeVisio, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/visio/salles/{contexte}/{id}/invitations"),
            Some(json!({ "nom_affiche": nom, "adresse": adresse, "interprete": interprete })),
        )
        .await
    }

    pub async fn visio_revoquer_invitation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<Value>(Methode::Delete, &format!("/visio/invitations/{id}"), None)
            .await
            .map(|_| ())
    }
}
