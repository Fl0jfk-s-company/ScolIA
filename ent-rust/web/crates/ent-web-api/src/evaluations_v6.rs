//! Évaluations, lot V6 « appréciations » (socle 21, EVA-194 à EVA-206) : saisie en série, brouillons, historique,
//! relecture, remarques à l'auteur, banque de phrases, mots à éviter. Routes `/eva/v6/*` d'`ent-api/src/evaluations_v6.rs` ;
//! types d'`ent-types::evaluations_v6`. Les droits, la fenêtre de saisie, les versions et les contrôles de cohérence
//! sont décidés par le serveur.

use ent_types::evaluations_v6::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /eva/v6/cours/{id}/serie?periode_id=` (EVA-195) : les élèves du cours, leur moyenne et leur appréciation.
    pub async fn eva6_serie(&self, cours: Uuid, periode: Uuid) -> Result<SerieCoursDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v6/cours/{cours}/serie?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /eva/v6/appreciations` : brouillon ou validation ; version lue envoyée, conflit = erreur.
    pub async fn eva6_saisir(
        &self,
        b: &SaisirAppreciationBody,
    ) -> Result<SaisieAppreciationDto, ApiError> {
        self.appel(Methode::Post, "/eva/v6/appreciations", corps(b)?)
            .await
    }

    /// `POST /eva/v6/appreciations/{id}/jeter` : jette un brouillon de l'acteur (rien ne se supprime).
    pub async fn eva6_jeter(&self, id: Uuid, version_attendue: i32) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eva/v6/appreciations/{id}/jeter"),
            corps(&JeterBrouillonBody { version_attendue })?,
        )
        .await
    }

    /// `GET /eva/v6/appreciations/{id}/historique`.
    pub async fn eva6_historique(&self, id: Uuid) -> Result<Vec<VersionAppreciationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v6/appreciations/{id}/historique"),
            None,
        )
        .await
    }

    /// `GET /eva/v6/eleves/{id}/appreciations?periode_id=` (EVA-204) : relecture des appréciations validées.
    pub async fn eva6_appreciations_eleve(
        &self,
        eleve: Uuid,
        periode: Uuid,
    ) -> Result<AppreciationsEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v6/eleves/{eleve}/appreciations?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /eva/v6/appreciations/{id}/remarques` : remarque adressée à l'auteur, jamais à la famille.
    pub async fn eva6_remarquer(
        &self,
        id: Uuid,
        texte: &str,
        version: i32,
    ) -> Result<RemarqueDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v6/appreciations/{id}/remarques"),
            corps(&RemarqueBody {
                texte: texte.to_string(),
                version,
            })?,
        )
        .await
    }

    /// `GET /eva/v6/remarques` : les remarques que j'ai reçues ou faites.
    pub async fn eva6_remarques(&self) -> Result<Vec<RemarqueDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v6/remarques", None).await
    }

    /// `POST /eva/v6/remarques/{id}/traiter` (destinataire seulement, une fois).
    pub async fn eva6_traiter_remarque(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eva/v6/remarques/{id}/traiter"),
            None,
        )
        .await
    }

    /// `GET /eva/v6/banque` : ma banque de phrases (personnelle, R-V35).
    pub async fn eva6_banque(&self) -> Result<Vec<PhraseBanqueDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v6/banque", None).await
    }

    /// `POST /eva/v6/banque`.
    pub async fn eva6_ajouter_phrase(
        &self,
        b: &AjouterPhraseBody,
    ) -> Result<PhraseBanqueDto, ApiError> {
        self.appel(Methode::Post, "/eva/v6/banque", corps(b)?).await
    }

    /// `POST /eva/v6/banque/{id}/retirer`.
    pub async fn eva6_retirer_phrase(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, &format!("/eva/v6/banque/{id}/retirer"), None)
            .await
    }

    /// `GET /eva/v6/mots-interdits` : lecture pour tout le personnel.
    pub async fn eva6_mots_interdits(&self) -> Result<Vec<MotInterditDto>, ApiError> {
        self.appel(Methode::Get, "/eva/v6/mots-interdits", None)
            .await
    }

    /// `POST /eva/v6/mots-interdits` (`bulletins.publier` ou `notes.corriger`).
    pub async fn eva6_ajouter_mot(&self, mot: &str) -> Result<MotInterditDto, ApiError> {
        self.appel(
            Methode::Post,
            "/eva/v6/mots-interdits",
            corps(&AjouterMotInterditBody {
                mot: mot.to_string(),
            })?,
        )
        .await
    }

    /// `POST /eva/v6/mots-interdits/{id}/retirer`.
    pub async fn eva6_retirer_mot(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eva/v6/mots-interdits/{id}/retirer"),
            None,
        )
        .await
    }
}
