//! Équipes du personnel (socle 6, lot P11e, PRS-71 à PRS-75) : routes `/personnels/equipes…` d'`ent-api`,
//! inchangées. Lecture avec `personnels.services.lire`, écriture avec `equipes.gerer` (décidé par le serveur).
//! Les corps de requête du serveur sont désérialisés seulement : ils sont écrits ici en JSON.

use chrono::NaiveDate;
use ent_types::personnels_equipes::{EquipeCalculeeDto, EquipeDto, TypeEquipeDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /personnels/equipes` : équipes de l'établissement (les closes sur demande).
    pub async fn equipes_personnel(&self, avec_closes: bool) -> Result<Vec<EquipeDto>, ApiError> {
        let chemin = if avec_closes {
            "/personnels/equipes?avec_closes=true"
        } else {
            "/personnels/equipes"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `GET /personnels/equipes/calculee?nature=eleve` : l'équipe d'un élève (sa famille et lui n'y ont que la leur).
    pub async fn equipe_de_l_eleve(
        &self,
        eleve: uuid::Uuid,
    ) -> Result<EquipeCalculeeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/personnels/equipes/calculee?nature=eleve&cible_id={eleve}"),
            None,
        )
        .await
    }

    /// `GET /personnels/equipes/types`.
    pub async fn types_equipe(&self) -> Result<Vec<TypeEquipeDto>, ApiError> {
        self.appel(Methode::Get, "/personnels/equipes/types", None)
            .await
    }

    /// `POST /personnels/equipes` : équipe sans élève pour objet ; les membres s'ajoutent ensuite.
    pub async fn creer_equipe(
        &self,
        type_code: &str,
        libelle: &str,
        liste_diffusion: bool,
        visible_annuaire: bool,
        confidentielle: bool,
    ) -> Result<EquipeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/personnels/equipes",
            Some(json!({
                "type_code": type_code,
                "libelle": libelle,
                "liste_diffusion": liste_diffusion,
                "visible_annuaire": visible_annuaire,
                "confidentielle": confidentielle,
            })),
        )
        .await
    }

    /// `POST /personnels/equipes/{id}/membres` : ajoute un agent (`coordinateur` ou `membre`).
    pub async fn ajouter_membre_equipe(
        &self,
        equipe: Uuid,
        agent: Uuid,
        role: &str,
    ) -> Result<EquipeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/equipes/{equipe}/membres"),
            Some(json!({ "agent_id": agent, "role_dans_equipe": role })),
        )
        .await
    }

    /// `POST /personnels/equipes/{id}/membres/{membre}/terminer` : fin de participation à la date donnée.
    pub async fn terminer_membre_equipe(
        &self,
        equipe: Uuid,
        membre: Uuid,
        au: NaiveDate,
    ) -> Result<EquipeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/equipes/{equipe}/membres/{membre}/terminer"),
            Some(json!({ "au": au })),
        )
        .await
    }

    /// `POST /personnels/equipes/{id}/clore` : dernier jour de l'équipe.
    pub async fn clore_equipe(&self, equipe: Uuid, au: NaiveDate) -> Result<EquipeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/equipes/{equipe}/clore"),
            Some(json!({ "au": au })),
        )
        .await
    }
}
