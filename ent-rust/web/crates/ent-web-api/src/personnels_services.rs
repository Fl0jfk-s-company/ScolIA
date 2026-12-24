//! Services d'enseignement et interventions (socle 6, lot P3) : routes `/personnels/services`,
//! `/personnels/interventions` et `/personnels/moi/services` d'`ent-api`, inchangées. Les droits (`services.gerer`
//! pour écrire, `personnels.services.lire` pour lire) sont décidés par le serveur ; types d'`ent-types::personnels_services`.

use chrono::NaiveDate;
use ent_types::personnels_services::{
    AjouterIntervenantBody, CloreServiceBody, CorrigerInterventionBody, CreerServiceBody,
    CreneauSansServiceDto, MesServicesDto, ModifierServiceBody, NommerSuppleantBody,
    RemplacementAgentDto, RemplacerAgentBody, RepartitionDto, ServiceDto, ServiceRemplaceDto,
    TerminerInterventionBody,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Corps JSON d'un type `ent-types` (sérialisation sans échec pour ces structures simples).
fn corps<T: serde::Serialize>(b: &T) -> Option<serde_json::Value> {
    serde_json::to_value(b).ok()
}

impl ApiClient {
    /// `GET /personnels/services?annee_id=&etat=&vacants=` : répartition (services, couverture par agent, vacants).
    pub async fn repartition_services(
        &self,
        annee: Option<Uuid>,
        etat: &str,
        vacants: bool,
    ) -> Result<RepartitionDto, ApiError> {
        let mut params: Vec<String> = Vec::new();
        if let Some(a) = annee {
            params.push(format!("annee_id={a}"));
        }
        // L'état est un code fermé (`ouvert`, `prevu`, `clos`, `annule`) : jamais de saisie libre.
        if matches!(etat, "ouvert" | "prevu" | "clos" | "annule") {
            params.push(format!("etat={etat}"));
        }
        if vacants {
            params.push("vacants=true".to_string());
        }
        let chemin = if params.is_empty() {
            "/personnels/services".to_string()
        } else {
            format!("/personnels/services?{}", params.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /personnels/services/{id}`.
    pub async fn service_personnel(&self, id: Uuid) -> Result<ServiceDto, ApiError> {
        self.appel(Methode::Get, &format!("/personnels/services/{id}"), None)
            .await
    }

    /// `POST /personnels/services` (201) : crée un service (PRS-40).
    pub async fn creer_service_personnel(
        &self,
        b: &CreerServiceBody,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(Methode::Post, "/personnels/services", corps(b))
            .await
    }

    /// `PUT /personnels/services/{id}` : modifie heures, période, modalité, code (PRS-41).
    pub async fn modifier_service_personnel(
        &self,
        id: Uuid,
        b: &ModifierServiceBody,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/personnels/services/{id}"),
            corps(b),
        )
        .await
    }

    /// `POST /personnels/services/{id}/remplacer` (201) : nouvelle cible ou matière à une date (PRS-42).
    pub async fn remplacer_service_personnel(
        &self,
        id: Uuid,
        a_partir_du: NaiveDate,
        reprendre_intervenants: bool,
        classe: Option<Uuid>,
        matiere: Option<Uuid>,
    ) -> Result<ServiceRemplaceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/services/{id}/remplacer"),
            Some(json!({
                "a_partir_du": a_partir_du,
                "classe_id": classe,
                "matiere_id": matiere,
                "reprendre_intervenants": reprendre_intervenants,
            })),
        )
        .await
    }

    /// `POST /personnels/services/{id}/clore` : dernier jour du service (PRS-43).
    pub async fn clore_service_personnel(
        &self,
        id: Uuid,
        au: NaiveDate,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/services/{id}/clore"),
            corps(&CloreServiceBody { au: Some(au) }),
        )
        .await
    }

    /// `POST /personnels/services/{id}/annuler` : seulement un service sans aucune saisie (PRS-43).
    pub async fn annuler_service_personnel(&self, id: Uuid) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/services/{id}/annuler"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /personnels/services/{id}/ouvrir` : ouvre un service prévu (PRS-43).
    pub async fn ouvrir_service_personnel(&self, id: Uuid) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/services/{id}/ouvrir"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /personnels/services/{id}/intervenants` (201) : titulaire, co-enseignant, assistant… (PRS-44, 45).
    pub async fn ajouter_intervenant_service(
        &self,
        id: Uuid,
        b: &AjouterIntervenantBody,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/services/{id}/intervenants"),
            corps(b),
        )
        .await
    }

    /// `POST /personnels/services/{id}/suppleance` (201) : nomme un suppléant (PRS-46).
    pub async fn nommer_suppleant_service(
        &self,
        id: Uuid,
        b: &NommerSuppleantBody,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/services/{id}/suppleance"),
            corps(b),
        )
        .await
    }

    /// `POST /personnels/interventions/{id}/terminer` : dernier jour de l'intervention.
    pub async fn terminer_intervention_service(
        &self,
        id: Uuid,
        au: NaiveDate,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/interventions/{id}/terminer"),
            corps(&TerminerInterventionBody { au: Some(au) }),
        )
        .await
    }

    /// `POST /personnels/interventions/{id}/corriger` : annule une erreur sans l'effacer (PRS-47).
    pub async fn corriger_intervention_service(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<ServiceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/interventions/{id}/corriger"),
            corps(&CorrigerInterventionBody {
                motif: motif.to_string(),
                remplacement: None,
            }),
        )
        .await
    }

    /// `POST /personnels/services/remplacer-agent` : aperçu (`apercu = true`, rien n'est écrit) puis application (PRS-48).
    pub async fn remplacer_agent_services(
        &self,
        b: &RemplacerAgentBody,
    ) -> Result<RemplacementAgentDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/services/remplacer-agent",
            corps(b),
        )
        .await
    }

    /// `GET /personnels/moi/services` : les services de l'agent connecté (PRS-54).
    pub async fn mes_services_personnel(&self) -> Result<MesServicesDto, ApiError> {
        self.appel(Methode::Get, "/personnels/moi/services", None)
            .await
    }

    /// `GET /personnels/services/creneaux-sans-service` : créneaux d'emploi du temps sans service.
    pub async fn creneaux_sans_service(&self) -> Result<Vec<CreneauSansServiceDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/personnels/services/creneaux-sans-service",
            None,
        )
        .await
    }
}
