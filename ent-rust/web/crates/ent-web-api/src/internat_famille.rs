//! Internat (socle 41, lot I3) côté famille : absences annoncées, sorties demandées, correspondants et tiers de l'enfant.
//! Routes d'`ent-api/src/internat_sorties.rs`. Le serveur ne répond que pour un enfant au lien actif et ne rend jamais le
//! motif d'un refus interne ni l'identité d'un titulaire qui s'oppose.

use ent_types::internat_sorties::{
    AbsenceAnnonceDto, AbsenceDto, CorrespondantDto, SortieDemandeDto, SortieDto, TiersDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /internat/eleves/{id}/absences`.
    pub async fn internat_absences_eleve(&self, eleve: Uuid) -> Result<Vec<AbsenceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/absences"),
            None,
        )
        .await
    }

    /// `POST /internat/absences` : annonce une absence d'internat.
    pub async fn internat_annoncer_absence(
        &self,
        saisie: &AbsenceAnnonceDto,
    ) -> Result<AbsenceDto, ApiError> {
        self.appel(Methode::Post, "/internat/absences", Some(corps(saisie)?))
            .await
    }

    /// `POST /internat/absences/{id}/annulation`.
    pub async fn internat_annuler_absence(&self, id: Uuid) -> Result<AbsenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{id}/annulation"),
            None,
        )
        .await
    }

    /// `GET /internat/eleves/{id}/sorties`.
    pub async fn internat_sorties_eleve(&self, eleve: Uuid) -> Result<Vec<SortieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/sorties"),
            None,
        )
        .await
    }

    /// `POST /internat/sorties` : demande une sortie.
    pub async fn internat_demander_sortie(
        &self,
        saisie: &SortieDemandeDto,
    ) -> Result<SortieDto, ApiError> {
        self.appel(Methode::Post, "/internat/sorties", Some(corps(saisie)?))
            .await
    }

    /// `POST /internat/sorties/{id}/annulation`.
    pub async fn internat_annuler_sortie(&self, id: Uuid) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{id}/annulation"),
            None,
        )
        .await
    }

    /// `GET /internat/eleves/{id}/correspondants`.
    pub async fn internat_correspondants_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<CorrespondantDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/correspondants"),
            None,
        )
        .await
    }

    /// `GET /internat/eleves/{id}/tiers`.
    pub async fn internat_tiers_eleve(&self, eleve: Uuid) -> Result<Vec<TiersDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/tiers"),
            None,
        )
        .await
    }
}
