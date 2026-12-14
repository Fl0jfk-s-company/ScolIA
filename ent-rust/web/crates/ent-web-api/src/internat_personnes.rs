//! Internat (socle 41, lot I3 et suites) : correspondants, tiers autorisés à récupérer, oppositions, accords de la famille
//! et accord hors ligne d'une sortie de groupe. Routes d'`ent-api/src/internat_sorties.rs` et `internat_vie.rs`.
//! Le serveur décide des droits, du statut « autorisé à récupérer » (socle 4) et de l'effet d'une opposition.

use ent_types::dossier::{ContactUrgenceDto, ResponsableDto};
use ent_types::internat_sorties::{
    AbsenceDto, AccordTitulaireDto, CorrespondantDto, CorrespondantSaisieDto,
    CorrespondantSuspensionDto, OppositionDto, SortieDto, TiersPoseDto, TiersRepriseDto,
    TrancheDto,
};
use ent_types::internat_vie::{
    AccordHorsLigneDto, ReponseGroupeDto, SortieGroupeDto, SortieGroupeFamilleDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /dossier/eleves/{id}/contacts` : contacts de l'élève ; ceux qui peuvent récupérer et sont validés
    /// alimentent le sélecteur de personnes.
    pub async fn contacts_recuperation(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<ContactUrgenceDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve}/contacts"),
            None,
        )
        .await
    }

    /// `GET /dossier/eleves/{id}/responsables` : les responsables de l'élève (titulaires de l'autorité parentale compris).
    pub async fn responsables_eleve(&self, eleve: Uuid) -> Result<Vec<ResponsableDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/eleves/{eleve}/responsables"),
            None,
        )
        .await
    }

    /// `POST /internat/correspondants`.
    pub async fn internat_designer_correspondant(
        &self,
        saisie: &CorrespondantSaisieDto,
    ) -> Result<CorrespondantDto, ApiError> {
        self.appel(
            Methode::Post,
            "/internat/correspondants",
            Some(corps(saisie)?),
        )
        .await
    }

    /// `POST /internat/correspondants/{id}/{suspension|reprise}`.
    pub async fn internat_geste_correspondant(
        &self,
        id: Uuid,
        geste: &str,
        motif: &CorrespondantSuspensionDto,
    ) -> Result<CorrespondantDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/correspondants/{id}/{geste}"),
            Some(corps(motif)?),
        )
        .await
    }

    /// `POST /internat/correspondants/{id}/fin`.
    pub async fn internat_terminer_correspondant(
        &self,
        id: Uuid,
        motif: &CorrespondantSuspensionDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/correspondants/{id}/fin"),
            Some(corps(motif)?),
        )
        .await
    }

    /// `POST /internat/tiers` : pose d'un tiers autorisé à récupérer (demande écrite d'un titulaire).
    pub async fn internat_poser_tiers(
        &self,
        saisie: &TiersPoseDto,
    ) -> Result<ent_types::internat_sorties::TiersDto, ApiError> {
        self.appel(Methode::Post, "/internat/tiers", Some(corps(saisie)?))
            .await
    }

    /// `POST /internat/tiers/{id}/revocation`.
    pub async fn internat_revoquer_tiers(
        &self,
        id: Uuid,
        motif: &CorrespondantSuspensionDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/tiers/{id}/revocation"),
            Some(corps(motif)?),
        )
        .await
    }

    /// `POST /internat/tiers/{id}/opposition` : un titulaire s'oppose (sans corps).
    pub async fn internat_opposer_tiers(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/tiers/{id}/opposition"),
            None,
        )
        .await
    }

    /// `POST /internat/tiers/{id}/arbitrage` : la direction tranche.
    pub async fn internat_trancher_tiers(&self, id: Uuid, t: &TrancheDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/tiers/{id}/arbitrage"),
            Some(corps(t)?),
        )
        .await
    }

    /// `POST /internat/tiers/{id}/reprise` : un autre titulaire reprend la demande.
    pub async fn internat_reprendre_tiers(
        &self,
        id: Uuid,
        r: &TiersRepriseDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/tiers/{id}/reprise"),
            Some(corps(r)?),
        )
        .await
    }

    /// `POST /internat/absences/{id}/opposition`.
    pub async fn internat_opposer_absence(
        &self,
        id: Uuid,
        o: &OppositionDto,
    ) -> Result<AbsenceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/absences/{id}/opposition"),
            Some(corps(o)?),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/opposition`.
    pub async fn internat_opposer_sortie(
        &self,
        id: Uuid,
        o: &OppositionDto,
    ) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{id}/opposition"),
            Some(corps(o)?),
        )
        .await
    }

    /// `POST /internat/sorties/{id}/reponse` : accord ou refus d'un titulaire.
    pub async fn internat_repondre_sortie(
        &self,
        id: Uuid,
        a: &AccordTitulaireDto,
    ) -> Result<SortieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties/{id}/reponse"),
            Some(corps(a)?),
        )
        .await
    }

    /// `POST /internat/sorties-groupe/{id}/eleves/{eleve}/accord-hors-ligne`.
    pub async fn internat_accord_hors_ligne(
        &self,
        id: Uuid,
        eleve: Uuid,
        a: &AccordHorsLigneDto,
    ) -> Result<SortieGroupeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties-groupe/{id}/eleves/{eleve}/accord-hors-ligne"),
            Some(corps(a)?),
        )
        .await
    }

    /// `GET /internat/eleves/{id}/sorties-groupe` : ce que la famille voit des sorties de groupe de son enfant.
    pub async fn internat_groupes_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<SortieGroupeFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/sorties-groupe"),
            None,
        )
        .await
    }

    /// `POST /internat/sorties-groupe/{id}/eleves/{eleve}/reponse` : accord ou refus d'un titulaire.
    pub async fn internat_repondre_groupe(
        &self,
        id: Uuid,
        eleve: Uuid,
        r: &ReponseGroupeDto,
    ) -> Result<SortieGroupeFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/sorties-groupe/{id}/eleves/{eleve}/reponse"),
            Some(corps(r)?),
        )
        .await
    }
}
