//! Socle 49 (paie), lots RH16 et RH16c : mes bulletins (`/rh/moi/bulletins*`) et la consultation d'un bulletin individuel par la
//! direction (`/paie/salaries/{id}/bulletins`, `/paie/bulletins/{id}/consultation`) d'`ent-api`, inchangés. Types d'`ent-types::paie_rh16`.

use ent_types::paie_rh16::{
    BulletinConsulteDto, BulletinReferenceDto, ConsultationDirectionDto, MentionsEmployeurBody,
    MonBulletinDto, MonBulletinResumeDto, OppositionBulletinDto,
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

    /// `GET /rh/moi/bulletins/opposition` : mon choix sur le bulletin électronique.
    pub async fn rh_mon_opposition(&self) -> Result<OppositionBulletinDto, ApiError> {
        self.appel(Methode::Get, "/rh/moi/bulletins/opposition", None)
            .await
    }

    /// `PUT /rh/moi/bulletins/opposition` : poser ou lever mon opposition.
    pub async fn rh_definir_mon_opposition(
        &self,
        opposition: bool,
    ) -> Result<OppositionBulletinDto, ApiError> {
        self.appel(
            Methode::Put,
            "/rh/moi/bulletins/opposition",
            Some(json!({ "opposition": opposition })),
        )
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

    /// `PUT /paie/employeurs/{id}/mentions` : adresse et code APE portés au bulletin (`paie.calculer`).
    pub async fn paie_definir_mentions_employeur(
        &self,
        employeur: Uuid,
        corps: &MentionsEmployeurBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/paie/employeurs/{employeur}/mentions"),
            Some(serde_json::to_value(corps).map_err(|e| ApiError::Invalide(e.to_string()))?),
        )
        .await
    }
}

/// Adresse de téléchargement du PDF de mon bulletin (même origine, cookie de session joint par le navigateur).
pub fn lien_pdf_mon_bulletin(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/rh/moi/bulletins/{id}/pdf")
}

/// Certificat de travail d'un solde de tout compte (`paie.calculer`, jamais le sien).
pub fn lien_certificat_travail(solde: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/paie/soldes/{solde}/certificat-travail")
}

/// Reçu pour solde de tout compte (`paie.calculer`, jamais le sien).
pub fn lien_recu_solde(solde: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/paie/soldes/{solde}/recu")
}

/// Archive des bulletins d'un salarié, à lui remettre (`paie.calculer`).
pub fn lien_archive_du_salarie(salarie: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/paie/salaries/{salarie}/bulletins/archive")
}

/// Adresse de l'archive de mes bulletins (ZIP).
pub fn lien_archive_mes_bulletins() -> String {
    format!("{PREFIXE_RELAIS}/rh/moi/bulletins/archive")
}
