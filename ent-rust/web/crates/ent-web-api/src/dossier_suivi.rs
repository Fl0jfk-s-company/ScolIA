//! Socle 4 : demandes de changement des familles (A7), assurance et identifiants (A10), situations de vie (A9).
//! Le serveur décide de tout (droits, cloisonnement) ; ce client transporte.

use chrono::NaiveDate;
use ent_types::dossier_liens_juridiques::CloreLienBody;
use ent_types::dossier_suivi::{
    AssuranceBody, AssuranceDto, DecisionDemandeBody, DemandeFamilleBody, DemandeFamilleDto,
    IdentifiantPersonneBody, IdentifiantPersonneDto,
};
use ent_types::scolarite::DecesBody;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    async fn ecrire_suivi(
        &self,
        chemin: &str,
        c: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, c).await?;
        Ok(())
    }

    pub async fn mes_demandes_famille(&self) -> Result<Vec<DemandeFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/demandes-famille/mes", None)
            .await
    }

    pub async fn deposer_demande_famille(&self, b: &DemandeFamilleBody) -> Result<(), ApiError> {
        self.ecrire_suivi("/dossier/demandes-famille/mes", Some(corps(b)?))
            .await
    }

    pub async fn retirer_demande_famille(&self, id: Uuid) -> Result<(), ApiError> {
        self.ecrire_suivi(&format!("/dossier/demandes-famille/mes/{id}/retirer"), None)
            .await
    }

    pub async fn file_demandes_famille(&self) -> Result<Vec<DemandeFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/demandes-famille", None)
            .await
    }

    pub async fn decider_demande_famille(
        &self,
        id: Uuid,
        b: &DecisionDemandeBody,
    ) -> Result<(), ApiError> {
        self.ecrire_suivi(
            &format!("/dossier/demandes-famille/{id}/decision"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn assurances_eleve(&self, eleve: Uuid) -> Result<Vec<AssuranceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve}/assurances"),
            None,
        )
        .await
    }

    pub async fn enregistrer_assurance(
        &self,
        eleve: Uuid,
        b: &AssuranceBody,
    ) -> Result<(), ApiError> {
        self.ecrire_suivi(
            &format!("/dossier/eleves/{eleve}/assurances"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn identifiants_personne(
        &self,
        personne: Uuid,
    ) -> Result<Vec<IdentifiantPersonneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/personnes/{personne}/identifiants"),
            None,
        )
        .await
    }

    pub async fn ajouter_identifiant_personne(
        &self,
        personne: Uuid,
        b: &IdentifiantPersonneBody,
    ) -> Result<(), ApiError> {
        self.ecrire_suivi(
            &format!("/dossier/personnes/{personne}/identifiants"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn revoquer_identifiant_personne(&self, id: Uuid) -> Result<(), ApiError> {
        self.ecrire_suivi(&format!("/dossier/identifiants/{id}/revoquer"), None)
            .await
    }

    /// `POST /eleves/{id}/deces` : sortie de l'élève pour décès.
    pub async fn enregistrer_deces_eleve(
        &self,
        eleve: Uuid,
        date: NaiveDate,
    ) -> Result<(), ApiError> {
        self.ecrire_suivi(
            &format!("/eleves/{eleve}/deces"),
            Some(corps(&DecesBody { date })?),
        )
        .await
    }

    /// `POST /dossier/liens/{id}/clore` : dernier jour du lien (aujourd'hui).
    pub async fn clore_lien_responsable(&self, lien: Uuid) -> Result<(), ApiError> {
        self.ecrire_suivi(
            &format!("/dossier/liens/{lien}/clore"),
            Some(corps(&CloreLienBody::default())?),
        )
        .await
    }
}
