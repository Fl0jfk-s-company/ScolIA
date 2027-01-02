//! Réglages de l'établissement : routes `/structure/*` et `/rgpd/dpo`. Les droits sont vérifiés
//! par le serveur (`referentiel.lire` / `referentiel.gerer`, `conformite.lire` / `conformite.gerer`).

use ent_types::evaluations::{
    CoefMatiereBody, CoefSousMatiereBody, CoefficientsDto, ReglesCalculDto,
};
use ent_types::reglages::{
    ApercuPrereglageDto, DpoDto, ParametreDto, PrereglageDto, ProfilDisciplineDto, ProfilDto,
    ProfilSaisieDto,
};
use serde_json::{json, Value};

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `None` tant que la fiche n'a jamais été saisie.
    pub async fn profil_etablissement(&self) -> Result<Option<ProfilDto>, ApiError> {
        self.appel(Methode::Get, "/structure/profil", None).await
    }

    /// `PUT /structure/fuseau` : fuseau de l'établissement ; `confirmer` en cours d'année.
    pub async fn definir_fuseau(&self, fuseau: &str, confirmer: bool) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                "/structure/fuseau",
                Some(serde_json::json!({ "fuseau": fuseau, "confirmer": confirmer })),
            )
            .await?;
        Ok(())
    }

    pub async fn definir_profil_etablissement(
        &self,
        saisie: &ProfilSaisieDto,
    ) -> Result<ProfilDto, ApiError> {
        self.appel(Methode::Put, "/structure/profil", Some(corps(saisie)?))
            .await
    }

    pub async fn parametres_etablissement(&self) -> Result<Vec<ParametreDto>, ApiError> {
        self.appel(Methode::Get, "/structure/parametres", None)
            .await
    }

    pub async fn definir_parametre(
        &self,
        cle: &str,
        valeur: Value,
        version_attendue: i32,
    ) -> Result<ParametreDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/parametres/{cle}"),
            Some(json!({ "valeur": valeur, "version_attendue": version_attendue })),
        )
        .await
    }

    pub async fn prereglages_etablissement(&self) -> Result<Vec<PrereglageDto>, ApiError> {
        self.appel(Methode::Get, "/structure/prereglages", None)
            .await
    }

    /// Aperçu (`appliquer = false`, rien n'est écrit) ou application d'un préréglage.
    pub async fn prereglage_etablissement(
        &self,
        code: &str,
        appliquer: bool,
    ) -> Result<ApercuPrereglageDto, ApiError> {
        let geste = if appliquer { "appliquer" } else { "apercu" };
        self.appel(
            Methode::Post,
            &format!("/structure/prereglages/{code}/{geste}"),
            None,
        )
        .await
    }

    pub async fn profil_discipline(&self) -> Result<ProfilDisciplineDto, ApiError> {
        self.appel(Methode::Get, "/discipline/profil", None).await
    }

    pub async fn definir_profil_discipline(
        &self,
        profil: &ProfilDisciplineDto,
    ) -> Result<ProfilDisciplineDto, ApiError> {
        self.appel(Methode::Put, "/discipline/profil", Some(corps(profil)?))
            .await
    }

    pub async fn dpo(&self) -> Result<DpoDto, ApiError> {
        self.appel(Methode::Get, "/rgpd/dpo", None).await
    }

    pub async fn designer_dpo(
        &self,
        nom: &str,
        contact: &str,
        externe: bool,
    ) -> Result<DpoDto, ApiError> {
        let c = json!({ "nom": nom, "contact": contact, "externe": externe });
        self.appel(Methode::Put, "/rgpd/dpo", Some(c)).await
    }

    pub async fn retirer_dpo(&self) -> Result<DpoDto, ApiError> {
        self.appel(Methode::Delete, "/rgpd/dpo", None).await
    }

    pub async fn regles_calcul(&self) -> Result<ReglesCalculDto, ApiError> {
        self.appel(Methode::Get, "/evaluations/regles", None).await
    }

    pub async fn definir_regles_calcul(
        &self,
        regles: &ReglesCalculDto,
    ) -> Result<ReglesCalculDto, ApiError> {
        self.appel(Methode::Put, "/evaluations/regles", Some(corps(regles)?))
            .await
    }

    pub async fn coefficients_matieres(&self) -> Result<CoefficientsDto, ApiError> {
        self.appel(Methode::Get, "/evaluations/coefficients", None)
            .await
    }

    pub async fn definir_coefficient(&self, saisie: &CoefMatiereBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/evaluations/coefficients",
            Some(corps(saisie)?),
        )
        .await
    }

    pub async fn definir_coefficient_sous_matiere(
        &self,
        saisie: &CoefSousMatiereBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/evaluations/coefficients-sous-matieres",
            Some(corps(saisie)?),
        )
        .await
    }
}
