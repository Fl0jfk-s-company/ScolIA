//! Internat (socle 41, lot I8) : gestes de rentrée, répartition proposée, reconductions, clôture d'année.
//! Routes d'`ent-api/src/internat_rentree.rs`. Le serveur décide des droits et refuse une reconduction ou une clôture
//! sans `confirmer: true` ; l'écran demande une confirmation avant chaque geste.

use ent_types::internat_rentree::{
    AcceptationChambreDto, AffectationRentreeDto, ClotureDto, ClotureSaisieDto, ReconductibleDto,
    ReconductionSaisieDto, RepartitionDemandeDto, RepartitionDto, SeparationDto,
    SeparationSaisieDto, VoeuDto, VoeuxFamilleDto, VoeuxSaisieDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/rentree/reconductions?annee_id=`.
    pub async fn internat_reconductibles(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<ReconductibleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/reconductions?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `POST /internat/rentree/reconductions` : reconduit un interne dans sa chambre (confirmation explicite).
    pub async fn internat_reconduire(
        &self,
        saisie: &ReconductionSaisieDto,
    ) -> Result<AffectationRentreeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/reconductions",
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/rentree/repartition` : propose une répartition (n'écrit rien).
    pub async fn internat_repartition(
        &self,
        demande: &RepartitionDemandeDto,
    ) -> Result<RepartitionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/repartition",
            Some(corps(demande)?),
        )
        .await
    }

    /// `POST /internat/rentree/repartition/chambres/{id}/accepter` : accepte la chambre proposée.
    pub async fn internat_accepter_chambre(
        &self,
        chambre_id: Uuid,
        saisie: &AcceptationChambreDto,
    ) -> Result<Vec<AffectationRentreeDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/rentree/repartition/chambres/{chambre_id}/accepter"),
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/rentree/cloture` : clôture l'année de l'internat (confirmation explicite).
    pub async fn internat_cloturer_annee(
        &self,
        saisie: &ClotureSaisieDto,
    ) -> Result<ClotureDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/cloture",
            Some(corps(saisie)?),
        )
        .await
    }

    /// `GET /internat/rentree/voeux?annee_id=` : vœux de cohabitation (responsable de l'internat).
    pub async fn internat_voeux(&self, annee_id: Uuid) -> Result<Vec<VoeuDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/voeux?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `GET /internat/rentree/separations?annee_id=`.
    pub async fn internat_separations(
        &self,
        annee_id: Uuid,
    ) -> Result<Vec<SeparationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/separations?annee_id={annee_id}"),
            None,
        )
        .await
    }

    /// `POST /internat/rentree/separations`.
    pub async fn internat_demander_separation(
        &self,
        saisie: &SeparationSaisieDto,
    ) -> Result<SeparationDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/rentree/separations",
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/rentree/separations/{id}/retirer`.
    pub async fn internat_retirer_separation(&self, id: Uuid) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/internat/rentree/separations/{id}/retirer"),
                None,
            )
            .await?;
        Ok(())
    }

    /// `GET /internat/rentree/voeux/famille?annee_id=&eleve_id=` : camarades de classe internes, choix actuels et années
    /// proposées ; sans `annee_id`, l'année courante.
    pub async fn internat_voeux_famille(
        &self,
        annee_id: Option<Uuid>,
        eleve_id: Uuid,
    ) -> Result<VoeuxFamilleDto, ApiError> {
        let annee = annee_id
            .map(|a| format!("annee_id={a}&"))
            .unwrap_or_default();
        self.appel(
            Methode::Get,
            &format!("/internat/rentree/voeux/famille?{annee}eleve_id={eleve_id}"),
            None,
        )
        .await
    }

    /// `PUT /internat/rentree/voeux/famille` : remplace les vœux de l'enfant (trois au plus).
    pub async fn internat_saisir_voeux_famille(
        &self,
        saisie: &VoeuxSaisieDto,
    ) -> Result<VoeuxFamilleDto, ApiError> {
        self.appel(
            Methode::Put,
            "/internat/rentree/voeux/famille",
            Some(corps(saisie)?),
        )
        .await
    }
}
