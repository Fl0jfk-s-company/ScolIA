//! Agenda (socle 19) : abonnement iCal (AG10), liste du jour de l'accueil (AG9), disponibilités et créneau commun (AG2).
//! Les droits sont décidés par le serveur.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::{
    AbonnementAgenda, AbonnementAgendaCree, DisponibilitePersonne, JourAccueil, PlageCommune,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /agenda/abonnements`.
    pub async fn agenda_abonnements(&self) -> Result<Vec<AbonnementAgenda>, ApiError> {
        self.appel(Methode::Get, "/agenda/abonnements", None).await
    }

    /// `POST /agenda/abonnements` : l'adresse n'est donnée qu'une fois.
    pub async fn agenda_creer_abonnement(&self) -> Result<AbonnementAgendaCree, ApiError> {
        self.appel(Methode::Post, "/agenda/abonnements", Some(json!({})))
            .await
    }

    /// `DELETE /agenda/abonnements/{id}`.
    pub async fn agenda_revoquer_abonnement(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/agenda/abonnements/{id}"), None)
            .await?;
        Ok(())
    }

    /// `GET /agenda/accueil?jour=` (absent : aujourd'hui).
    pub async fn agenda_accueil_jour(
        &self,
        jour: Option<NaiveDate>,
    ) -> Result<JourAccueil, ApiError> {
        let chemin = match jour {
            Some(j) => format!("/agenda/accueil?jour={j}"),
            None => "/agenda/accueil".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /agenda/accueil/{id}/arrivee` : la personne attendue est là, l'hôte est prévenu.
    pub async fn agenda_accueil_arrivee(&self, rdv: uuid::Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/agenda/accueil/{rdv}/arrivee"),
            None,
        )
        .await
    }

    pub async fn agenda_occupe(&self) -> Result<Vec<ent_types::agenda::PlageOccupee>, ApiError> {
        self.appel(Methode::Get, "/agenda/occupe", None).await
    }

    pub async fn agenda_occupe_ajouter(
        &self,
        p: &ent_types::agenda::PlageOccupee,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/agenda/occupe", Some(serde_json::json!(p)))
            .await
    }

    pub async fn agenda_occupe_retirer(&self, id: uuid::Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/agenda/occupe/{id}"), None)
            .await
    }

    /// `POST /agenda/disponibilites` : libre ou occupé, jamais le motif.
    pub async fn agenda_disponibilites(
        &self,
        personnes: &[Uuid],
        jour: NaiveDate,
        heure_debut: NaiveTime,
        heure_fin: NaiveTime,
    ) -> Result<Vec<DisponibilitePersonne>, ApiError> {
        let corps = json!({
            "personnes": personnes, "jour": jour,
            "heure_debut": heure_debut, "heure_fin": heure_fin,
        });
        self.appel(Methode::Post, "/agenda/disponibilites", Some(corps))
            .await
    }

    /// `POST /agenda/creneau-commun`.
    pub async fn agenda_creneau_commun(
        &self,
        personnes: &[Uuid],
        du: NaiveDate,
        au: NaiveDate,
        duree_min: i64,
    ) -> Result<Vec<PlageCommune>, ApiError> {
        let corps = json!({ "personnes": personnes, "du": du, "au": au, "duree_min": duree_min });
        self.appel(Methode::Post, "/agenda/creneau-commun", Some(corps))
            .await
    }
}
