//! Repas d'un élève (socle 40, lot R4) : calendrier, réservations et prévenances. Routes d'`ent-api`
//! (`repas_famille.rs` et, pour les dispenses, le lot R0). Le serveur juge les droits et les heures limites.

use chrono::{NaiveDate, NaiveDateTime};
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JourRepasDto {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    pub statut: String,
    pub explication: String,
    #[serde(default)]
    pub formule: Option<String>,
    pub peut_reserver: bool,
    #[serde(default)]
    pub reservation_id: Option<Uuid>,
    pub peut_annuler_reservation: bool,
    pub peut_prevenir: bool,
    #[serde(default)]
    pub dispense_id: Option<Uuid>,
    pub peut_reprendre: bool,
    #[serde(default)]
    pub limite: Option<NaiveDateTime>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ResultatReservationDto {
    pub jour: NaiveDate,
    pub reservee: bool,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PlatChoixDto {
    pub id: Uuid,
    pub libelle: String,
    pub vegetarien: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ChoixJourDto {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    pub plats: Vec<PlatChoixDto>,
    #[serde(default)]
    pub choisi: Option<Uuid>,
    pub defaut: Uuid,
    pub limite: NaiveDateTime,
    pub modifiable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PrevisionPlatDto {
    pub plat_id: Uuid,
    pub libelle: String,
    pub par_defaut: bool,
    pub nb_choix: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct IncidentReservationDto {
    pub id: Uuid,
    pub debut: NaiveDateTime,
    pub fin: NaiveDateTime,
    pub motif: String,
}

impl ApiClient {
    /// `GET /eleves/{id}/repas/choix?du=&au=` : les jours où plusieurs plats sont proposés.
    pub async fn repas_choix(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ChoixJourDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/choix?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/repas/choix`.
    pub async fn repas_choisir(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jour: NaiveDate,
        plat_id: Uuid,
    ) -> Result<(), ApiError> {
        let corps =
            serde_json::json!({ "activite_id": activite_id, "jour": jour, "plat_id": plat_id });
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/choix"),
            Some(corps),
        )
        .await
    }

    /// `GET /repas/choix/previsions?activite_id=&jour=`.
    pub async fn repas_choix_previsions(
        &self,
        activite: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<PrevisionPlatDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/repas/choix/previsions?activite_id={activite}&jour={jour}"),
            None,
        )
        .await
    }

    /// `GET /repas/indisponibilites`.
    pub async fn repas_indisponibilites(&self) -> Result<Vec<IncidentReservationDto>, ApiError> {
        self.appel(Methode::Get, "/repas/indisponibilites", None)
            .await
    }

    /// `POST /repas/indisponibilites` : elle repousse les heures limites de sa durée.
    pub async fn repas_declarer_indisponibilite(
        &self,
        debut: NaiveDateTime,
        fin: NaiveDateTime,
        motif: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "debut": debut, "fin": fin, "motif": motif });
        self.appel::<()>(Methode::Post, "/repas/indisponibilites", Some(corps))
            .await
    }

    /// `GET /eleves/{id}/repas/calendrier?du=&au=`.
    pub async fn repas_calendrier(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<JourRepasDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/calendrier?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/repas/reservations`.
    pub async fn repas_reserver(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jours: &[NaiveDate],
    ) -> Result<Vec<ResultatReservationDto>, ApiError> {
        let corps = serde_json::json!({ "activite_id": activite_id, "jours": jours });
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/reservations"),
            Some(corps),
        )
        .await
    }

    /// `POST /eleves/{id}/repas/reservations/{reservation}/annuler`.
    pub async fn repas_reservation_annuler(
        &self,
        eleve: Uuid,
        reservation: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/reservations/{reservation}/annuler"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/repas/dispenses` : « il ne mangera pas ce jour-là ».
    pub async fn repas_prevenir_absence(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jour: NaiveDate,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "activite_id": activite_id, "jour": jour });
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/eleves/{eleve}/repas/dispenses"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// `POST /eleves/{id}/repas/dispenses/{dispense}/annuler` : « finalement il mange ».
    pub async fn repas_reprendre(&self, eleve: Uuid, dispense: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/eleves/{eleve}/repas/dispenses/{dispense}/annuler"),
                None,
            )
            .await?;
        Ok(())
    }
}

/// RES-122 : jours de repas d'un élève pour un service, et la demande de changement en attente.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct JoursRepasEleveDto {
    pub activite_id: Uuid,
    pub service: String,
    /// Lundi à dimanche.
    pub ouverts: [bool; 7],
    pub jours: [bool; 7],
    #[serde(default)]
    pub demande: Option<DemandeJoursDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeJoursDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub activite_id: Uuid,
    pub service: String,
    pub jours: [bool; 7],
    pub a_partir_de: NaiveDate,
    pub statut: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DuplicationMenusDto {
    pub copies: usize,
    pub ignores: usize,
}

impl ApiClient {
    pub async fn repas_jours_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<JoursRepasEleveDto>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/repas/jours"), None)
            .await
    }

    pub async fn repas_demander_jours(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jours: [bool; 7],
        a_partir_de: NaiveDate,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "activite_id": activite_id, "jours": jours, "a_partir_de": a_partir_de });
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/jours"),
            Some(corps),
        )
        .await
    }

    pub async fn repas_demandes_jours(&self) -> Result<Vec<DemandeJoursDto>, ApiError> {
        self.appel(Methode::Get, "/repas/demandes-jours", None)
            .await
    }

    pub async fn repas_demande_jours_decider(
        &self,
        id: Uuid,
        accepter: bool,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "accepter": accepter });
        self.appel::<()>(
            Methode::Post,
            &format!("/repas/demandes-jours/{id}/decision"),
            Some(corps),
        )
        .await
    }

    pub async fn repas_dupliquer_menus(
        &self,
        activite_id: Uuid,
        source: NaiveDate,
        cible: NaiveDate,
    ) -> Result<DuplicationMenusDto, ApiError> {
        let corps =
            serde_json::json!({ "activite_id": activite_id, "source": source, "cible": cible });
        self.appel(Methode::Post, "/repas/menus-duplication", Some(corps))
            .await
    }
}
