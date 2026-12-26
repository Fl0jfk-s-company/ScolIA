//! Boîtes de service (socle 16, lot M3) : routes `/messagerie/boites*` d'`ent-api/src/messagerie_m3.rs`. Les droits
//! (`messagerie.boite.traiter`, appartenance à la boîte, `messagerie.boites.gerer`) sont jugés par le serveur.

use ent_types::messagerie_boites::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// Les boîtes dont je suis membre (toutes pour qui les gère).
    pub async fn boites_service(&self) -> Result<Vec<BoiteServiceDto>, ApiError> {
        self.appel(Methode::Get, "/messagerie/boites", None).await
    }

    /// `code` du catalogue fourni (vie scolaire, secrétariat…).
    pub async fn creer_boite_service(&self, code: &str) -> Result<BoiteServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            "/messagerie/boites",
            Some(json!({ "code": code, "catalogue": true })),
        )
        .await
    }

    pub async fn membres_boite_service(&self, id: Uuid) -> Result<Vec<MembreBoiteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/boites/{id}/membres"),
            None,
        )
        .await
    }

    pub async fn designer_membre_boite_service(
        &self,
        id: Uuid,
        personne: Uuid,
        du: chrono::NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{id}/membres"),
            Some(json!({ "personne_id": personne, "du": du })),
        )
        .await
    }

    /// `statut` vide : toute la file.
    pub async fn file_boite_service(
        &self,
        id: Uuid,
        statut: &str,
    ) -> Result<Vec<LigneFileBoiteDto>, ApiError> {
        let mut chemin = format!("/messagerie/boites/{id}/file");
        if !statut.is_empty() {
            chemin.push_str(&format!("?statut={statut}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `geste` : `prendre`, `attente-famille` ou `traiter`.
    pub async fn geste_fil_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
        geste: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils/{fil}/{geste}"),
            None,
        )
        .await
    }

    /// Répondre **au nom de la boîte**.
    pub async fn repondre_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
        corps: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils/{fil}/repondre"),
            Some(json!({ "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn notes_fil_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
    ) -> Result<Vec<NoteBoiteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/messagerie/boites/{boite}/fils/{fil}/notes"),
            None,
        )
        .await
    }

    pub async fn noter_fil_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
        corps: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils/{fil}/notes"),
            Some(json!({ "corps": corps })),
        )
        .await
        .map(|_| ())
    }

    pub async fn transferer_fil_boite(
        &self,
        boite: Uuid,
        fil: Uuid,
        vers: Uuid,
        note: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/messagerie/boites/{boite}/fils/{fil}/transferer"),
            Some(json!({ "vers": vers, "note": note })),
        )
        .await
    }
}
