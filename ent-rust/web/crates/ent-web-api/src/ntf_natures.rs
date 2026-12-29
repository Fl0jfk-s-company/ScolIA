//! Réglage des avis par l'établissement (socle 8, N11) : routes `/notifications/natures` d'`ent-api`
//! (droit `notifications.parametrer`, vérifié par le serveur).

use serde::Deserialize;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NatureAvis {
    pub code: String,
    pub libelle: String,
    pub brique: String,
    /// La brique prévient (l'ancien chemin se tait pour cette nature).
    pub via_brique: bool,
    pub desactivee: bool,
    pub facultative: bool,
    /// Il existe un ancien circuit vers lequel revenir.
    #[serde(default = "vrai")]
    pub bascule_possible: bool,
}

fn vrai() -> bool {
    true
}

impl ApiClient {
    /// `GET /notifications/natures`.
    pub async fn natures_avis(&self) -> Result<Vec<NatureAvis>, ApiError> {
        self.appel(Methode::Get, "/notifications/natures", None)
            .await
    }

    /// `PUT /notifications/natures/{code}` : ne change que `via_brique`.
    pub async fn regler_nature_avis(
        &self,
        code: &str,
        via_brique: bool,
    ) -> Result<NatureAvis, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/notifications/natures/{code}"),
            Some(serde_json::json!({ "via_brique": via_brique })),
        )
        .await
    }
}
