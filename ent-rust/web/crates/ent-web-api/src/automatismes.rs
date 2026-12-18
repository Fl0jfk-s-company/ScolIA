//! Automatismes (socle 31, lot AU2) : routes `/automatismes` d'`ent-api`, inchangées.

use ent_types::automatismes::AutomatismeDto;
use serde_json::json;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /automatismes` : la page « Ce que ScolIA fait automatiquement ici ».
    pub async fn automatismes(&self) -> Result<Vec<AutomatismeDto>, ApiError> {
        self.appel(Methode::Get, "/automatismes", None).await
    }

    /// `POST /automatismes/{code}/reglage` (204) : `actif` absent = inchangé ; un paramètre = (code, valeur).
    pub async fn automatismes_regler(
        &self,
        code: &str,
        actif: Option<bool>,
        param: Option<(&str, i32)>,
    ) -> Result<(), ApiError> {
        let params: Vec<_> = param
            .into_iter()
            .map(|(c, v)| json!({ "code": c, "valeur": v }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/automatismes/{code}/reglage"),
            Some(json!({ "actif": actif, "params": params })),
        )
        .await
    }
}
