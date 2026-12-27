//! Accueil, sorties au portail et mise en sûreté (socle 14) : routes `/accueil/*` et `/vs/sorties/*` d'`ent-api`. Les
//! droits (`accueil.*`, `sorties.*`) et les verdicts sont décidés par le serveur.

use chrono::NaiveDate;
use ent_types::accueil::*;
use ent_types::sorties_portail::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn visiteurs_presents(&self) -> Result<VisiteursPresentsDto, ApiError> {
        self.appel(Methode::Get, "/accueil/visites/presents", None)
            .await
    }

    pub async fn enregistrer_visite(&self, b: &VisiteSaisieDto) -> Result<VisiteDto, ApiError> {
        self.appel(Methode::Post, "/accueil/visites", corps(b)?)
            .await
    }

    pub async fn depart_visite(&self, id: Uuid) -> Result<VisiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accueil/visites/{id}/depart"),
            None,
        )
        .await
    }

    pub async fn personnes_autorisees(
        &self,
        eleve: Uuid,
    ) -> Result<PersonnesAutoriseesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/eleves/{eleve}/personnes-autorisees"),
            None,
        )
        .await
    }

    pub async fn remettre_eleve(&self, b: &RemiseSaisieDto) -> Result<RemiseDto, ApiError> {
        self.appel(Methode::Post, "/accueil/remises", corps(b)?)
            .await
    }

    /// `None` : aucune alerte en cours.
    pub async fn alerte_ouverte(&self) -> Result<Option<AlerteDto>, ApiError> {
        self.appel(Methode::Get, "/accueil/alerte", None).await
    }

    pub async fn declencher_alerte(&self, b: &AlerteSaisieDto) -> Result<AlerteDto, ApiError> {
        self.appel(Methode::Post, "/accueil/alerte", corps(b)?)
            .await
    }

    /// Facultatif, après le déclenchement : « c'est bien moi » (mot de passe ou preuve de passkey).
    pub async fn confirmer_alerte(&self, id: Uuid, confirmation: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/accueil/alerte/{id}/confirmer"),
            Some(json!({ "confirmation": confirmation })),
        )
        .await
        .map(|_| ())
    }

    pub async fn lever_alerte(&self, id: Uuid) -> Result<AlerteDto, ApiError> {
        self.appel(Methode::Post, &format!("/accueil/alerte/{id}/lever"), None)
            .await
    }

    pub async fn presents_alerte(&self) -> Result<PresentsAlerteDto, ApiError> {
        self.appel(Methode::Get, "/accueil/alerte/presents", None)
            .await
    }

    pub async fn pointer_alerte(&self, eleve: Uuid, statut: &str) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/accueil/alerte/pointages",
            Some(json!({ "eleve_id": eleve, "statut": statut })),
        )
        .await
        .map(|_| ())
    }

    pub async fn demandes_sortie(&self) -> Result<Vec<DemandeSortiePortailDto>, ApiError> {
        self.appel(Methode::Get, "/vs/sorties/demandes", None).await
    }

    pub async fn decider_demande_sortie(
        &self,
        id: Uuid,
        accepter: bool,
        note: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/vs/sorties/demandes/{id}/decider"),
            Some(json!({ "accepter": accepter, "decision_note": note })),
        )
        .await
        .map(|_| ())
    }

    /// Contrôle au portail : le jour et l'heure de l'appareil sont envoyés (le serveur est en UTC).
    pub async fn controler_sortie(
        &self,
        eleve: Uuid,
        jour: NaiveDate,
        creneau: &str,
        heure: &str,
    ) -> Result<ControlePortailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/vs/sorties/controle",
            Some(json!({ "eleve_id": eleve, "jour": jour, "creneau": creneau, "heure": heure })),
        )
        .await
    }

    pub async fn controles_sortie(
        &self,
        jour: NaiveDate,
    ) -> Result<Vec<ControlePortailDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vs/sorties/controles?jour={jour}"),
            None,
        )
        .await
    }
}
