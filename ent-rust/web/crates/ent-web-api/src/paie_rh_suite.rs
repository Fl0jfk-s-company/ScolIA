//! Socle 49 (paie), lots RH2c, RH8 et RH17 : lectures et gestes des routes `/rh/postes`, `/rh/registre-unique`,
//! `/rh/dpae/manquantes`, `/rh/entretiens/echeances` et `/paie/dsn` d'`ent-api`, inchangés. Types d'`ent-types::paie_rh`.

use chrono::NaiveDate;
use ent_types::paie_rh::{
    DpaeManquanteDto, DsnDto, EcheanceEntretienDto, PosteDto, RegistreLigneDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paie/dsn` : déclarations enregistrées de l'établissement.
    pub async fn paie_dsn_liste(&self) -> Result<Vec<DsnDto>, ApiError> {
        self.appel(Methode::Get, "/paie/dsn", None).await
    }

    /// `POST /paie/dsn/{id}/depot` : marque la DSN déposée (dépôt manuel), avec une motivation par anomalie non bloquante.
    pub async fn paie_dsn_deposer(
        &self,
        id: Uuid,
        deposee_le: NaiveDate,
        motivations: &[(String, String)],
    ) -> Result<DsnDto, ApiError> {
        let m: Vec<_> = motivations
            .iter()
            .map(|(code, motif)| json!({ "code": code, "motif": motif }))
            .collect();
        self.appel(
            Methode::Post,
            &format!("/paie/dsn/{id}/depot"),
            Some(json!({ "deposee_le": deposee_le, "motivations": m })),
        )
        .await
    }

    /// `GET /rh/postes` : postes à pourvoir et fermés.
    pub async fn rh_postes(&self) -> Result<Vec<PosteDto>, ApiError> {
        self.appel(Methode::Get, "/rh/postes", None).await
    }

    /// `POST /rh/postes` : ouvre un poste à pourvoir.
    pub async fn rh_poste_ouvrir(
        &self,
        intitule: &str,
        type_contrat: &str,
        quotite_bps: i32,
        ouvert_le: NaiveDate,
    ) -> Result<PosteDto, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/postes",
            Some(json!({
                "intitule": intitule,
                "type_contrat": type_contrat,
                "quotite_bps": quotite_bps,
                "ouvert_le": ouvert_le,
            })),
        )
        .await
    }

    /// `POST /rh/postes/{id}/fermeture` : ferme le poste.
    pub async fn rh_poste_fermer(&self, id: Uuid, le: NaiveDate) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/rh/postes/{id}/fermeture?le={le}"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    /// `GET /rh/registre-unique?au=` : registre unique du personnel, dérivé des contrats.
    pub async fn rh_registre_unique(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<RegistreLigneDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/registre-unique?au={au}"), None)
            .await
    }

    /// `GET /rh/dpae/manquantes?au=` : contrats sans accusé de DPAE.
    pub async fn rh_dpae_manquantes(
        &self,
        au: NaiveDate,
    ) -> Result<Vec<DpaeManquanteDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/dpae/manquantes?au={au}"), None)
            .await
    }

    /// `GET /rh/entretiens/echeances` : entretiens professionnels à tenir ou en retard.
    pub async fn rh_entretiens_echeances(
        &self,
        au: NaiveDate,
        horizon_jours: u32,
    ) -> Result<Vec<EcheanceEntretienDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/entretiens/echeances?au={au}&horizon_jours={horizon_jours}"),
            None,
        )
        .await
    }
}
