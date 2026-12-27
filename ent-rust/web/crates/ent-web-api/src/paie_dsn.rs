//! Socle 49 (paie), RH17 : production de la DSN par le serveur (`/paie/dsn/*`).

use ent_types::paie_dsn::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

impl ApiClient {
    /// `GET /paie/dsn/preparation`
    pub async fn paie_dsn_preparer(
        &self,
        employeur: Uuid,
        annee: i32,
        mois: i32,
    ) -> Result<PreparationDsnDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/dsn/preparation?employeur_id={employeur}&annee={annee}&mois={mois}"),
            None,
        )
        .await
    }

    /// `PUT /paie/dsn/parametres`
    pub async fn paie_dsn_parametrer(&self, p: &ParametresDsnDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/paie/dsn/parametres",
            serde_json::to_value(p).ok(),
        )
        .await
    }

    /// `PUT /paie/dsn/salaries`
    pub async fn paie_dsn_salarie_saisir(&self, s: &SalarieDsnDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/paie/dsn/salaries",
            serde_json::to_value(s).ok(),
        )
        .await
    }

    /// `POST /paie/dsn/generation`
    pub async fn paie_dsn_generer(&self, b: &GenererDsnBody) -> Result<GenerationDsnDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/dsn/generation",
            serde_json::to_value(b).ok(),
        )
        .await
    }

    /// `POST /paie/dsn/signalements`
    pub async fn paie_dsn_signaler(
        &self,
        b: &SignalementDsnBody,
    ) -> Result<GenerationDsnDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/dsn/signalements",
            serde_json::to_value(b).ok(),
        )
        .await
    }

    /// `GET /paie/dsn/{id}/anomalies`
    pub async fn paie_dsn_anomalies(&self, id: Uuid) -> Result<Vec<AnomalieLueDsnDto>, ApiError> {
        self.appel(Methode::Get, &format!("/paie/dsn/{id}/anomalies"), None)
            .await
    }
}

/// Adresse de téléchargement du fichier d'une DSN (même origine, cookie de session joint par le navigateur).
pub fn lien_fichier_dsn(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/paie/dsn/{id}/fichier")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_fichier_dsn_passe_par_le_relais() {
        assert!(lien_fichier_dsn(Uuid::nil()).starts_with("/web/api/paie/dsn/"));
    }
}
