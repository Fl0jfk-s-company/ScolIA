//! Revue des accès du personnel et tableau de qualité (socle 6, lot P10) : routes
//! `/personnels/revues-acces…` et `/personnels/qualite` d'`ent-api`, inchangées. Droit `acces.revue` décidé par le
//! serveur ; les types sont ceux d'`ent-types::personnels_revue`.

use ent_types::personnels_revue::{QualitePersonnelsDto, RevueAccesDto, RevueAccesResumeDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /personnels/qualite` : les décomptes de qualité, jamais de nom.
    pub async fn personnels_qualite(&self) -> Result<QualitePersonnelsDto, ApiError> {
        self.appel(Methode::Get, "/personnels/qualite", None).await
    }

    /// `GET /personnels/revues-acces` : revues de l'établissement, la plus récente d'abord.
    pub async fn revues_acces(&self) -> Result<Vec<RevueAccesResumeDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/revues-acces", None)
            .await
    }

    /// `GET /personnels/revues-acces/{id}`.
    pub async fn revue_acces(&self, id: Uuid) -> Result<RevueAccesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/revues-acces/{id}"),
            None,
        )
        .await
    }

    /// `POST /personnels/revues-acces` (201) : constats figés à l'ouverture ; une seule revue ouverte (409).
    pub async fn ouvrir_revue_acces(&self) -> Result<RevueAccesDto, ApiError> {
        self.appel(Methode::Post, "/personnels/revues-acces", None)
            .await
    }

    /// `POST /personnels/revues-acces/{id}/lignes/{ligne}/decision` : `conserve`, `ferme` ou `corrige`.
    pub async fn decider_ligne_revue(
        &self,
        revue: Uuid,
        ligne: Uuid,
        decision: &str,
    ) -> Result<RevueAccesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/revues-acces/{revue}/lignes/{ligne}/decision"),
            Some(json!({ "decision": decision })),
        )
        .await
    }

    /// `POST /personnels/revues-acces/{id}/cloture` : refusée tant qu'une ligne n'est pas décidée.
    pub async fn clore_revue_acces(&self, revue: Uuid) -> Result<RevueAccesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/revues-acces/{revue}/cloture"),
            None,
        )
        .await
    }
}
