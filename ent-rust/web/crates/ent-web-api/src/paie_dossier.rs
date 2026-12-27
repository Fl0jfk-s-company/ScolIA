//! Socle 49 (paie), ce qu'il faut à un salarié pour être payé et à partir : employeur et ses paramètres, profil de cotisation,
//! pré-contrôle du mois, solde de tout compte. Types d'`ent-types::paie_rh` et `ent-types::paie_depart`.

use ent_types::paie_depart::{EtablirSoldeBody, SoldeSortieDto};
use ent_types::paie_rh::{
    AffecterProfilBody, DeclarerEmployeurBody, EmployeurDto, ParametreDto, PrecontroleDto,
    ProfilDto, ProfilsContratDto, SaisirParamEmployeurBody,
};
use serde_json::Value;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn json_de<T: serde::Serialize>(corps: &T) -> Result<Value, ApiError> {
    serde_json::to_value(corps).map_err(|e| ApiError::Invalide(e.to_string()))
}

impl ApiClient {
    /// `POST /rh/employeurs` (`rh.parametrer`).
    pub async fn rh_declarer_employeur(
        &self,
        corps: &DeclarerEmployeurBody,
    ) -> Result<EmployeurDto, ApiError> {
        self.appel(Methode::Post, "/rh/employeurs", Some(json_de(corps)?))
            .await
    }

    /// `GET /rh/employeurs/{id}/parametres` : toutes les versions, saisies comprises (`rh.parametrer`).
    pub async fn rh_params_employeur(
        &self,
        employeur: Uuid,
    ) -> Result<Vec<ParametreDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/employeurs/{employeur}/parametres"),
            None,
        )
        .await
    }

    /// `POST /rh/parametres-employeur` : saisit une valeur, qu'un autre compte valide ensuite.
    pub async fn rh_saisir_param_employeur(
        &self,
        corps: &SaisirParamEmployeurBody,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/rh/parametres-employeur",
            Some(json_de(corps)?),
        )
        .await
    }

    /// `POST /rh/parametres-employeur/{id}/validation`.
    pub async fn rh_valider_param_employeur(&self, id: Uuid) -> Result<ParametreDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/parametres-employeur/{id}/validation"),
            None,
        )
        .await
    }

    /// `DELETE /rh/parametres-employeur/{id}` : retire une valeur saisie, non validée.
    pub async fn rh_retirer_param_employeur(&self, id: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(
                Methode::Delete,
                &format!("/rh/parametres-employeur/{id}"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `GET /rh/contrats/{id}/profil` (`paie.calculer`).
    pub async fn paie_profils_contrat(&self, contrat: Uuid) -> Result<ProfilsContratDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/contrats/{contrat}/profil"),
            None,
        )
        .await
    }

    /// `PUT /rh/contrats/{id}/profil` (`paie.calculer`).
    pub async fn paie_affecter_profil(
        &self,
        contrat: Uuid,
        corps: &AffecterProfilBody,
    ) -> Result<ProfilDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/rh/contrats/{contrat}/profil"),
            Some(json_de(corps)?),
        )
        .await
    }

    /// `GET /paie/precontrole` : dossiers incomplets et valeurs absentes du référentiel (`paie.calculer`).
    pub async fn paie_precontrole(
        &self,
        employeur: Uuid,
        annee: i32,
        mois: u32,
    ) -> Result<PrecontroleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/precontrole?employeur={employeur}&annee={annee}&mois={mois}"),
            None,
        )
        .await
    }

    /// `POST /paie/contrats/{id}/solde` (`paie.calculer`).
    pub async fn paie_etablir_solde(
        &self,
        contrat: Uuid,
        corps: &EtablirSoldeBody,
    ) -> Result<SoldeSortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/contrats/{contrat}/solde"),
            Some(json_de(corps)?),
        )
        .await
    }

    /// `GET /paie/salaries/{id}/soldes` (`paie.bulletins.lire`).
    pub async fn paie_soldes(&self, salarie: Uuid) -> Result<Vec<SoldeSortieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/salaries/{salarie}/soldes"),
            None,
        )
        .await
    }

    /// `POST /paie/soldes/{id}/annuler` (`paie.calculer`).
    pub async fn paie_annuler_solde(&self, id: Uuid) -> Result<(), ApiError> {
        let _: Value = self
            .appel(Methode::Post, &format!("/paie/soldes/{id}/annuler"), None)
            .await?;
        Ok(())
    }
}
