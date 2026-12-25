//! Partenariats : catalogue public, espace famille et écrans de l'équipe.

use ent_types::partenariats::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, ClientAccueilPublic, Methode, PREFIXE_RELAIS};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

pub fn adresse_export_partenariat(id: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/partenariats/{id}/export.csv")
}

impl ClientAccueilPublic {
    pub async fn offres_partenaires(&self) -> Result<Vec<PartPubliqueDto>, ApiError> {
        self.appel(Methode::Get, "/offres-partenaires", None).await
    }

    pub async fn offre_partenaire(&self, slug: &str) -> Result<PartPubliqueDto, ApiError> {
        // Le nom d'adresse n'est fait que de lettres, de chiffres et de tirets.
        let slug: String = slug
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        self.appel(Methode::Get, &format!("/offres-partenaires/{slug}"), None)
            .await
    }
}

impl ApiClient {
    pub async fn mes_partenariats(&self) -> Result<PartFamilleDto, ApiError> {
        self.appel(Methode::Get, "/famille/partenariats", None)
            .await
    }

    pub async fn inscrire_partenariat(
        &self,
        offre: Uuid,
        b: &PartInscrireBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/partenariats/{offre}/inscriptions"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn annuler_partenariat(&self, inscription: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/partenariats/inscriptions/{inscription}/annuler"),
            None,
        )
        .await
    }

    pub async fn changer_creneau_partenariat(
        &self,
        inscription: Uuid,
        creneau_id: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/famille/partenariats/inscriptions/{inscription}/creneau"),
            Some(corps(&PartCreneauBody { creneau_id })?),
        )
        .await
    }

    pub async fn partenariats(&self) -> Result<Vec<PartOffreDto>, ApiError> {
        self.appel(Methode::Get, "/partenariats", None).await
    }

    pub async fn partenariat(&self, id: Uuid) -> Result<PartDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/partenariats/{id}"), None)
            .await
    }

    pub async fn creer_partenariat(&self, b: &PartOffreBody) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/partenariats", Some(corps(b)?))
            .await
    }

    pub async fn modifier_partenariat(&self, id: Uuid, b: &PartOffreBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/partenariats/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn supprimer_partenariat(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/partenariats/{id}"), None)
            .await
    }

    /// `statut` : `brouillon`, `publie` ou `archive`.
    pub async fn statut_partenariat(&self, id: Uuid, statut: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/partenariats/{id}/statut"),
            Some(serde_json::json!({ "statut": statut })),
        )
        .await
    }

    pub async fn ajouter_date_partenariat(
        &self,
        id: Uuid,
        b: &PartDateBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/partenariats/{id}/dates"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn annuler_date_partenariat(&self, date: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/partenariats/dates/{date}/annuler"),
            None,
        )
        .await
    }

    pub async fn inscrire_lot_partenariat(
        &self,
        id: Uuid,
        b: &PartLotBody,
    ) -> Result<u64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/partenariats/{id}/inscriptions"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn decider_partenariat(
        &self,
        inscription: Uuid,
        b: &PartDecisionBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/partenariats/inscriptions/{inscription}"),
            Some(corps(b)?),
        )
        .await
    }
}
