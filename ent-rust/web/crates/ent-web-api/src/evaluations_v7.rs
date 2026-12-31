//! Évaluations, lot V7 « famille et élève » (socle 21) : relevé expliqué, à venir, projet d'évaluation, simulation,
//! demandes de révision, glossaire. Routes `/eva/v7/*` d'`ent-api/src/evaluations_v7.rs` ; types
//! d'`ent-types::evaluations_v7`. Le lien « voir les notes », la publication, le seuil d'effectif des statistiques et
//! l'exclusivité de la simulation (élève seulement) sont décidés par le serveur.

use ent_types::evaluations_v7::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /eva/v7/eleves/{id}/releve?periode_id=`.
    pub async fn eva7_releve(&self, eleve: Uuid, periode: Uuid) -> Result<ReleveV7Dto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v7/eleves/{eleve}/releve?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /eva/v7/eleves/{id}/a-venir`.
    pub async fn eva7_a_venir(&self, eleve: Uuid) -> Result<AVenirDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v7/eleves/{eleve}/a-venir"),
            None,
        )
        .await
    }

    /// `GET /eva/v7/eleves/{id}/projet?periode_id=`.
    pub async fn eva7_projet(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<ProjetEvaluationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v7/eleves/{eleve}/projet?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /eva/v7/eleves/{id}/simulation` (élève seulement ; rien n'est enregistré).
    pub async fn eva7_simuler(
        &self,
        eleve: Uuid,
        b: &SimulationBody,
    ) -> Result<SimulationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v7/eleves/{eleve}/simulation"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v7/eleves/{id}/revisions` : mes demandes de révision.
    pub async fn eva7_mes_revisions(&self, eleve: Uuid) -> Result<Vec<RevisionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v7/eleves/{eleve}/revisions"),
            None,
        )
        .await
    }

    /// `POST /eva/v7/revisions` : demander la révision d'une note publiée.
    pub async fn eva7_demander_revision(
        &self,
        b: &DemanderRevisionBody,
    ) -> Result<RevisionDto, ApiError> {
        self.appel(Methode::Post, "/eva/v7/revisions", corps(b)?)
            .await
    }

    /// `POST /eva/v7/revisions/{id}/retirer` : retirer sa demande.
    pub async fn eva7_retirer_revision(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v7/revisions/{id}/retirer"),
            None,
        )
        .await
    }

    /// `GET /eva/v7/revisions[?etat=toutes]` : les demandes à traiter par le personnel (ses cours, ou toutes avec
    /// `notes.corriger`).
    pub async fn eva7_revisions_personnel(
        &self,
        toutes: bool,
    ) -> Result<Vec<RevisionPersonnelDto>, ApiError> {
        let chemin = if toutes {
            "/eva/v7/revisions?etat=toutes"
        } else {
            "/eva/v7/revisions"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `POST /eva/v7/revisions/{id}/repondre` : la réponse ne change pas la note.
    pub async fn eva7_repondre_revision(
        &self,
        id: Uuid,
        b: &RepondreRevisionBody,
    ) -> Result<RevisionPersonnelDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v7/revisions/{id}/repondre"),
            corps(b)?,
        )
        .await
    }

    /// `GET /eva/v7/glossaire`.
    pub async fn eva7_glossaire(&self) -> Result<Vec<EntreeGlossaireDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v7/glossaire", None).await
    }
}
