//! Socle 49 (paie), lot RH12b : les calculs de paie (`/paie/calculs*`) d'`ent-api`, inchangés. Types d'`ent-types`
//! (`paie_rh`, `paie_rh16`).

use ent_types::paie_rh::CalculPaieDto;
use ent_types::paie_rh16::{CalculsPaieDto, ValidationCalculDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paie/calculs` : les employeurs et les calculs (totaux seulement).
    pub async fn paie_calculs(&self) -> Result<CalculsPaieDto, ApiError> {
        self.appel(Methode::Get, "/paie/calculs", None).await
    }

    /// `GET /paie/calculs/{id}` : le calcul et ses bulletins.
    pub async fn paie_calcul(&self, id: Uuid) -> Result<CalculPaieDto, ApiError> {
        self.appel(Methode::Get, &format!("/paie/calculs/{id}"), None)
            .await
    }

    /// `POST /paie/calculs` : calcule la paie du mois de l'employeur (sans variables : elles viennent des saisies validées).
    pub async fn paie_calculer(
        &self,
        employeur_id: Uuid,
        annee: i32,
        mois: u32,
    ) -> Result<CalculPaieDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/calculs",
            Some(json!({ "employeur_id": employeur_id, "annee": annee, "mois": mois, "variables": [] })),
        )
        .await
    }

    /// `POST /paie/calculs/{id}/validation` : valide, puis dépose les bulletins au coffre des salariés.
    pub async fn paie_valider(&self, id: Uuid) -> Result<ValidationCalculDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/calculs/{id}/validation"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /paie/calculs/{id}/deposer-bulletins` : rejoue le dépôt des bulletins d'un calcul validé.
    pub async fn paie_deposer_bulletins(
        &self,
        id: Uuid,
    ) -> Result<ent_types::paie_rh16::DepotBulletinsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/calculs/{id}/deposer-bulletins"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /paie/calculs/{id}/annulation` : annule un calcul non validé, avec un motif.
    pub async fn paie_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/calculs/{id}/annulation"),
                Some(json!({ "motif": motif })),
            )
            .await?;
        Ok(())
    }
}
