//! Calendrier de l'année, semaines A/B et fermetures exceptionnelles (socle 5, S3) : routes
//! `/structure/calendrier/*`, `/structure/semaines/*` et `/structure/fermetures/*` d'`ent-api`. Droits vérifiés par
//! le serveur (fermetures : direction et administrateur) ; types d'`ent-types::structure_calendrier`.

use ent_types::structure_calendrier::{
    AdoptionDto, EvenementCalendrierDto, EvenementSaisieDto, FermetureModifDto, FermetureSaisieDto,
    ForcerSemaineDto, HistoriqueFermetureDto, LeverFermetureDto, LibererSemaineDto, MotifDto,
    RapportAdoptionDto, RegleSemaineSaisieDto, ResultatEvenementDto, ResultatFermetureDto,
    SemainesDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /structure/calendrier/evenements` (`annules` : inclut les événements annulés).
    pub async fn evenements_calendrier(
        &self,
        annee_id: Uuid,
        annules: bool,
    ) -> Result<Vec<EvenementCalendrierDto>, ApiError> {
        let chemin = if annules {
            format!("/structure/calendrier/evenements?annee_id={annee_id}&annules=true")
        } else {
            format!("/structure/calendrier/evenements?annee_id={annee_id}")
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /structure/calendrier/evenements`.
    pub async fn creer_evenement_calendrier(
        &self,
        s: &EvenementSaisieDto,
    ) -> Result<ResultatEvenementDto, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/calendrier/evenements",
            Some(corps(s)?),
        )
        .await
    }

    /// `POST /structure/calendrier/evenements/{id}/annuler` : le motif est obligatoire.
    pub async fn annuler_evenement_calendrier(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<EvenementCalendrierDto, ApiError> {
        let m = MotifDto {
            motif: motif.to_string(),
        };
        self.appel(
            Methode::Post,
            &format!("/structure/calendrier/evenements/{id}/annuler"),
            Some(corps(&m)?),
        )
        .await
    }

    /// `POST /structure/calendrier/evenements/{id}/retablir`.
    pub async fn retablir_evenement_calendrier(
        &self,
        id: Uuid,
    ) -> Result<EvenementCalendrierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/calendrier/evenements/{id}/retablir"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /structure/calendrier/adoption` : aperçu (`apercu = true`) ou adoption du calendrier officiel.
    pub async fn adopter_calendrier_officiel(
        &self,
        a: &AdoptionDto,
    ) -> Result<RapportAdoptionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/calendrier/adoption",
            Some(corps(a)?),
        )
        .await
    }

    /// `POST /structure/fermetures` : aperçu (`apercu = true`, rien n'est écrit) ou déclaration.
    pub async fn declarer_fermeture(
        &self,
        s: &FermetureSaisieDto,
    ) -> Result<ResultatFermetureDto, ApiError> {
        self.appel(Methode::Post, "/structure/fermetures", Some(corps(s)?))
            .await
    }

    /// `PUT /structure/fermetures/{id}` : prolonge ou raccourcit une fermeture.
    pub async fn modifier_fermeture(
        &self,
        id: Uuid,
        m: &FermetureModifDto,
    ) -> Result<ResultatFermetureDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/structure/fermetures/{id}"),
            Some(corps(m)?),
        )
        .await
    }

    /// `POST /structure/fermetures/{id}/lever`.
    pub async fn lever_fermeture(
        &self,
        id: Uuid,
        l: &LeverFermetureDto,
    ) -> Result<EvenementCalendrierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/fermetures/{id}/lever"),
            Some(corps(l)?),
        )
        .await
    }

    /// `GET /structure/fermetures/{id}/historique`.
    pub async fn historique_fermeture(
        &self,
        id: Uuid,
    ) -> Result<Vec<HistoriqueFermetureDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/fermetures/{id}/historique"),
            None,
        )
        .await
    }

    /// `GET /structure/semaines` : règle A/B et semaines de l'année.
    pub async fn semaines_calendrier(&self, annee_id: Uuid) -> Result<SemainesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/structure/semaines?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `PUT /structure/semaines` : définit la règle.
    pub async fn definir_semaines(
        &self,
        r: &RegleSemaineSaisieDto,
    ) -> Result<SemainesDto, ApiError> {
        self.appel(Methode::Put, "/structure/semaines", Some(corps(r)?))
            .await
    }

    /// `POST /structure/semaines/forcer`.
    pub async fn forcer_semaine(&self, f: &ForcerSemaineDto) -> Result<SemainesDto, ApiError> {
        self.appel(Methode::Post, "/structure/semaines/forcer", Some(corps(f)?))
            .await
    }

    /// `POST /structure/semaines/liberer` : rend la semaine au calcul.
    pub async fn liberer_semaine(&self, l: &LibererSemaineDto) -> Result<SemainesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/structure/semaines/liberer",
            Some(corps(l)?),
        )
        .await
    }
}
