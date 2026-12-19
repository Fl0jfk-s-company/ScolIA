//! Service du premier degré (socle 50) : routes `/ecoles/*` d'`ent-api`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::{
    ApiClient, ApiError, AppelEcoleApi, EcoleProfilApi, LigneAppelEcoleSaisieApi, Methode,
};

impl ApiClient {
    /// `GET /ecoles` : profils des écoles de l'établissement.
    pub async fn ecoles(&self) -> Result<Vec<EcoleProfilApi>, ApiError> {
        self.appel(Methode::Get, "/ecoles", None).await
    }

    /// `POST /ecoles/appels` : ouvre (ou retrouve) l'appel d'une classe pour une demi-journée.
    pub async fn ouvrir_appel_ecole(
        &self,
        classe_id: Uuid,
        jour: NaiveDate,
        demi_journee: &str,
    ) -> Result<AppelEcoleApi, ApiError> {
        let corps = serde_json::json!({ "classe_id": classe_id, "jour": jour, "demi_journee": demi_journee });
        self.appel(Methode::Post, "/ecoles/appels", Some(corps))
            .await
    }

    /// `POST /ecoles/appels/{id}/lignes` : saisit les statuts des élèves.
    pub async fn saisir_appel_ecole(
        &self,
        appel: Uuid,
        lignes: &[LigneAppelEcoleSaisieApi],
    ) -> Result<AppelEcoleApi, ApiError> {
        let corps = serde_json::json!({ "lignes": lignes });
        self.appel(
            Methode::Post,
            &format!("/ecoles/appels/{appel}/lignes"),
            Some(corps),
        )
        .await
    }

    /// `POST /ecoles/appels/{id}/cloturer`.
    pub async fn cloturer_appel_ecole(&self, appel: Uuid) -> Result<AppelEcoleApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ecoles/appels/{appel}/cloturer"),
            None,
        )
        .await
    }

    /// `POST /ecoles/appels/{id}/rouvrir` : correction motivée d'un appel clôturé.
    pub async fn rouvrir_appel_ecole(
        &self,
        appel: Uuid,
        motif: &str,
    ) -> Result<AppelEcoleApi, ApiError> {
        let corps = serde_json::json!({ "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/ecoles/appels/{appel}/rouvrir"),
            Some(corps),
        )
        .await
    }
}
