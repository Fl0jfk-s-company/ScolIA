//! Socle 49, RH19d : virement des nets, IBAN demandé par le salarié, taux nationaux. Types d'`ent-types::paie_virements`.

use ent_types::paie_rh::{DemandeIbanDto, IdentifiantClairDto, SaisirParametreBody};
use ent_types::paie_virements::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn paie_virements_nets(&self) -> Result<VirementsNetsDto, ApiError> {
        self.appel(Methode::Get, "/paie/virements-nets", None).await
    }

    pub async fn paie_lot_nets(&self, id: Uuid) -> Result<LotNetsDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/paie/virements-nets/{id}"), None)
            .await
    }

    pub async fn paie_lot_nets_preparer(
        &self,
        b: &PreparerLotNetsBody,
    ) -> Result<LotNetsDetailDto, ApiError> {
        self.appel(Methode::Post, "/paie/virements-nets", Some(corps(b)?))
            .await
    }

    pub async fn paie_lot_nets_valider(
        &self,
        id: Uuid,
        mot_de_passe: &str,
    ) -> Result<LotNetsDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/virements-nets/{id}/validation"),
            Some(json!({ "mot_de_passe": mot_de_passe })),
        )
        .await
    }

    pub async fn paie_lot_nets_fichier(&self, id: Uuid) -> Result<FichierNetsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/virements-nets/{id}/fichier"),
            Some(json!({})),
        )
        .await
    }

    /// `geste` : `remise` ou `ecriture`.
    pub async fn paie_lot_nets_geste(
        &self,
        id: Uuid,
        geste: &str,
    ) -> Result<LotNetsDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/virements-nets/{id}/{geste}"),
            Some(json!({})),
        )
        .await
    }

    pub async fn paie_lot_nets_annuler(
        &self,
        id: Uuid,
        b: &AnnulerLotNetsBody,
    ) -> Result<LotNetsDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/virements-nets/{id}/annulation"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn rh_mes_ibans(&self) -> Result<Vec<MonIbanDto>, ApiError> {
        self.appel(Methode::Get, "/rh/moi/iban", None).await
    }

    pub async fn rh_demander_mon_iban(
        &self,
        salarie: Uuid,
        iban: &str,
        mot_de_passe: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/rh/moi/iban/{salarie}"),
                Some(json!({ "iban": iban, "mot_de_passe": mot_de_passe })),
            )
            .await?;
        Ok(())
    }

    pub async fn rh_ibans_a_valider(&self) -> Result<Vec<IbanAValiderDto>, ApiError> {
        self.appel(Methode::Get, "/rh/iban-a-valider", None).await
    }

    pub async fn rh_lire_iban_demande(&self, id: Uuid) -> Result<IdentifiantClairDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/iban-a-valider/{id}/lecture"),
            Some(json!({})),
        )
        .await
    }

    pub async fn rh_decider_iban_demande(
        &self,
        id: Uuid,
        accepter: bool,
        motif: Option<&str>,
    ) -> Result<DemandeIbanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/iban-demandes/{id}/decision"),
            Some(json!({ "accepter": accepter, "motif": motif })),
        )
        .await
    }

    pub async fn paie_taux_nationaux(&self) -> Result<TauxNationauxDto, ApiError> {
        self.appel(Methode::Get, "/paie/taux-nationaux", None).await
    }

    pub async fn paie_taux_saisir(&self, b: &SaisirParametreBody) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/paie/taux-nationaux", Some(corps(b)?))
            .await
    }

    pub async fn paie_taux_valider(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/taux-nationaux/{id}/validation"),
                Some(json!({})),
            )
            .await?;
        Ok(())
    }

    pub async fn paie_taux_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/paie/taux-nationaux/{id}"),
                None,
            )
            .await?;
        Ok(())
    }
}
