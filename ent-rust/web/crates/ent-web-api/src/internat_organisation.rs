//! Internat, la nuit (socle 41, lot I2) : suivi d'un cas, procédure, listes d'appel, nuits exceptionnelles,
//! retraits de l'attendu et transmission du matin. Le serveur juge les droits et les élèves protégés.

use chrono::NaiveDate;
use ent_types::internat_nuit::{
    CasDto, CasEtapeSaisieDto, CasIssueSaisieDto, CasVueDto, ListeDto, ListeSaisieDto,
    NuitExceptionnelleDto, NuitExceptionnelleSaisieDto, ProcedureDto, ProcedureSaisieDto,
    RetraitDto, RetraitSaisieDto, TransmissionDto,
};
use serde::{de::DeserializeOwned, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    async fn envoyer_saisie<B: Serialize, T: DeserializeOwned>(
        &self,
        methode: Methode,
        chemin: &str,
        saisie: &B,
    ) -> Result<T, ApiError> {
        let corps = serde_json::to_value(saisie).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(methode, chemin, Some(corps)).await
    }

    /// `GET /internat/cas/{id}`.
    pub async fn internat_cas_vue(&self, id: Uuid) -> Result<CasVueDto, ApiError> {
        self.appel(Methode::Get, &format!("/internat/cas/{id}"), None)
            .await
    }

    /// `POST /internat/cas/{id}/etapes` : une étape faite ou un lieu vérifié.
    pub async fn internat_cas_etape(
        &self,
        id: Uuid,
        saisie: &CasEtapeSaisieDto,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .envoyer_saisie(Methode::Post, &format!("/internat/cas/{id}/etapes"), saisie)
            .await?;
        Ok(())
    }

    /// `POST /internat/cas/{id}/issue` : clôt le cas.
    pub async fn internat_cas_issue(
        &self,
        id: Uuid,
        saisie: &CasIssueSaisieDto,
    ) -> Result<CasDto, ApiError> {
        self.envoyer_saisie(Methode::Post, &format!("/internat/cas/{id}/issue"), saisie)
            .await
    }

    /// `GET /internat/cas/{id}/compte-rendu` : chronologie du cas clos, en texte.
    pub async fn internat_cas_compte_rendu(&self, id: Uuid) -> Result<String, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/internat/cas/{id}/compte-rendu")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(String::from_utf8_lossy(&octets).into_owned())
        } else {
            Err(ApiError::depuis_statut(statut, String::new()))
        }
    }

    /// `POST /internat/cas/{id}/compte-rendu` : transmet le compte rendu à la direction.
    pub async fn internat_cas_compte_rendu_transmettre(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/internat/cas/{id}/compte-rendu"),
            None,
        )
        .await
    }

    /// `GET /internat/procedure`.
    pub async fn internat_procedure(&self) -> Result<ProcedureDto, ApiError> {
        self.appel(Methode::Get, "/internat/procedure", None).await
    }

    /// `PUT /internat/procedure` : publie une nouvelle version.
    pub async fn internat_procedure_publier(
        &self,
        saisie: &ProcedureSaisieDto,
    ) -> Result<ProcedureDto, ApiError> {
        self.envoyer_saisie(Methode::Put, "/internat/procedure", saisie)
            .await
    }

    /// `GET /internat/listes`.
    pub async fn internat_listes(&self) -> Result<Vec<ListeDto>, ApiError> {
        self.appel(Methode::Get, "/internat/listes", None).await
    }

    /// `POST /internat/listes`.
    pub async fn internat_liste_creer(
        &self,
        saisie: &ListeSaisieDto,
    ) -> Result<ListeDto, ApiError> {
        self.envoyer_saisie(Methode::Post, "/internat/listes", saisie)
            .await
    }

    /// `PUT /internat/listes/{id}?actif=`.
    pub async fn internat_liste_modifier(
        &self,
        id: Uuid,
        saisie: &ListeSaisieDto,
        actif: bool,
    ) -> Result<ListeDto, ApiError> {
        self.envoyer_saisie(
            Methode::Put,
            &format!("/internat/listes/{id}?actif={actif}"),
            saisie,
        )
        .await
    }

    /// `POST /internat/nuits-exceptionnelles`.
    pub async fn internat_nuit_exceptionnelle(
        &self,
        saisie: &NuitExceptionnelleSaisieDto,
    ) -> Result<NuitExceptionnelleDto, ApiError> {
        self.envoyer_saisie(Methode::Post, "/internat/nuits-exceptionnelles", saisie)
            .await
    }

    /// `POST /internat/retraits` : retire un élève de l'attendu sur une période.
    pub async fn internat_retrait(
        &self,
        saisie: &RetraitSaisieDto,
    ) -> Result<RetraitDto, ApiError> {
        self.envoyer_saisie(Methode::Post, "/internat/retraits", saisie)
            .await
    }

    /// `POST /internat/nuits-exceptionnelles/{id}/annulation` ou `/internat/retraits/{id}/annulation`.
    pub async fn internat_annuler_saisie_nuit(
        &self,
        exceptionnelle: bool,
        id: Uuid,
    ) -> Result<(), ApiError> {
        let base = if exceptionnelle {
            "nuits-exceptionnelles"
        } else {
            "retraits"
        };
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/internat/{base}/{id}/annulation"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `POST /internat/nuits/{nuit}/transmission` : la transmission du matin (idempotente).
    pub async fn internat_transmettre_nuit(
        &self,
        nuit: NaiveDate,
    ) -> Result<TransmissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/nuits/{nuit}/transmission"),
            None,
        )
        .await
    }
}
