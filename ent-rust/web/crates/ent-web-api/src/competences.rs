//! Compétences (socle 22, lot C1) : routes `/competences/…` d'`ent-api`, inchangées ; types d'`ent-types::competences`.
//! Méthodes préfixées `cmp_`. Aucune réponse n'est gardée : le serveur répond `no-store`.

use ent_types::competences::{
    AdapterElementDto, DefinirEchelleElementDto, EchelleElementDto, ElementAdapteDto, ElementDto,
    NouveauReferentielDto, NouvelElementDto, ParametreDto, ReferentielDto, ReferentielNationalDto,
    ReglageParametreDto, VersionDetailDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Correspondance entre une version et la précédente (CMP-114).
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct ElementRefDto {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct LigneCorrespondanceDto {
    pub ancien: ElementRefDto,
    pub propose: Option<Uuid>,
    pub retenu: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct CorrespondanceDto {
    pub lignes: Vec<LigneCorrespondanceDto>,
    pub nouveaux: Vec<ElementRefDto>,
}

impl ApiClient {
    pub async fn cmp_correspondance(&self, version: Uuid) -> Result<CorrespondanceDto, ApiError> {
        let chemin = format!("/competences/versions/{version}/correspondance");
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `paires` : (ancien élément, nouvel élément).
    pub async fn cmp_poser_correspondance(
        &self,
        version: Uuid,
        paires: &[(Uuid, Uuid)],
    ) -> Result<u32, ApiError> {
        let paires: Vec<_> = paires
            .iter()
            .map(|(a, n)| serde_json::json!({ "ancien": a, "nouveau": n }))
            .collect();
        let chemin = format!("/competences/versions/{version}/correspondance");
        let corps = serde_json::json!({ "paires": paires });
        self.appel(Methode::Post, &chemin, Some(corps)).await
    }

    /// `GET /competences/national` : composantes, échelles et attestations fournies par ScolIA (lecture seule).
    pub async fn cmp_national(&self) -> Result<ReferentielNationalDto, ApiError> {
        self.appel(Methode::Get, "/competences/national", None)
            .await
    }

    /// `GET /competences/referentiels`.
    pub async fn cmp_referentiels(&self) -> Result<Vec<ReferentielDto>, ApiError> {
        self.appel(Methode::Get, "/competences/referentiels", None)
            .await
    }

    /// `GET /competences/referentiels/{id}`.
    pub async fn cmp_referentiel(&self, id: Uuid) -> Result<ReferentielDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/referentiels/{id}"),
            None,
        )
        .await
    }

    /// `POST /competences/referentiels` (201). Pas d'`Idempotency-Key` : l'écran recharge la liste après une erreur réseau.
    pub async fn cmp_creer_referentiel(
        &self,
        n: &NouveauReferentielDto,
    ) -> Result<ReferentielDto, ApiError> {
        let corps = serde_json::to_value(n).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Post, "/competences/referentiels", Some(corps))
            .await
    }

    /// `POST /competences/referentiels/{id}/brouillon` (201) : copie de la version en vigueur, sans les éléments retirés.
    pub async fn cmp_ouvrir_brouillon(&self, id: Uuid) -> Result<VersionDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/competences/referentiels/{id}/brouillon"),
            None,
        )
        .await
    }

    /// `GET /competences/versions/{id}`.
    pub async fn cmp_version(&self, id: Uuid) -> Result<VersionDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/competences/versions/{id}"), None)
            .await
    }

    /// `POST /competences/versions/{id}/elements` (201) : brouillon seulement.
    pub async fn cmp_ajouter_element(
        &self,
        version: Uuid,
        n: &NouvelElementDto,
    ) -> Result<ElementDto, ApiError> {
        let corps = serde_json::to_value(n).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/competences/versions/{version}/elements"),
            Some(corps),
        )
        .await
    }

    /// `POST /competences/versions/{id}/publication` : la version devient immuable, la précédente est retirée.
    pub async fn cmp_publier(&self, version: Uuid) -> Result<VersionDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/competences/versions/{version}/publication"),
            None,
        )
        .await
    }

    /// `PUT /competences/elements/{id}` : libellés d'un élément d'un brouillon.
    pub async fn cmp_modifier_element(
        &self,
        id: Uuid,
        corps: &ent_types::competences::ModifierElementDto,
    ) -> Result<ElementDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/competences/elements/{id}"),
            Some(serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?),
        )
        .await
    }

    /// `DELETE /competences/elements/{id}` (204) : brouillon seulement.
    pub async fn cmp_supprimer_element(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Delete,
                &format!("/competences/elements/{id}"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `POST /competences/elements/{id}/retrait` : un élément publié se retire, il reste lisible.
    pub async fn cmp_retirer_element(&self, id: Uuid) -> Result<ElementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/competences/elements/{id}/retrait"),
            None,
        )
        .await
    }

    /// `GET /competences/parametres?annee=…` : les niveaux déjà réglés pour l'année.
    pub async fn cmp_parametres(&self, annee: Uuid) -> Result<Vec<ParametreDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/parametres?annee={annee}"),
            None,
        )
        .await
    }

    /// `PUT /competences/parametres` : règle un niveau pour une année (refusé une fois figé).
    pub async fn cmp_regler(&self, r: &ReglageParametreDto) -> Result<ParametreDto, ApiError> {
        let corps = serde_json::to_value(r).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(Methode::Put, "/competences/parametres", Some(corps))
            .await
    }

    /// `GET /competences/elements/{id}/echelle` : l'échelle propre de l'élément, ou `None` s'il suit celle de l'année.
    pub async fn cmp_element_echelle(&self, id: Uuid) -> Result<EchelleElementDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/competences/elements/{id}/echelle"),
            None,
        )
        .await
    }

    /// `POST /competences/elements/{id}/adaptation` : crée l'élément adapté d'un élément de brouillon.
    pub async fn cmp_element_adapter(
        &self,
        ordinaire_id: Uuid,
        corps: &AdapterElementDto,
    ) -> Result<ElementAdapteDto, ApiError> {
        let corps = serde_json::to_value(corps).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/competences/elements/{ordinaire_id}/adaptation"),
            Some(corps),
        )
        .await
    }

    /// `PUT /competences/elements/{id}/echelle` : impose (ou retire, avec `None`) l'échelle d'un élément de brouillon.
    pub async fn cmp_element_echelle_definir(
        &self,
        id: Uuid,
        echelle: Option<String>,
    ) -> Result<EchelleElementDto, ApiError> {
        let corps = serde_json::to_value(DefinirEchelleElementDto { echelle })
            .map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Put,
            &format!("/competences/elements/{id}/echelle"),
            Some(corps),
        )
        .await
    }
}
