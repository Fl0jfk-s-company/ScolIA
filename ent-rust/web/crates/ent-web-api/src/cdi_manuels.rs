//! Manuels scolaires (socle 45, lot BIB8) : routes `/cdi/manuels/*` d'`ent-api`.

use ent_types::cdi_avis::*;
use ent_types::cdi_manuels::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn cdi_manuels(&self) -> Result<ReferenceManuelsDto, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels", None).await
    }

    pub async fn cdi_ajouter_titre_manuel(&self, n: &NouveauTitreManuel) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/cdi/manuels/titres", corps(n)?)
            .await
    }

    pub async fn cdi_retirer_titre_manuel(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/titres/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn cdi_manuels_classe(&self, id: Uuid) -> Result<ClasseDistributionDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/manuels/classes/{id}"), None)
            .await
    }

    pub async fn cdi_remettre_manuel(&self, m: &RemettreManuel) -> Result<String, ApiError> {
        self.appel(Methode::Post, "/cdi/manuels/remises", corps(m)?)
            .await
    }

    pub async fn cdi_rendre_manuel(&self, m: &RendreManuel) -> Result<bool, ApiError> {
        self.appel(Methode::Post, "/cdi/manuels/retours", corps(m)?)
            .await
    }

    pub async fn cdi_manuel_non_rendu(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/remises/{id}/non-rendu"),
            None,
        )
        .await
    }

    pub async fn cdi_suites_manuels(&self) -> Result<Vec<SuiteManuelDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels/suites", None).await
    }

    pub async fn cdi_classer_manuel(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/remises/{id}/classement"),
            None,
        )
        .await
    }

    pub async fn cdi_reglage_manuels(&self) -> Result<ReglageManuels, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels/reglage", None).await
    }

    pub async fn cdi_regler_manuels(&self, r: &ReglageManuels) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Put, "/cdi/manuels/reglage", corps(r)?)
            .await
    }

    pub async fn cdi_campagnes_manuels(&self) -> Result<Vec<CampagneManuelsDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels/campagnes", None)
            .await
    }

    pub async fn cdi_ouvrir_campagne_manuels(
        &self,
        n: &NouvelleCampagneManuels,
    ) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/cdi/manuels/campagnes", corps(n)?)
            .await
    }

    pub async fn cdi_clore_campagne_manuels(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/campagnes/{id}/cloture"),
            None,
        )
        .await
    }

    pub async fn cdi_preparer_kits(&self, classe: Uuid) -> Result<KitsPreparesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/manuels/classes/{classe}/kits"),
            None,
        )
        .await
    }

    pub async fn cdi_annuler_kits(&self, classe: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/classes/{classe}/kits/annulation"),
            None,
        )
        .await
    }

    pub async fn cdi_remettre_kit(&self, eleve: Uuid) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/manuels/eleves/{eleve}/kit"),
            None,
        )
        .await
    }

    pub async fn cdi_echanges_manuels(&self) -> Result<Vec<EchangeManuelDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels/echanges", None)
            .await
    }

    pub async fn cdi_accuses_manuels(&self) -> Result<Vec<AccuseManuelsDto>, ApiError> {
        self.appel(Methode::Get, "/cdi/manuels/accuses", None).await
    }

    pub async fn cdi_demander_accuses(&self, classe: Uuid) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/cdi/manuels/classes/{classe}/accuses"),
            None,
        )
        .await
    }

    pub async fn cdi_accuser_manuels(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/cdi/manuels/accuses/{id}/confirmation"),
            None,
        )
        .await
    }

    pub async fn cdi_mes_manuels(&self) -> Result<ManuelsEleveDto, ApiError> {
        self.appel(Methode::Get, "/cdi/moi/manuels", None).await
    }

    pub async fn cdi_manuels_enfant(&self, eleve: Uuid) -> Result<ManuelsEleveDto, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/enfants/{eleve}/manuels"), None)
            .await
    }

    pub async fn cdi_titres_en_retard(&self, eleve: Uuid) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, &format!("/cdi/enfants/{eleve}/retards"), None)
            .await
    }

    pub async fn cdi_avis_a_envoyer(&self) -> Result<AvisAEnvoyerDto, ApiError> {
        self.appel(Methode::Get, "/cdi/avis", None).await
    }

    pub async fn cdi_envoyer_avis(&self, e: &EnvoyerAvisCdi) -> Result<i64, ApiError> {
        self.appel(Methode::Post, "/cdi/avis/envoi", corps(e)?)
            .await
    }

    pub async fn cdi_reglage_avis(&self) -> Result<ReglageAvisCdi, ApiError> {
        self.appel(Methode::Get, "/cdi/avis/reglage", None).await
    }

    pub async fn cdi_regler_avis(&self, r: &ReglageAvisCdi) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Put, "/cdi/avis/reglage", corps(r)?)
            .await
    }
}
