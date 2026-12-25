//! Automatismes de facturation (routes `/finances/auto/*`) : le serveur décide de tout, ce client transporte.

use ent_types::finances_auto::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn fauto_brouillons(&self) -> Result<Vec<BrouillonTriDto>, ApiError> {
        self.appel(Methode::Get, "/finances/auto/brouillons", None)
            .await
    }

    pub async fn fauto_de_cote(&self, id: Uuid, cote: bool) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            &format!("/finances/auto/brouillons/{id}/de-cote"),
            Some(json!({ "mettre_de_cote": cote })),
        )
        .await
    }

    pub async fn fauto_actualiser(&self) -> Result<ActualisationDto, ApiError> {
        self.appel(Methode::Post, "/finances/auto/actualiser", None)
            .await
    }

    pub async fn fauto_controles(&self) -> Result<Vec<ControleDto>, ApiError> {
        self.appel(Methode::Get, "/finances/auto/controles", None)
            .await
    }

    pub async fn fauto_controle_normal(
        &self,
        annee: &str,
        eleve: Uuid,
        code: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/auto/controles/normal",
            Some(
                json!({ "annee_scolaire": annee, "eleve_id": eleve, "code": code, "motif": motif }),
            ),
        )
        .await
    }

    pub async fn fauto_exceptions(&self) -> Result<Vec<ExceptionDto>, ApiError> {
        self.appel(Methode::Get, "/finances/auto/exceptions", None)
            .await
    }

    pub async fn fauto_creer_exception(&self, b: &ExceptionBody) -> Result<ExceptionDto, ApiError> {
        self.appel(Methode::Post, "/finances/auto/exceptions", Some(json!(b)))
            .await
    }

    pub async fn fauto_decider_exception(
        &self,
        id: Uuid,
        decision: &str,
    ) -> Result<ExceptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/auto/exceptions/{id}/{decision}"),
            None,
        )
        .await
    }

    pub async fn fauto_credits(&self) -> Result<Vec<CreditDeductibleDto>, ApiError> {
        self.appel(Methode::Get, "/finances/auto/credits", None)
            .await
    }

    pub async fn fauto_deduire(&self, b: &DeductionsBody) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/auto/credits/deduire",
            Some(json!(b)),
        )
        .await
    }

    pub async fn fauto_reserver(&self, b: &ReserverCreditBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/auto/credits/reserver",
            Some(json!(b)),
        )
        .await
    }

    pub async fn fauto_pauses(&self) -> Result<Vec<PauseRelanceDto>, ApiError> {
        self.appel(Methode::Get, "/finances/auto/pauses", None)
            .await
    }

    pub async fn fauto_pauser(&self, b: &PauseRelanceBody) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/finances/auto/pauses", Some(json!(b)))
            .await
    }

    pub async fn fauto_lever_pause(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Delete,
            &format!("/finances/auto/pauses/{id}"),
            None,
        )
        .await
    }

    pub async fn fauto_confirmer_relances(
        &self,
        b: &RelancesLotBody,
    ) -> Result<RelancesLotDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/auto/relances/confirmer",
            Some(json!(b)),
        )
        .await
    }

    pub async fn fauto_reglages(&self) -> Result<ReglagesFacturationAutoDto, ApiError> {
        self.appel(Methode::Get, "/finances/auto/reglages", None)
            .await
    }

    pub async fn fauto_modifier_reglages(
        &self,
        r: &ReglagesFacturationAutoDto,
    ) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Put, "/finances/auto/reglages", Some(json!(r)))
            .await
    }

    pub async fn fauto_choix_tarifs(&self) -> Result<ChoixTarifsDto, ApiError> {
        self.appel(Methode::Get, "/finances/auto/tarifs/choix", None)
            .await
    }

    pub async fn fauto_effectifs_tarifs(
        &self,
        version: Uuid,
    ) -> Result<Vec<EffectifTarifDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/auto/tarifs/effectifs/{version}"),
            None,
        )
        .await
    }

    pub async fn fauto_tarifs_retenus(
        &self,
        eleve: Uuid,
        annee: &str,
    ) -> Result<Vec<TarifRetenuDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/finances/auto/tarifs/retenus/{eleve}?annee_scolaire={}",
                crate::communication::encoder_requete(annee)
            ),
            None,
        )
        .await
    }

    pub async fn fauto_forcer_tarif(&self, b: &TarifForceBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/auto/tarifs/forcer",
            Some(json!(b)),
        )
        .await
    }

    pub async fn fauto_retirer_forcage(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Delete,
            &format!("/finances/auto/tarifs/forcer/{id}"),
            None,
        )
        .await
    }

    /// `POST /finances/auto/repas` : aperçu ou brouillons des repas d'une période.
    pub async fn fauto_repas(&self, b: &RepasPeriodeBody) -> Result<RepasPeriodeDto, ApiError> {
        self.appel(Methode::Post, "/finances/auto/repas", Some(json!(b)))
            .await
    }

    pub async fn fauto_ecarts(&self, annee: &str) -> Result<Vec<EcartDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/finances/auto/ecarts?annee_scolaire={}",
                crate::communication::encoder_requete(annee)
            ),
            None,
        )
        .await
    }

    pub async fn fauto_preparer_ecarts(&self, b: &RegularisationsBody) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/auto/ecarts/preparer",
            Some(json!(b)),
        )
        .await
    }

    pub async fn fauto_accords(&self) -> Result<Vec<AccordCreditDto>, ApiError> {
        self.appel(Methode::Get, "/finances/auto/credits/accords", None)
            .await
    }

    pub async fn fauto_noter_accord(&self, b: &AccordCreditBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/auto/credits/accords",
            Some(json!(b)),
        )
        .await
    }

    pub async fn mes_accords_credit(&self) -> Result<Vec<AccordCreditDto>, ApiError> {
        self.appel(Methode::Get, "/finances/famille/accord-credit", None)
            .await
    }

    pub async fn donner_mon_accord_credit(&self, b: &AccordCreditBody) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            "/finances/famille/accord-credit",
            Some(json!(b)),
        )
        .await
    }
}
