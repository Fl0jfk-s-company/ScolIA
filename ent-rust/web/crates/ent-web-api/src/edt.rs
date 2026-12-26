//! Service emploi du temps : routes existantes d'`ent-api`.

use chrono::NaiveDate;

use crate::{ApiClient, ApiError, Creneau, Methode};

impl ApiClient {
    /// `GET /edt/mes-creneaux?jour=` : séances de la personne connectée ce jour-là
    /// (remplacements compris, filtrés par le serveur selon le rôle).
    pub async fn mes_creneaux(&self, jour: NaiveDate) -> Result<Vec<Creneau>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/mes-creneaux?jour={jour}"),
            None,
        )
        .await
    }

    /// `GET /edt/mes-creneaux/appels-faits` : mes séances dont l'appel est fait.
    pub async fn mes_appels_faits(&self, jour: NaiveDate) -> Result<Vec<uuid::Uuid>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/mes-creneaux/appels-faits?jour={jour}"),
            None,
        )
        .await
    }
}

impl crate::ApiClient {
    /// `POST /edt/import` : aperçu (`dry_run`) ou ajout des créneaux d'un tableau collé.
    pub async fn importer_edt(
        &self,
        b: &ent_types::edt::ImportEdtBody,
    ) -> Result<ent_types::edt::ResultatImportEdtDto, crate::ApiError> {
        let corps =
            serde_json::to_value(b).map_err(|e| crate::ApiError::Decodage(e.to_string()))?;
        self.appel(crate::Methode::Post, "/edt/import", Some(corps))
            .await
    }
}
