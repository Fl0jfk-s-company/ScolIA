//! Socle 49 (paie), recette parallèle (RH5, RH22) : les routes `/paie/calculs/{id}/comparaisons`, `/paie/comparaisons*`,
//! `/paie/ecarts*` et `/paie/cumuls/reprise` d'`ent-api`, inchangées. Types d'`ent-types::paie_rh22`.

use ent_types::paie_rh22::{
    ComparaisonDetailDto, ComparaisonDto, EcartDto, ImporterOfficielBody, OfficielBulletinBody,
    ReprendreCumulsBody, RepriseCumulsDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /paie/calculs/{id}/comparaisons` : les comparaisons d'un calcul, la plus récente d'abord.
    pub async fn paie_comparaisons(&self, calcul: Uuid) -> Result<Vec<ComparaisonDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/calculs/{calcul}/comparaisons"),
            None,
        )
        .await
    }

    /// `POST /paie/calculs/{id}/comparaisons` : importe le résultat officiel et le compare au calcul.
    pub async fn paie_importer_officiel(
        &self,
        calcul: Uuid,
        source_libelle: &str,
        bulletins: Vec<OfficielBulletinBody>,
    ) -> Result<ComparaisonDetailDto, ApiError> {
        let corps = ImporterOfficielBody {
            source_libelle: source_libelle.to_string(),
            bulletins,
        };
        self.appel(
            Methode::Post,
            &format!("/paie/calculs/{calcul}/comparaisons"),
            Some(serde_json::to_value(corps).map_err(|e| ApiError::Invalide(e.to_string()))?),
        )
        .await
    }

    /// `GET /paie/comparaisons/{id}` : compteurs et écarts d'une comparaison.
    pub async fn paie_comparaison(&self, id: Uuid) -> Result<ComparaisonDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/paie/comparaisons/{id}"), None)
            .await
    }

    /// `POST /paie/ecarts/{id}/explication` : explique un écart (une seule fois).
    pub async fn paie_expliquer_ecart(
        &self,
        id: Uuid,
        explication: &str,
    ) -> Result<EcartDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/ecarts/{id}/explication"),
            Some(json!({ "explication": explication })),
        )
        .await
    }

    /// `POST /paie/comparaisons/{id}/cloture` : clôt la comparaison (refusée tant qu'un écart reste ouvert).
    pub async fn paie_clore_comparaison(&self, id: Uuid) -> Result<ComparaisonDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/comparaisons/{id}/cloture"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /paie/cumuls/reprise` : reprend les cumuls d'un ancien logiciel pour une année.
    pub async fn paie_reprendre_cumuls(
        &self,
        corps: &ReprendreCumulsBody,
    ) -> Result<RepriseCumulsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/cumuls/reprise",
            Some(serde_json::to_value(corps).map_err(|e| ApiError::Invalide(e.to_string()))?),
        )
        .await
    }
}
