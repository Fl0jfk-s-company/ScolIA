//! Messagerie, gestes sur une conversation (socle 16) : signalement, sourdine, correction, retrait, gel, mots à signer,
//! réglage « qui peut écrire à qui ». Les droits sont décidés par le serveur.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Réponse de `GET /messages/flux`, limitée à ce que l'écran utilise.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FluxMessages {
    pub curseur: String,
    #[serde(default)]
    pub resynchro: bool,
    #[serde(default)]
    pub fils: Vec<serde_json::Value>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DestinataireApercu {
    pub nom_affiche: String,
    #[serde(default)]
    pub lien: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ConversationApercu {
    pub numero: usize,
    #[serde(default)]
    pub destinataires: Vec<DestinataireApercu>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApercuDestinataires {
    /// Énumération du serveur (`{"Permis": …}` ou `{"Refuse": …}`).
    pub decision: serde_json::Value,
    #[serde(default)]
    pub destinataire_est_l_eleve: bool,
    #[serde(default)]
    pub conversations: Vec<ConversationApercu>,
    #[serde(default)]
    pub exclus: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignalementPose {
    pub fil_gele: bool,
    /// Numéro à rappeler (3018 harcèlement, 119 maltraitance).
    #[serde(default)]
    pub rappel: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignalementOuvert {
    pub id: Uuid,
    pub fil_id: Uuid,
    pub motif: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

/// Mot du carnet (`MotVue` du serveur), limité à ce que l'écran utilise.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MotCarnet {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub eleve_id: Uuid,
    pub type_mot: String,
    pub corps: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub signature_requise: bool,
    pub signature_complete: bool,
    pub signe_par_moi: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MotASigner {
    pub message_id: Uuid,
    pub fil_id: Uuid,
    pub eleve_id: Uuid,
    pub type_mot: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub signatures_recues: i64,
    pub signatures_attendues: i64,
}

/// Réglage de la matrice « qui peut écrire à qui ».
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MatriceMessagerie {
    pub familles_vers_professeurs: bool,
    pub familles_vers_direction: bool,
    pub eleves_vers_professeurs: bool,
    /// `non`, `delegues` ou `classe`.
    pub eleves_vers_eleves: String,
    /// `non`, `repondre` ou `ouvrir`.
    pub aesh_vers_familles: String,
    pub secretariat_vers_majeurs: bool,
    pub pieces_familles: bool,
}

/// Aperçu d'un envoi à plusieurs familles : rien n'est parti tant qu'il n'est pas confirmé.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ApercuLotMessages {
    pub lot_id: Uuid,
    pub nb_eleves: usize,
    pub nb_fils: usize,
    pub eleves_hors_droits: usize,
    pub exclus: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Brouillon {
    pub id: Uuid,
    #[serde(default)]
    pub fil_id: Option<Uuid>,
    pub sujet: String,
    pub corps: String,
    pub maj_le: chrono::DateTime<chrono::Utc>,
}

/// Un signal de vigilance : des faits comptés, jamais le contenu d'un message.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SignalVigilance {
    pub adulte_user_id: Uuid,
    pub eleve_id: Uuid,
    pub signaux: Vec<String>,
    /// Conversations concernées : point de départ d'une consultation motivée.
    #[serde(default)]
    pub fil_ids: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LotElimination {
    #[serde(default)]
    pub lot_id: Option<Uuid>,
    pub nb_fils: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilARedistribuer {
    pub fil_id: Uuid,
    /// `redistribuer` ou `clore`.
    pub action: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BilanRedistribution {
    pub redistribues: usize,
    pub clos: usize,
}

/// Carte d'action jointe à un message (code de nature, voir le serveur).
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct CarteAction {
    pub message_id: Uuid,
    pub nature: String,
}

/// Personne de l'établissement du fil actuellement absente (jamais le motif).
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct AbsentDuFil {
    pub nom: String,
    /// Dernier jour d'absence, `AAAA-MM-JJ`.
    pub jusqu_au: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Deserialize)]
pub struct ContexteFil {
    #[serde(default)]
    pub cartes: Vec<CarteAction>,
    #[serde(default)]
    pub absents: Vec<AbsentDuFil>,
}

#[derive(serde::Deserialize)]
struct IdentifiantCree {
    id: Uuid,
}

impl ApiClient {
    /// Suis-je référent de la vigilance ? (aucun refus à sonder)
    pub async fn vigilance_ouverte(&self) -> Result<bool, ApiError> {
        #[derive(serde::Deserialize)]
        struct Acces {
            ouvert: bool,
        }
        let r: Acces = self
            .appel(Methode::Get, "/messagerie/vigilance/acces", None)
            .await?;
        Ok(r.ouvert)
    }

    pub async fn vigilance_messagerie(&self) -> Result<Vec<SignalVigilance>, ApiError> {
        self.appel(Methode::Get, "/messagerie/vigilance", None)
            .await
    }

    pub async fn designer_referent_vigilance(&self, user_id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/vigilance/referents/{user_id}"),
            None,
        )
        .await
    }

    pub async fn retirer_referent_vigilance(&self, user_id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/messagerie/vigilance/referents/{user_id}"),
            None,
        )
        .await
    }

    /// `false` : la conversation était déjà gelée.
    pub async fn geler_conversation(&self, fil_id: Uuid, motif: &str) -> Result<bool, ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/fils/{fil_id}/gel"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
        .map(|v| v["pose"].as_bool().unwrap_or(false))
    }

    /// `false` : la conversation n'était pas gelée.
    pub async fn lever_gel_conversation(
        &self,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<bool, ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Delete,
            &format!("/messagerie/fils/{fil_id}/gel"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
        .map(|v| v["leve"].as_bool().unwrap_or(false))
    }

    pub async fn proposer_elimination(&self) -> Result<LotElimination, ApiError> {
        self.appel(Methode::Post, "/messagerie/elimination/lots", None)
            .await
    }

    pub async fn viser_elimination(
        &self,
        lot_id: Uuid,
        visa: &str,
    ) -> Result<LotElimination, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/elimination/lots/{lot_id}/viser"),
            Some(serde_json::json!({ "visa_reference": visa })),
        )
        .await
    }

    pub async fn fils_du_depart(&self, partant: Uuid) -> Result<Vec<FilARedistribuer>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/departs/{partant}/fils"),
            None,
        )
        .await
    }

    pub async fn redistribuer_depart(
        &self,
        partant: Uuid,
        successeur: Uuid,
    ) -> Result<BilanRedistribution, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/departs/{partant}/redistribuer"),
            Some(serde_json::json!({ "successeur_user_id": successeur })),
        )
        .await
    }

    /// Partage les conversations d'un absent avec son suppléant ; rend le nombre de conversations concernées.
    pub async fn suppleance_messagerie(
        &self,
        absent: Uuid,
        suppleant: Uuid,
        terminer: bool,
    ) -> Result<usize, ApiError> {
        #[derive(serde::Deserialize)]
        struct Suppleance {
            conversations: usize,
        }
        let geste = if terminer { "terminer" } else { "confier" };
        let r: Suppleance = self
            .appel(
                Methode::Post,
                &format!("/messagerie/suppleances/{absent}/{geste}"),
                Some(serde_json::json!({ "suppleant_user_id": suppleant })),
            )
            .await?;
        Ok(r.conversations)
    }

    pub async fn apercu_lot_messages(
        &self,
        eleves: &[Uuid],
        sujet: &str,
        corps: &str,
    ) -> Result<ApercuLotMessages, ApiError> {
        self.appel(
            Methode::Post,
            "/messagerie/lots/apercu",
            Some(serde_json::json!({ "eleves": eleves, "sujet": sujet, "corps": corps })),
        )
        .await
    }

    /// Le texte est renvoyé : le serveur refuse s'il diffère de l'aperçu.
    pub async fn confirmer_lot_messages(
        &self,
        lot_id: Uuid,
        sujet: &str,
        corps: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/lots/{lot_id}/confirmer"),
            Some(serde_json::json!({ "sujet": sujet, "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn brouillons_messages(&self) -> Result<Vec<Brouillon>, ApiError> {
        self.appel(Methode::Get, "/messagerie/brouillons", None)
            .await
    }

    pub async fn enregistrer_brouillon_reponse(
        &self,
        fil_id: Uuid,
        corps: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/messagerie/brouillons",
            Some(serde_json::json!({ "fil_id": fil_id, "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn envoyer_brouillon(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/brouillons/{id}/envoyer"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn supprimer_brouillon(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/messagerie/brouillons/{id}"),
            None,
        )
        .await
    }

    pub async fn repondre_plus_tard(
        &self,
        fil_id: Uuid,
        corps: &str,
        programme_le: chrono::DateTime<chrono::Utc>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/fils/{fil_id}/repondre-programme"),
            Some(serde_json::json!({ "corps": corps, "programme_le": programme_le })),
        )
        .await
        .map(|_| ())
    }

    /// Copie de ses propres échanges (droit d'accès).
    pub async fn mon_export_messagerie(&self) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Get, "/messagerie/mon-export", None)
            .await
    }

    pub async fn signaler_conversation(
        &self,
        fil_id: Uuid,
        motif: &str,
    ) -> Result<SignalementPose, ApiError> {
        self.signaler_message(fil_id, None, motif).await
    }

    /// `GET /messagerie/fils/{id}/contexte` : cartes d'action du fil et personnes de l'établissement absentes.
    pub async fn contexte_conversation(&self, fil_id: Uuid) -> Result<ContexteFil, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/fils/{fil_id}/contexte"),
            None,
        )
        .await
    }

    /// `POST /messagerie/messages/{id}/actions` : joint à son propre message un raccourci vers le geste attendu.
    pub async fn joindre_action(&self, message_id: Uuid, nature: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/actions"),
            Some(serde_json::json!({ "nature": nature })),
        )
        .await
        .map(|_| ())
    }

    /// Signale un message précis d'une conversation (ou toute la conversation si `message_id` est absent).
    pub async fn signaler_message(
        &self,
        fil_id: Uuid,
        message_id: Option<Uuid>,
        motif: &str,
    ) -> Result<SignalementPose, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/fils/{fil_id}/signalements"),
            Some(serde_json::json!({ "message_id": message_id, "motif": motif })),
        )
        .await
    }

    /// `POST /messagerie/fils/{id}/fusionner` : les messages de `absorbe` rejoignent `garde`, qui reste seul.
    pub async fn fusionner_conversations(
        &self,
        garde: Uuid,
        absorbe: Uuid,
    ) -> Result<usize, ApiError> {
        #[derive(serde::Deserialize)]
        struct Fusion {
            messages_deplaces: usize,
        }
        let f: Fusion = self
            .appel(
                Methode::Post,
                &format!("/messagerie/fils/{garde}/fusionner"),
                Some(serde_json::json!({ "absorbe": absorbe })),
            )
            .await?;
        Ok(f.messages_deplaces)
    }

    /// `POST /messagerie/fils/{id}/scinder` : le message et les suivants partent dans une nouvelle conversation.
    pub async fn scinder_conversation(
        &self,
        fil_id: Uuid,
        a_partir_du_message: Uuid,
        nouveau_sujet: &str,
    ) -> Result<Uuid, ApiError> {
        let cree: IdentifiantCree = self
            .appel(
                Methode::Post,
                &format!("/messagerie/fils/{fil_id}/scinder"),
                Some(serde_json::json!({
                    "a_partir_du_message": a_partir_du_message,
                    "nouveau_sujet": nouveau_sujet,
                })),
            )
            .await?;
        Ok(cree.id)
    }

    /// `POST /messagerie/fils/{id}/separer` : le responsable connecté obtient sa propre copie de la conversation
    /// commune ; les nouveaux messages ne sont plus partagés.
    pub async fn separer_conversation(&self, fil_id: Uuid) -> Result<Uuid, ApiError> {
        let cree: IdentifiantCree = self
            .appel(
                Methode::Post,
                &format!("/messagerie/fils/{fil_id}/separer"),
                Some(serde_json::json!({ "comptes": [] })),
            )
            .await?;
        Ok(cree.id)
    }

    /// `GET /messages/flux` : y a-t-il du nouveau depuis `apres` ? Jamais de contenu. Sans `apres`, rend seulement le
    /// curseur de départ.
    pub async fn flux_messagerie(&self, apres: Option<&str>) -> Result<FluxMessages, ApiError> {
        let chemin = match apres {
            Some(a) => format!("/messages/flux?apres={}", crate::encoder_requete(a)),
            None => "/messages/flux".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /messagerie/eleves/{id}/destinataires` : qui recevra le message du personnel à propos de cet élève.
    pub async fn apercu_destinataires_message(
        &self,
        eleve_id: Uuid,
    ) -> Result<ApercuDestinataires, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/eleves/{eleve_id}/destinataires"),
            None,
        )
        .await
    }

    pub async fn signalements_messagerie(&self) -> Result<Vec<SignalementOuvert>, ApiError> {
        self.appel(Methode::Get, "/messagerie/signalements", None)
            .await
    }

    /// `decision` : `classe`, `gel` ou `transmis`.
    pub async fn traiter_signalement(&self, id: Uuid, decision: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/signalements/{id}/traiter"),
            Some(serde_json::json!({ "decision": decision })),
        )
        .await
    }

    pub async fn muet_conversation(&self, fil_id: Uuid, muet: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messages/fils/{fil_id}/muet"),
            Some(serde_json::json!({ "muet": muet })),
        )
        .await
    }

    /// MSG-126 : l'élève quitte un fil d'équipe, de classe ou de délégués.
    pub async fn sortir_conversation(&self, fil_id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messages/fils/{fil_id}/sortir"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    /// Mention d'un fil encadré (élève mineur et adulte de l'établissement), sinon `None`.
    pub async fn mention_encadrement(&self, fil_id: Uuid) -> Result<Option<String>, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Get,
                &format!("/messages/fils/{fil_id}/encadrement"),
                None,
            )
            .await?;
        Ok(v.get("mention")
            .and_then(|m| m.as_str())
            .map(str::to_string))
    }

    /// Avertissement avant d'écrire à un parent à propos d'un élève majeur.
    pub async fn alerte_redaction(
        &self,
        fil_id: Uuid,
        brouillon: &str,
    ) -> Result<Option<String>, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/messages/fils/{fil_id}/alerte-redaction"),
                Some(serde_json::json!({ "brouillon": brouillon })),
            )
            .await?;
        Ok(v.get("message")
            .and_then(|m| m.as_str())
            .map(str::to_string))
    }

    pub async fn corriger_message(&self, message_id: Uuid, corps: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/corriger"),
            Some(serde_json::json!({ "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn retirer_message(&self, message_id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/messages/{message_id}/retirer"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    pub async fn mots_a_signer(&self) -> Result<Vec<MotASigner>, ApiError> {
        self.appel(Methode::Get, "/messages/mots/a-signer", None)
            .await
    }

    /// `GET /eleves/{id}/carnet-messagerie` : le carnet tel que ce compte le voit.
    pub async fn carnet_eleve(&self, eleve_id: Uuid) -> Result<Vec<MotCarnet>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve_id}/carnet-messagerie"),
            None,
        )
        .await
    }

    pub async fn signer_mot(&self, message_id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messages/mots/{message_id}/signer"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn matrice_messagerie(&self) -> Result<MatriceMessagerie, ApiError> {
        self.appel(Methode::Get, "/messagerie/matrice", None).await
    }

    pub async fn definir_matrice_messagerie(
        &self,
        m: &MatriceMessagerie,
    ) -> Result<MatriceMessagerie, ApiError> {
        let corps = serde_json::to_value(m).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/messagerie/matrice", Some(corps))
            .await
    }
}
