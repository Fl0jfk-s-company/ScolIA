//! Évaluations, lot V4 « absences, dispenses, aménagements, rattrapages » (socle 21) : routes `/eva/v4/*` d'`ent-api`,
//! types d'`ent-types::evaluations_v4`. Aucune de ces routes n'est servie à une famille ni à un élève ; les droits, les
//! délais, les échéances et les motifs exigés sont décidés par le serveur.

use ent_types::evaluations_v4::*;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une matière du catalogue de l'établissement (`GET /matieres`, champs utiles à l'écran).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct MatiereCatalogue {
    pub id: Uuid,
    pub libelle: String,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /matieres` : catalogue des matières (personnel).
    pub async fn matieres_catalogue(&self) -> Result<Vec<MatiereCatalogue>, ApiError> {
        self.appel(Methode::Get, "/matieres", None).await
    }

    /// `GET /eva/v4/evaluations/{id}/propositions`.
    pub async fn eva4_propositions(&self, evaluation: Uuid) -> Result<PropositionsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4/evaluations/{evaluation}/propositions"),
            None,
        )
        .await
    }

    /// `POST /eva/v4/propositions/appliquer` : le serveur recalcule les propositions.
    pub async fn eva4_appliquer(
        &self,
        b: &AppliquerPropositionsBody,
    ) -> Result<Vec<PropositionAppliqueeDto>, ApiError> {
        self.appel(Methode::Post, "/eva/v4/propositions/appliquer", corps(b)?)
            .await
    }

    /// `GET /eva/v4/evaluations/{id}/amenagements`.
    pub async fn eva4_amenagements(
        &self,
        evaluation: Uuid,
    ) -> Result<AmenagementsEvaluationDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4/evaluations/{evaluation}/amenagements"),
            None,
        )
        .await
    }

    /// `GET /eva/v4/evaluations/{id}/rattrapages`.
    pub async fn eva4_rattrapages(&self, evaluation: Uuid) -> Result<Vec<RattrapageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4/evaluations/{evaluation}/rattrapages"),
            None,
        )
        .await
    }

    /// `POST /eva/v4/rattrapages` : une séance (un ou plusieurs élèves).
    pub async fn eva4_planifier(
        &self,
        b: &PlanifierRattrapageBody,
    ) -> Result<Vec<RattrapageDto>, ApiError> {
        self.appel(Methode::Post, "/eva/v4/rattrapages", corps(b)?)
            .await
    }

    /// `POST /eva/v4/remplacements` : évaluation de remplacement (direction).
    pub async fn eva4_convoquer_remplacement(
        &self,
        b: &PlanifierRattrapageBody,
    ) -> Result<Vec<RattrapageDto>, ApiError> {
        self.appel(Methode::Post, "/eva/v4/remplacements", corps(b)?)
            .await
    }

    /// `PUT /eva/v4/rattrapages/{id}`.
    pub async fn eva4_deplacer(
        &self,
        id: Uuid,
        b: &DeplacerRattrapageBody,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/eva/v4/rattrapages/{id}"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4/rattrapages/{id}/resultat`.
    pub async fn eva4_noter(
        &self,
        id: Uuid,
        b: &NoterRattrapageBody,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4/rattrapages/{id}/resultat"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4/rattrapages/{id}/annuler`.
    pub async fn eva4_annuler(
        &self,
        id: Uuid,
        b: &AnnulerRattrapageBody,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4/rattrapages/{id}/annuler"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4/rattrapages/{id}/reconvoquer`.
    pub async fn eva4_reconvoquer(
        &self,
        id: Uuid,
        b: &ReconvoquerBody,
    ) -> Result<RattrapageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4/rattrapages/{id}/reconvoquer"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4/rattrapages/{id}/zero`.
    pub async fn eva4_zero(
        &self,
        id: Uuid,
        b: &AttribuerZeroBody,
    ) -> Result<ZeroAttribueDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4/rattrapages/{id}/zero"),
            corps(b)?,
        )
        .await
    }

    /// `POST /eva/v4/dispenses`.
    pub async fn eva4_declarer_dispense(
        &self,
        b: &DeclarerDispenseBody,
    ) -> Result<DispenseDto, ApiError> {
        self.appel(Methode::Post, "/eva/v4/dispenses", corps(b)?)
            .await
    }

    /// `GET /eva/v4/dispenses?eleve_id=`.
    pub async fn eva4_dispenses(&self, eleve: Uuid) -> Result<Vec<DispenseDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eva/v4/dispenses?eleve_id={eleve}"),
            None,
        )
        .await
    }

    /// `POST /eva/v4/dispenses/{id}/retirer` (204).
    pub async fn eva4_retirer_dispense(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eva/v4/dispenses/{id}/retirer"),
            None,
        )
        .await
    }

    /// `GET /eva/v4/absences-repetees?periode_id=&cours_id=`.
    pub async fn eva4_absences_repetees(
        &self,
        periode: Uuid,
        cours: Option<Uuid>,
    ) -> Result<Vec<AbsenceRepeteeDto>, ApiError> {
        let mut chemin = format!("/eva/v4/absences-repetees?periode_id={periode}");
        if let Some(c) = cours {
            chemin.push_str(&format!("&cours_id={c}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }
}
