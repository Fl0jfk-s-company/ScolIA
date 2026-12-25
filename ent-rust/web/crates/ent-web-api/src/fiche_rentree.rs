//! Fiche de rentrée (socle 4, lot A8) : routes `/fiche-rentree*` d'`ent-api`.
//! Le serveur décide de tout (droits, états, cloisonnement entre titulaires) ; ce client transporte.

use ent_types::fiche_rentree::{
    CampagneFicheDto, CampagneFicheSaisieDto, FicheRentreeDto, FicheSecretariatDto,
    LigneFileFicheDto, ReponseSectionDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /fiche-rentree/mes-fiches` : les fiches du titulaire connecté (jamais mises en cache).
    pub async fn mes_fiches_rentree(&self) -> Result<Vec<FicheRentreeDto>, ApiError> {
        self.appel(Methode::Get, "/fiche-rentree/mes-fiches", None)
            .await
    }

    /// `PUT /fiche-rentree/mes-fiches/{id}/sections/{section}` : « rien n'a changé » ou une correction.
    pub async fn repondre_section_fiche(
        &self,
        fiche: Uuid,
        section: &str,
        reponse: &ReponseSectionDto,
    ) -> Result<FicheRentreeDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/fiche-rentree/mes-fiches/{fiche}/sections/{section}"),
            Some(corps(reponse)?),
        )
        .await
    }

    /// `POST /fiche-rentree/mes-fiches/{id}/envoyer` : envoie la fiche (toutes les sections répondues).
    pub async fn envoyer_fiche_rentree(&self, fiche: Uuid) -> Result<FicheRentreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/fiche-rentree/mes-fiches/{fiche}/envoyer"),
            None,
        )
        .await
    }

    /// `GET /fiche-rentree/campagnes` : campagnes de l'établissement (`fiche_rentree.gerer`).
    pub async fn campagnes_fiche_rentree(&self) -> Result<Vec<CampagneFicheDto>, ApiError> {
        self.appel(Methode::Get, "/fiche-rentree/campagnes", None)
            .await
    }

    /// `POST /fiche-rentree/campagnes` : ouvre une campagne (une fiche par titulaire).
    pub async fn ouvrir_campagne_fiche_rentree(
        &self,
        saisie: &CampagneFicheSaisieDto,
    ) -> Result<CampagneFicheDto, ApiError> {
        self.appel(
            Methode::Post,
            "/fiche-rentree/campagnes",
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /fiche-rentree/campagnes/{id}/clore`.
    pub async fn clore_campagne_fiche_rentree(
        &self,
        campagne: Uuid,
    ) -> Result<CampagneFicheDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/fiche-rentree/campagnes/{campagne}/clore"),
            None,
        )
        .await
    }

    /// `GET /fiche-rentree/campagnes/{id}/fiches` : file de traitement, filtrée par état si donné.
    pub async fn file_fiches_rentree(
        &self,
        campagne: Uuid,
        etat: Option<&str>,
    ) -> Result<Vec<LigneFileFicheDto>, ApiError> {
        let chemin = match etat {
            Some(e) => format!("/fiche-rentree/campagnes/{campagne}/fiches?etat={e}"),
            None => format!("/fiche-rentree/campagnes/{campagne}/fiches"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /fiche-rentree/fiches/{id}` : une fiche avec les remarques de la famille.
    pub async fn fiche_rentree_secretariat(
        &self,
        fiche: Uuid,
    ) -> Result<FicheSecretariatDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/fiche-rentree/fiches/{fiche}"),
            None,
        )
        .await
    }

    /// `POST /fiche-rentree/fiches/{id}/traiter` : la fiche envoyée a été lue et saisie.
    pub async fn traiter_fiche_rentree(&self, fiche: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/fiche-rentree/fiches/{fiche}/traiter"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `POST /fiche-rentree/fiches/{id}/dispenser`.
    pub async fn dispenser_fiche_rentree(&self, fiche: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/fiche-rentree/fiches/{fiche}/dispenser"),
                None,
            )
            .await?;
        Ok(())
    }
}
