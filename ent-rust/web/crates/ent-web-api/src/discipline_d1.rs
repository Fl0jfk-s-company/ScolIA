//! Discipline (socle 13, lot D1) : déclaration, file, fiche d'un incident, suites, retour au déclarant. Routes
//! `/discipline/*` d'`ent-api/src/discipline.rs` ; types d'`ent-types::discipline_d1`. Les droits
//! (`incidents.declarer`, `discipline.incidents.traiter`) sont vérifiés par le serveur.

use chrono::NaiveDate;
use ent_types::discipline_d1::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /discipline/categories` : catégories de faits de l'établissement.
    pub async fn discipline_categories(&self) -> Result<Vec<CategorieFaitDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/categories", None)
            .await
    }

    /// `POST /discipline/categories` : créer (`id` absent) ou modifier une catégorie (`discipline.parametrer`).
    pub async fn discipline_enregistrer_categorie(
        &self,
        id: Option<Uuid>,
        code_scolia: &str,
        libelle: &str,
        actif: bool,
        ordre: i16,
    ) -> Result<CategorieFaitDto, ApiError> {
        self.appel(
            Methode::Post,
            "/discipline/categories",
            Some(serde_json::json!({
                "id": id, "code_scolia": code_scolia, "libelle": libelle, "actif": actif, "ordre": ordre,
            })),
        )
        .await
    }

    /// `POST /discipline/incidents` : déclarer un incident (tout personnel, `incidents.declarer`).
    pub async fn discipline_declarer(
        &self,
        b: &DeclarationIncidentBody,
    ) -> Result<IncidentDeclareDto, ApiError> {
        self.appel(Methode::Post, "/discipline/incidents", corps(b)?)
            .await
    }

    /// `GET /discipline/mes-declarations` : le retour au déclarant.
    pub async fn discipline_mes_declarations(&self) -> Result<Vec<RetourDeclarantDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/mes-declarations", None)
            .await
    }

    /// `GET /discipline/file` : la file de traitement (`discipline.incidents.traiter`).
    pub async fn discipline_file(&self) -> Result<Vec<LigneFileDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/file", None).await
    }

    /// `GET /discipline/incidents/{id}`.
    pub async fn discipline_incident(&self, id: Uuid) -> Result<IncidentDto, ApiError> {
        self.appel(Methode::Get, &format!("/discipline/incidents/{id}"), None)
            .await
    }

    /// `POST /discipline/incidents/{id}/prise-en-charge`.
    pub async fn discipline_prendre_en_charge(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/incidents/{id}/prise-en-charge"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/incidents/{id}/personnes` : ajouter une personne à l'incident.
    pub async fn discipline_ajouter_personne(
        &self,
        id: Uuid,
        p: &PersonneDeclareeBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/incidents/{id}/personnes"),
                corps(p)?,
            )
            .await?;
        Ok(())
    }

    /// `POST /discipline/impliques/{id}/clore` : retire la personne, ou requalifie son rôle.
    pub async fn discipline_clore_role(
        &self,
        implique: Uuid,
        nouveau_role: Option<&str>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/impliques/{implique}/clore"),
                Some(json!({ "nouveau_role": nouveau_role })),
            )
            .await?;
        Ok(())
    }

    /// `POST /discipline/impliques/{id}/suites` : la suite décidée pour cette personne.
    pub async fn discipline_decider_suite(
        &self,
        implique: Uuid,
        b: &SuiteBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/impliques/{implique}/suites"),
                corps(b)?,
            )
            .await?;
        Ok(())
    }

    /// `POST /discipline/incidents/{id}/texte-famille` : texte validé pour les familles (commun si `implique` vide).
    pub async fn discipline_texte_famille(
        &self,
        id: Uuid,
        implique: Option<Uuid>,
        texte: &str,
    ) -> Result<TexteFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/incidents/{id}/texte-famille"),
            Some(json!({ "implique_id": implique, "texte": texte })),
        )
        .await
    }

    /// `POST /discipline/incidents/{id}/rapports` : demander un rapport à un agent.
    pub async fn discipline_demander_rapport(
        &self,
        id: Uuid,
        agent_user_id: Uuid,
        echeance: NaiveDate,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/incidents/{id}/rapports"),
                Some(json!({ "agent_user_id": agent_user_id, "echeance": echeance })),
            )
            .await?;
        Ok(())
    }

    /// `GET /discipline/rapports/a-rendre` : mes rapports attendus.
    pub async fn discipline_rapports_a_rendre(&self) -> Result<Vec<RapportAttenduDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/rapports/a-rendre", None)
            .await
    }

    /// `POST /discipline/rapports/{id}/rendre`.
    pub async fn discipline_rendre_rapport(&self, id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/rapports/{id}/rendre"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    /// `POST /discipline/incidents/{id}/clore`.
    pub async fn discipline_clore_incident(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/incidents/{id}/clore"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /discipline/incidents/{id}/classer` : classer sans suite, avec motif.
    pub async fn discipline_classer(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/incidents/{id}/classer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /discipline/incidents/{id}/fusionner` : rattacher un doublon à l'incident `dans`.
    pub async fn discipline_fusionner(&self, id: Uuid, dans: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/incidents/{id}/fusionner"),
            Some(json!({ "dans": dans })),
        )
        .await
    }
}
