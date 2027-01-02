//! Règles de l'établissement (socle 31) : routes `/regles` d'`ent-api`, inchangées.

use ent_types::regles::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn regles(&self) -> Result<PageReglesDto, ApiError> {
        self.appel(Methode::Get, "/regles", None).await
    }

    /// Douze mois de comptes par règle, sans aucun nom (AU10).
    pub async fn regles_bilan(&self) -> Result<BilanReglesDto, ApiError> {
        self.appel(Methode::Get, "/regles/bilan", None).await
    }

    /// Retour sur une tâche issue d'une règle : `non_pertinente` ou `revision`, motif codé.
    pub async fn regle_retour(
        &self,
        afaire: Uuid,
        nature: &str,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/taches/{afaire}/retour"),
            Some(json!({ "nature": nature, "motif": motif })),
        )
        .await
    }

    pub async fn regle_creer(&self, b: &NouvelleRegleBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/regles",
            Some(json!({ "recette": b.recette, "seuil": b.seuil, "jours": b.jours, "niveau": b.niveau })),
        )
        .await
    }

    pub async fn regle_simuler(&self, version: Uuid) -> Result<SimulationRegleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/regles/versions/{version}/simulation"),
            None,
        )
        .await
    }

    /// `action` : `valider`, `suspendre` ou `reprendre`.
    pub async fn regle_version_action(&self, version: Uuid, action: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/versions/{version}/{action}"),
            None,
        )
        .await
    }

    pub async fn regle_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/regles/{id}"), None)
            .await
    }

    pub async fn regle_journal(&self, id: Uuid) -> Result<Vec<ExecutionRegleDto>, ApiError> {
        self.appel(Methode::Get, &format!("/regles/{id}/journal"), None)
            .await
    }

    pub async fn regle_exclusions(&self, id: Uuid) -> Result<Vec<ExclusionRegleDto>, ApiError> {
        self.appel(Methode::Get, &format!("/regles/{id}/exclusions"), None)
            .await
    }

    pub async fn regle_exclure(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/{id}/exclusions"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn regle_reintegrer(&self, id: Uuid, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/regles/{id}/exclusions/{eleve}"),
            None,
        )
        .await
    }

    /// Jours pendant lesquels les règles d'assiduité attendent, à la rentrée.
    pub async fn regles_gel_rentree(&self) -> Result<i64, ApiError> {
        let v: serde_json::Value = self
            .appel(Methode::Get, "/regles/gel-rentree", None)
            .await?;
        Ok(v["jours"].as_i64().unwrap_or(7))
    }

    pub async fn regles_regler_gel_rentree(&self, jours: i64) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            "/regles/gel-rentree",
            Some(json!({ "jours": jours })),
        )
        .await
        .map(|_| ())
    }

    /// `Some((motif, jours))` suspend toutes les règles ; `None` les relance.
    pub async fn regles_geler(&self, gel: Option<(&str, u16, [bool; 3])>) -> Result<(), ApiError> {
        match gel {
            Some((motif, jours, [relances, rappels, resumes])) => {
                self.appel(
                    Methode::Post,
                    "/regles/gel",
                    Some(
                        json!({ "motif": motif, "jours": jours, "relances": relances,
                        "rappels": rappels, "resumes": resumes }),
                    ),
                )
                .await
            }
            None => self.appel(Methode::Delete, "/regles/gel", None).await,
        }
    }

    /// Libère ou abandonne les envois retenus par la suspension.
    pub async fn regles_envois_retenus(&self, liberer: bool) -> Result<(), ApiError> {
        let action = if liberer { "liberer" } else { "abandonner" };
        self.appel(
            Methode::Post,
            &format!("/regles/gel/retenus/{action}"),
            None,
        )
        .await
    }

    pub async fn controles(&self) -> Result<PageControlesDto, ApiError> {
        self.appel(Methode::Get, "/regles/controles", None).await
    }

    pub async fn controle_activer(&self, code: &str, actif: bool) -> Result<(), ApiError> {
        let verbe = if actif { "activer" } else { "desactiver" };
        self.appel(
            Methode::Post,
            &format!("/regles/controles/{code}/{verbe}"),
            None,
        )
        .await
    }

    pub async fn anomalie_prendre(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/anomalies/{id}/prendre"),
            None,
        )
        .await
    }

    pub async fn anomalie_ignorer(
        &self,
        id: Uuid,
        motif: &str,
        jours: u16,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/anomalies/{id}/ignorer"),
            Some(json!({ "motif": motif, "jours": jours })),
        )
        .await
    }

    pub async fn suivi_vigilance_regler(&self, b: &ReglerVigilanceBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/regles/vigilance",
            Some(json!({
                "actif": b.actif,
                "seuil_retards": b.seuil_retards,
                "seuil_absences": b.seuil_absences,
                "analyse_impact_faite": b.analyse_impact_faite,
                "familles_informees": b.familles_informees,
            })),
        )
        .await
    }

    pub async fn suivi_vigilance_vu(&self, eleve: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/regles/vigilance/{eleve}/vu"),
            None,
        )
        .await
    }
}
