//! Comptabilité, demandes d'achat récurrentes, relances et regroupements (socle 48, lot CG3b) : routes `/comptabilite/recurrences/*`
//! et `/comptabilite/achats/relances/*` d'`ent-api`. Droits, visibilité et séparation des tâches sont décidés par le serveur ; ce client
//! transporte.

use ent_types::comptabilite_recurrences::*;
use uuid::Uuid;

use crate::comptabilite_achats::{avec_requete, corps};
use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /comptabilite/recurrences?portee=mes|toutes`.
    pub async fn cg_recurrences(
        &self,
        portee: Option<&str>,
    ) -> Result<Vec<RecurrenceDto>, ApiError> {
        let chemin = avec_requete("/comptabilite/recurrences", &[("portee", portee)]);
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/recurrences/{id}`.
    pub async fn cg_recurrence(&self, id: Uuid) -> Result<RecurrenceDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/recurrences/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/recurrences`.
    pub async fn cg_creer_recurrence(
        &self,
        b: &CreerRecurrenceBody,
    ) -> Result<RecurrenceDetailDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/recurrences", Some(corps(b)?))
            .await
    }

    /// `PUT /comptabilite/recurrences/{id}` : remplace le modèle et le calendrier.
    pub async fn cg_modifier_recurrence(
        &self,
        id: Uuid,
        b: &CreerRecurrenceBody,
    ) -> Result<RecurrenceDetailDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/recurrences/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/recurrences/{id}/generer` : prépare maintenant les échéances dues (idempotent).
    pub async fn cg_generer_recurrence(
        &self,
        id: Uuid,
    ) -> Result<GenerationRecurrenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/recurrences/{id}/generer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/recurrences/{id}/{suspendre|reprendre|terminer}` : le motif est obligatoire pour suspendre et terminer.
    pub async fn cg_changer_etat_recurrence(
        &self,
        id: Uuid,
        geste: &str,
        motif: Option<String>,
    ) -> Result<RecurrenceDetailDto, ApiError> {
        if !["suspendre", "reprendre", "terminer"].contains(&geste) {
            return Err(ApiError::Decodage(format!("geste inconnu : {geste}")));
        }
        self.appel(
            Methode::Post,
            &format!("/comptabilite/recurrences/{id}/{geste}"),
            Some(corps(&EtatRecurrenceBody { motif })?),
        )
        .await
    }

    /// `GET /comptabilite/achats/relances/parametres`.
    pub async fn cg_achats_relance_parametres(&self) -> Result<AchatsParametreDto, ApiError> {
        self.appel(
            Methode::Get,
            "/comptabilite/achats/relances/parametres",
            None,
        )
        .await
    }

    /// `PUT /comptabilite/achats/relances/parametres` (`comptabilite.parametrer`) : seuls les champs présents changent.
    pub async fn cg_achats_relance_parametres_modifier(
        &self,
        b: &ModifierAchatsParametreBody,
    ) -> Result<AchatsParametreDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/achats/relances/parametres",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/achats/relances/en-attente?portee=mes|a_traiter`.
    pub async fn cg_demandes_en_attente(
        &self,
        portee: Option<&str>,
    ) -> Result<Vec<DemandeEnAttenteDto>, ApiError> {
        let chemin = avec_requete(
            "/comptabilite/achats/relances/en-attente",
            &[("portee", portee)],
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /comptabilite/achats/relances/{id}/relancer` : relance manuelle du demandeur.
    pub async fn cg_relancer_demande(&self, id: Uuid) -> Result<RelanceResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/relances/{id}/relancer"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/achats/regroupables`.
    pub async fn cg_demandes_regroupables(&self) -> Result<Vec<GroupeRegroupableDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/regroupables", None)
            .await
    }
}
