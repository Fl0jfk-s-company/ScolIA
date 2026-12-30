//! Offres et places, fermetures du secrétariat, prolongations, blocages, annulation d'une
//! validation et droits ouverts par type de lien (socle 3). Le serveur décide de tout.

use ent_types::inscriptions::*;
use ent_types::inscriptions_effectifs::{EffectifsDemande, EffectifsDto};
use ent_types::inscriptions_justification::JustificationDto;
use ent_types::inscriptions_recours::{RecoursBody, RecoursDto, ReponseRecoursBody};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn offres_campagne(
        &self,
        campagne: Uuid,
    ) -> Result<Vec<OffreOccupationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/campagnes/{campagne}/offres"),
            None,
        )
        .await
    }

    pub async fn creer_offre(
        &self,
        campagne: Uuid,
        b: &OffreBody,
    ) -> Result<OffreOccupationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{campagne}/offres"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn modifier_offre(
        &self,
        offre: Uuid,
        b: &OffreBody,
    ) -> Result<OffreOccupationDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/inscriptions/offres/{offre}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn archiver_offre(&self, offre: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/inscriptions/offres/{offre}"),
            None,
        )
        .await
    }

    pub async fn prolonger_echeance(
        &self,
        campagne: Uuid,
        b: &ProlongationBody,
    ) -> Result<ProlongationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{campagne}/prolonger"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn fermetures_secretariat(&self) -> Result<Vec<FermetureDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/fermetures", None)
            .await
    }

    pub async fn declarer_fermeture_secretariat(
        &self,
        b: &FermetureBody,
    ) -> Result<FermetureDto, ApiError> {
        self.appel(Methode::Post, "/inscriptions/fermetures", Some(corps(b)?))
            .await
    }

    pub async fn annuler_fermeture_secretariat(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/inscriptions/fermetures/{id}"),
            None,
        )
        .await
    }

    pub async fn bloquer_dossier(&self, id: Uuid, b: &BlocageBody) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/blocage"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn annuler_validation_dossier(
        &self,
        id: Uuid,
        b: &AnnulationValidationBody,
    ) -> Result<AnnulationValidationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/annuler-validation"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn parametres_liens_inscription(&self) -> Result<Vec<ParametreLienDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/parametres/liens", None)
            .await
    }

    pub async fn definir_parametre_lien(&self, b: &ParametreLienDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/inscriptions/parametres/liens",
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /inscriptions/effectifs` : prévisions de la rentrée (taux en %).
    pub async fn effectifs_previsionnels(
        &self,
        d: &EffectifsDemande,
    ) -> Result<EffectifsDto, ApiError> {
        let mut url = format!("/inscriptions/effectifs?annee_cible={}", d.annee_cible);
        if let Some(t) = d.taux_reinscription {
            url.push_str(&format!("&taux_reinscription={t}"));
        }
        if let Some(t) = d.taux_desistement {
            url.push_str(&format!("&taux_desistement={t}"));
        }
        self.appel(Methode::Get, &url, None).await
    }

    /// `POST /inscriptions/effectifs/instantanes`.
    pub async fn prendre_instantane_effectifs(
        &self,
        d: &EffectifsDemande,
    ) -> Result<EffectifsDto, ApiError> {
        self.appel(
            Methode::Post,
            "/inscriptions/effectifs/instantanes",
            Some(corps(d)?),
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/transition`.
    pub async fn transition_dossier(
        &self,
        id: Uuid,
        b: &TransitionBody,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/transition"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/recours`.
    pub async fn recours_dossier(&self, id: Uuid) -> Result<Vec<RecoursDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{id}/recours"),
            None,
        )
        .await
    }

    /// `POST /inscriptions/dossiers/{id}/recours`.
    pub async fn enregistrer_recours(
        &self,
        id: Uuid,
        b: &RecoursBody,
    ) -> Result<Vec<RecoursDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/recours"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /inscriptions/recours/{id}/reponse`.
    pub async fn repondre_recours(
        &self,
        id: Uuid,
        b: &ReponseRecoursBody,
    ) -> Result<Vec<RecoursDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/recours/{id}/reponse"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /inscriptions/dossiers/{id}/justification` (produit et journalisé par le serveur).
    pub async fn justification_dossier(&self, id: Uuid) -> Result<JustificationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{id}/justification"),
            None,
        )
        .await
    }

    /// `POST /departs` : prépare (rejouable) la fiche de départ d'un élève.
    pub async fn saisir_depart(&self, b: &DepartSaisieBody) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Post, "/departs", Some(corps(b)?))
            .await?;
        Ok(())
    }
}
