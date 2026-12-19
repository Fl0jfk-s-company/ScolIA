//! Messagerie, suivi de l'établissement (socle 16, lots M0b et M3) : messages des familles non traités
//! (MSG-329), plage calme (D24) et liens à vérifier après une interdiction de communication (D25).
//! Routes `/messages/non-traites`, `/messagerie/reglage`, `/messagerie/liens-a-verifier` et
//! `/messagerie/liens/{id}/verification` d'`ent-api` ; droits et règles restent au serveur.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::communication::FilBoite;
use crate::{ApiClient, ApiError, Methode};

/// Fil d'une famille resté sans réponse (`FilNonTraiteDto`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FilNonTraite {
    pub fil: FilBoite,
    /// Instant RFC 3339 du premier message sans réponse.
    pub en_attente_depuis: String,
}

/// Réglage de la plage calme d'un établissement (`ReglagePlageCalme`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglagePlageCalme {
    pub plage_calme: bool,
    /// Heure de début (12 à 23).
    pub debut_heure: i16,
    /// Heure de fin (0 à 11).
    pub fin_heure: i16,
    pub weekend: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

/// Lien familial créé après une interdiction de communication par libellé (`LienAVerifier`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienAVerifier {
    pub lien_id: Uuid,
    pub eleve_id: Uuid,
    pub interdiction_id: Uuid,
    pub cree_le: DateTime<Utc>,
}

/// Notification interne reçue (`NotificationDto` d'ent-api).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NotificationRecue {
    pub id: Uuid,
    #[serde(default)]
    pub eleve_id: Option<Uuid>,
    pub kind: String,
    pub titre: String,
    pub corps: String,
    pub lu: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Serialize)]
struct VerifierLienBody<'a> {
    interdiction_id: Uuid,
    confirmer: bool,
    motif: &'a str,
}

fn corps<T: Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /notifications` : mes notifications dans l'ENT (les 100 plus récentes).
    pub async fn mes_notifications_recues(&self) -> Result<Vec<NotificationRecue>, ApiError> {
        self.appel(Methode::Get, "/notifications", None).await
    }

    /// `GET /messages/non-traites` : messages des familles sans réponse, du plus ancien au plus récent.
    pub async fn messages_non_traites(&self, limite: u32) -> Result<Vec<FilNonTraite>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messages/non-traites?limite={limite}"),
            None,
        )
        .await
    }

    /// `GET /messagerie/reglage` : plage calme en vigueur (défaut national sans réglage).
    pub async fn reglage_plage_calme(&self) -> Result<ReglagePlageCalme, ApiError> {
        self.appel(Methode::Get, "/messagerie/reglage", None).await
    }

    /// `PUT /messagerie/reglage` : règle la plage calme (droit `notifications.gerer`).
    pub async fn definir_plage_calme(
        &self,
        reglage: &ReglagePlageCalme,
    ) -> Result<ReglagePlageCalme, ApiError> {
        self.appel(Methode::Put, "/messagerie/reglage", Some(corps(reglage)?))
            .await
    }

    /// `GET /messagerie/liens-a-verifier` : liens créés après une interdiction à vérifier.
    pub async fn liens_a_verifier(&self) -> Result<Vec<LienAVerifier>, ApiError> {
        self.appel(Methode::Get, "/messagerie/liens-a-verifier", None)
            .await
    }

    /// `POST /messagerie/liens/{id}/verification` : `confirmer` = la personne n'est pas visée.
    pub async fn verifier_lien_messagerie(
        &self,
        lien: Uuid,
        interdiction: Uuid,
        confirmer: bool,
        motif: &str,
    ) -> Result<(), ApiError> {
        let b = VerifierLienBody {
            interdiction_id: interdiction,
            confirmer,
            motif,
        };
        self.appel::<()>(
            Methode::Post,
            &format!("/messagerie/liens/{lien}/verification"),
            Some(corps(&b)?),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_fil_non_traite_se_lit_comme_le_serveur_l_ecrit() {
        let v = json!({
            "fil": {
                "id": Uuid::nil(), "eleve_id": Uuid::nil(), "sujet": "Absence de Léa",
                "created_at": "2026-12-01T08:00:00Z", "last_message_at": "2026-12-01T08:00:00Z",
                "archive": false, "priorite": "normale", "nb_non_lus": 1
            },
            "en_attente_depuis": "2026-12-01T08:00:00+00:00"
        });
        let f: FilNonTraite = serde_json::from_value(v).unwrap();
        assert_eq!(f.fil.sujet, "Absence de Léa");
    }

    #[test]
    fn le_reglage_part_tel_que_le_serveur_l_attend() {
        let r = ReglagePlageCalme {
            plage_calme: true,
            debut_heure: 20,
            fin_heure: 7,
            weekend: true,
            motif: None,
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["debut_heure"], 20);
        assert_eq!(v["plage_calme"], true);
    }

    #[test]
    fn un_lien_a_verifier_se_lit() {
        let v = json!({"lien_id": Uuid::nil(), "eleve_id": Uuid::nil(),
            "interdiction_id": Uuid::nil(), "cree_le": "2026-12-01T08:00:00Z"});
        assert!(serde_json::from_value::<LienAVerifier>(v).is_ok());
    }
}
