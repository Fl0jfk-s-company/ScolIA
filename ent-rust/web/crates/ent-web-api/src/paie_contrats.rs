//! Socle 49 (paie), salariés et contrats : les routes `/rh/salaries/{id}/contrats`, `/rh/contrats/{id}/signature` et
//! `/rh/contrats/{id}/remunerations` d'`ent-api`, inchangées. Les corps `PreparerContratBody` et `SignerBody` ne sont que
//! désérialisables côté `ent-types` : le client les envoie en JSON construit à la main (mêmes noms de champs).

use chrono::NaiveDate;
use ent_types::paie_rh::{AvenantDto, ContratDto, RemunerationDto, SalarieDto};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/salaries/{id}/contrats` : les contrats d'un salarié, avec la quotité en vigueur (`rh.dossier.lire`).
    pub async fn rh_contrats(&self, salarie: Uuid) -> Result<Vec<ContratDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/contrats"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/contrats` : prépare un contrat, sans le signer (`rh.contrat.preparer`). `corps` : voir
    /// `PreparerContratBody` (le modèle d'écran le construit et le teste).
    pub async fn rh_preparer_contrat(
        &self,
        salarie: Uuid,
        corps: Value,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/contrats"),
            Some(corps),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/signature` : date des deux signatures, attestée par la direction (`rh.contrat.signer`).
    pub async fn rh_signer_contrat(
        &self,
        contrat: Uuid,
        signe_salarie_le: NaiveDate,
        signe_employeur_le: NaiveDate,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/signature"),
            Some(json!({ "signe_salarie_le": signe_salarie_le, "signe_employeur_le": signe_employeur_le })),
        )
        .await
    }

    /// `GET /rh/contrats/{id}/remunerations` : l'historique de la rémunération de référence (`paie.lire_remunerations`).
    pub async fn rh_remunerations(&self, contrat: Uuid) -> Result<Vec<RemunerationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/contrats/{contrat}/remunerations"),
            None,
        )
        .await
    }

    /// `POST /rh/contrats/{id}/remunerations` : fixe la rémunération à partir d'une date (`paie.remunerations.gerer`).
    pub async fn rh_fixer_remuneration(
        &self,
        contrat: Uuid,
        du: NaiveDate,
        salaire_base_mensuel_centimes: i64,
    ) -> Result<RemunerationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/remunerations"),
            Some(
                json!({ "du": du, "salaire_base_mensuel_centimes": salaire_base_mensuel_centimes }),
            ),
        )
        .await
    }

    /// `POST /rh/salaries` : fait d'un agent un salarié d'un employeur (`rh.dossier.gerer`). Le NIR est scellé par le
    /// serveur et n'est jamais renvoyé.
    pub async fn rh_enroler_salarie(
        &self,
        agent_id: Uuid,
        employeur_id: Uuid,
        matricule: &str,
        nir: &str,
    ) -> Result<SalarieDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/salaries",
            Some(json!({ "agent_id": agent_id, "employeur_id": employeur_id, "matricule": matricule, "nir": nir })),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/avenants` : prépare un avenant à un contrat signé (`rh.contrat.preparer`).
    pub async fn rh_preparer_avenant(
        &self,
        contrat: Uuid,
        corps: Value,
    ) -> Result<AvenantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/avenants"),
            Some(corps),
        )
        .await
    }

    /// `POST /rh/avenants/{id}/signature` : date de signature d'un avenant (`rh.contrat.signer`).
    pub async fn rh_signer_avenant(
        &self,
        avenant: Uuid,
        signe_le: NaiveDate,
    ) -> Result<AvenantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/avenants/{avenant}/signature"),
            Some(json!({ "signe_le": signe_le })),
        )
        .await
    }

    /// `POST /rh/contrats/{id}/fin` : rupture ou arrivée du terme (`rh.dossier.gerer`).
    pub async fn rh_terminer_contrat(
        &self,
        contrat: Uuid,
        fin_le: NaiveDate,
        motif: &str,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/contrats/{contrat}/fin"),
            Some(json!({ "fin_le": fin_le, "motif": motif })),
        )
        .await
    }
}
