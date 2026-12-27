//! Périscolaire (socle 43, PS1, PS7, PS8) : organisateurs, règles d'activité, réglage d'attribution, tirage et
//! reconduction. Droits décidés par le serveur ; types d'`ent-types::periscolaire_regles`.

use ent_types::periscolaire_regles::{
    AttributionDto, OrganisateurDto, ReglagePeriscolaireDto, ReglesActiviteBody, ReglesActiviteDto,
    ResultatReconductionDto,
};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /periscolaire/organisateurs`.
    pub async fn periscolaire_organisateurs(&self) -> Result<Vec<OrganisateurDto>, ApiError> {
        self.appel(Methode::Get, "/periscolaire/organisateurs", None)
            .await
    }

    /// `POST /periscolaire/organisateurs` (201).
    pub async fn periscolaire_creer_organisateur(
        &self,
        code: &str,
        libelle: &str,
        nature: &str,
    ) -> Result<OrganisateurDto, ApiError> {
        self.appel(
            Methode::Post,
            "/periscolaire/organisateurs",
            Some(json!({ "code": code, "libelle": libelle, "nature": nature })),
        )
        .await
    }

    /// `GET /periscolaire/reglage`.
    pub async fn periscolaire_reglage(&self) -> Result<ReglagePeriscolaireDto, ApiError> {
        self.appel(Methode::Get, "/periscolaire/reglage", None)
            .await
    }

    /// `PUT /periscolaire/reglage`.
    pub async fn periscolaire_definir_reglage(
        &self,
        r: &ReglagePeriscolaireDto,
    ) -> Result<ReglagePeriscolaireDto, ApiError> {
        let corps = json!({ "attribution": r.attribution, "priorites": r.priorites });
        self.appel(Methode::Put, "/periscolaire/reglage", Some(corps))
            .await
    }

    /// `GET /periscolaire/activites/{id}/regles`.
    pub async fn periscolaire_regles(&self, id: Uuid) -> Result<ReglesActiviteDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/activites/{id}/regles"),
            None,
        )
        .await
    }

    /// `PUT /periscolaire/activites/{id}/regles` : remplace l'ensemble.
    pub async fn periscolaire_definir_regles(
        &self,
        id: Uuid,
        r: &ReglesActiviteBody,
    ) -> Result<ReglesActiviteDto, ApiError> {
        let corps: Value = json!(r);
        self.appel(
            Methode::Put,
            &format!("/periscolaire/activites/{id}/regles"),
            Some(corps),
        )
        .await
    }

    /// `POST /periscolaire/activites/{id}/accords` : avance les inscriptions dont l'accord est arrivé.
    pub async fn periscolaire_actualiser_accords(&self, id: Uuid) -> Result<i64, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/activites/{id}/accords"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/activites/{id}/attribution` : aperçu ou tirage.
    pub async fn periscolaire_attribuer(
        &self,
        id: Uuid,
        apercu: bool,
        graine: Option<i64>,
    ) -> Result<AttributionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/periscolaire/activites/{id}/attribution"),
            Some(json!({ "apercu": apercu, "graine": graine })),
        )
        .await
    }

    /// `GET /periscolaire/activites/{id}/attribution` : trace et rejeu d'un tirage fait.
    pub async fn periscolaire_tirage(&self, id: Uuid) -> Result<AttributionDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/periscolaire/activites/{id}/attribution"),
            None,
        )
        .await
    }

    /// `POST /periscolaire/reconduction` : aperçu ou reconduction.
    pub async fn periscolaire_reconduire(
        &self,
        activites: &[Uuid],
        du: &str,
        au: &str,
        avec_inscriptions: bool,
        apercu: bool,
    ) -> Result<ResultatReconductionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/periscolaire/reconduction",
            Some(json!({
                "activite_ids": activites, "du": du, "au": au,
                "avec_inscriptions": avec_inscriptions, "apercu": apercu
            })),
        )
        .await
    }
}
