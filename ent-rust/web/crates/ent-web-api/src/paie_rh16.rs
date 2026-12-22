//! Socle 49 (paie), lots RH16 et RH16c : mes bulletins (`/rh/moi/bulletins*`) et la consultation d'un bulletin individuel par la
//! direction (`/paie/salaries/{id}/bulletins`, `/paie/bulletins/{id}/consultation`) d'`ent-api`, inchangés. Types d'`ent-types::paie_rh16`.

use ent_types::paie_rh16::{
    BulletinConsulteDto, BulletinReferenceDto, ConsultationDirectionDto, MonBulletinDto,
    MonBulletinResumeDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode, PREFIXE_RELAIS};

impl ApiClient {
    /// `GET /rh/moi/bulletins` : mes bulletins validés, le plus récent d'abord.
    pub async fn rh_mes_bulletins(&self) -> Result<Vec<MonBulletinResumeDto>, ApiError> {
        self.appel(Methode::Get, "/rh/moi/bulletins", None).await
    }

    /// `GET /rh/moi/bulletins/{id}` : le détail de mon bulletin (l'ouverture est journalisée côté serveur).
    pub async fn rh_mon_bulletin(&self, id: Uuid) -> Result<MonBulletinDto, ApiError> {
        self.appel(Methode::Get, &format!("/rh/moi/bulletins/{id}"), None)
            .await
    }

    /// `GET /rh/moi/bulletins/consultations` : qui, à la direction, a consulté mes bulletins.
    pub async fn rh_consultations_de_mes_bulletins(
        &self,
    ) -> Result<Vec<ConsultationDirectionDto>, ApiError> {
        self.appel(Methode::Get, "/rh/moi/bulletins/consultations", None)
            .await
    }

    /// `GET /paie/salaries/{id}/bulletins` : les bulletins validés d'un salarié, sans montant (`paie.bulletins.lire`).
    pub async fn paie_bulletins_du_salarie(
        &self,
        salarie: Uuid,
    ) -> Result<Vec<BulletinReferenceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/salaries/{salarie}/bulletins"),
            None,
        )
        .await
    }

    /// `POST /paie/bulletins/{id}/consultation` : consulte un bulletin individuel, sur motif obligatoire et journalisé.
    pub async fn paie_consulter_bulletin(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<BulletinConsulteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/bulletins/{id}/consultation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }
}

/// Adresse de téléchargement du PDF de mon bulletin (même origine, cookie de session joint par le navigateur).
pub fn lien_pdf_mon_bulletin(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/rh/moi/bulletins/{id}/pdf")
}
