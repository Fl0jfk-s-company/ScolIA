//! Situation familiale d'un élève (socle 4, lots A3, A4, A5) : résidence, décisions sur l'autorité,
//! fin d'un lien, interdictions et remise d'un élève à l'accueil. Le serveur décide de tout (droits,
//! pièce exigée, effets, verdict de remise) ; ce client ne fait que transporter.

use chrono::NaiveDate;
use ent_types::accueil::{PersonnesAutoriseesDto, RemiseDto, RemiseSaisieDto};
use ent_types::dossier::{InterdictionBody, LeverInterdictionBody};
use ent_types::dossier_foyers::{
    AjouterMembreBody, CreerFoyerBody, ExceptionResidenceBody, ExceptionResidenceDto,
    FermerResidenceBody, FoyerDto, ResidenceBody, ResidenceDto, ResidenceEleveDto,
    RetirerMembreBody,
};
use ent_types::dossier_liens_juridiques::{
    CloreLienBody, DecisionAutoriteBody, DecisionAutoriteDto, HistoriqueLienDto,
};
use ent_types::dossier_separation::{
    SeparationBody, SeparationPreparationDto, SeparationResultatDto,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /dossier/eleves/{id}/residence`.
    pub async fn fam_residence(&self, eleve: Uuid) -> Result<ResidenceEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve}/residence"),
            None,
        )
        .await
    }

    /// `POST /dossier/eleves/{id}/residences`.
    pub async fn fam_definir_residence(
        &self,
        eleve: Uuid,
        body: &ResidenceBody,
    ) -> Result<ResidenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve}/residences"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /dossier/eleves/{id}/residences/{rid}/fermer`.
    pub async fn fam_fermer_residence(
        &self,
        eleve: Uuid,
        residence: Uuid,
        au: NaiveDate,
    ) -> Result<ResidenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve}/residences/{residence}/fermer"),
            Some(corps(&FermerResidenceBody { au })?),
        )
        .await
    }

    /// `POST /dossier/eleves/{id}/exceptions-residence` : échange ponctuel de garde.
    pub async fn fam_declarer_exception(
        &self,
        eleve: Uuid,
        body: &ExceptionResidenceBody,
    ) -> Result<ExceptionResidenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve}/exceptions-residence"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST …/exceptions-residence/{xid}/contester` ou `/annuler`.
    pub async fn fam_changer_exception(
        &self,
        eleve: Uuid,
        exception: Uuid,
        contester: bool,
    ) -> Result<ExceptionResidenceDto, ApiError> {
        let geste = if contester { "contester" } else { "annuler" };
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve}/exceptions-residence/{exception}/{geste}"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /dossier/foyers` : nouveau foyer (avec ses membres).
    pub async fn fam_creer_foyer(&self, body: &CreerFoyerBody) -> Result<FoyerDto, ApiError> {
        self.appel(Methode::Post, "/dossier/foyers", Some(corps(body)?))
            .await
    }

    /// `GET /dossier/foyers/{id}`.
    pub async fn fam_lire_foyer(&self, foyer: Uuid) -> Result<FoyerDto, ApiError> {
        self.appel(Methode::Get, &format!("/dossier/foyers/{foyer}"), None)
            .await
    }

    /// `POST /dossier/foyers/{id}/membres`.
    pub async fn fam_ajouter_membre(
        &self,
        foyer: Uuid,
        body: &AjouterMembreBody,
    ) -> Result<FoyerDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/foyers/{foyer}/membres"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /dossier/foyers/{id}/membres/{personne}/retirer` : l'appartenance est close à la date dite.
    pub async fn fam_retirer_membre(
        &self,
        foyer: Uuid,
        personne: Uuid,
        au: Option<NaiveDate>,
    ) -> Result<FoyerDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/foyers/{foyer}/membres/{personne}/retirer"),
            Some(corps(&RetirerMembreBody { au })?),
        )
        .await
    }

    /// `GET /dossier/foyers/{id}/separation` : ce que l'assistant de séparation affiche.
    pub async fn fam_preparer_separation(
        &self,
        foyer: Uuid,
    ) -> Result<SeparationPreparationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/foyers/{foyer}/separation"),
            None,
        )
        .await
    }

    /// `POST /dossier/foyers/{id}/separation` (aperçu avec `apercu`).
    pub async fn fam_separer_foyer(
        &self,
        foyer: Uuid,
        body: &SeparationBody,
    ) -> Result<SeparationResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/foyers/{foyer}/separation"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /dossier/liens/{id}/decision-autorite` (aperçu avec `apercu`).
    pub async fn fam_decision_autorite(
        &self,
        lien: Uuid,
        body: &DecisionAutoriteBody,
    ) -> Result<DecisionAutoriteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/liens/{lien}/decision-autorite"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /dossier/liens/{id}/clore`.
    pub async fn fam_clore_lien(
        &self,
        lien: Uuid,
        date_fin: Option<NaiveDate>,
    ) -> Result<DecisionAutoriteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/liens/{lien}/clore"),
            Some(corps(&CloreLienBody { date_fin })?),
        )
        .await
    }

    /// `GET /dossier/liens/{id}/decisions` : historique juridique.
    pub async fn fam_decisions_lien(&self, lien: Uuid) -> Result<HistoriqueLienDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/liens/{lien}/decisions"),
            None,
        )
        .await
    }

    /// `POST /dossier/eleves/{id}/interdictions`.
    pub async fn fam_poser_interdiction(
        &self,
        eleve: Uuid,
        body: &InterdictionBody,
    ) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/eleves/{eleve}/interdictions"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /dossier/interdictions/{id}/lever` (204).
    pub async fn fam_lever_interdiction(&self, id: Uuid, motif: String) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/dossier/interdictions/{id}/lever"),
            Some(corps(&LeverInterdictionBody { motif })?),
        )
        .await
    }

    /// `GET /accueil/eleves/{id}/personnes-autorisees` : qui peut prendre l'élève aujourd'hui.
    pub async fn fam_personnes_autorisees(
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

    /// `POST /accueil/remises` : remettre l'élève ; un refus est une erreur 403 avec son explication.
    pub async fn fam_remettre(&self, body: &RemiseSaisieDto) -> Result<RemiseDto, ApiError> {
        self.appel(Methode::Post, "/accueil/remises", Some(corps(body)?))
            .await
    }

    /// `GET /accueil/remises?du=&au=` (droit `accueil.registre`, consultation journalisée).
    pub async fn fam_remises(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<RemiseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/accueil/remises?du={du}&au={au}"),
            None,
        )
        .await
    }
}
