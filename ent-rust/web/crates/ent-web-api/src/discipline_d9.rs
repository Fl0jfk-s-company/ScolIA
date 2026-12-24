//! Discipline (socle 13, lot D9) : harcèlement. Routes de `ent-api/src/discipline_d9.rs` ; types
//! d'`ent-types::discipline_d9`. Les droits (`discipline.harcelement.gerer`, désignation comme référent, profil de
//! direction pour une situation sensible, une transmission ou la non-information de la famille), l'anonymat du
//! signalant et les refus sont décidés par le serveur.

use ent_types::discipline_d9::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /discipline/signalements` : tout compte peut signaler.
    pub async fn discipline_signaler(
        &self,
        b: &SignalerBody,
    ) -> Result<AccuseSignalementDto, ApiError> {
        self.appel(Methode::Post, "/discipline/signalements", corps(b)?)
            .await
    }

    /// `GET /discipline/signalements/miens`.
    pub async fn discipline_mes_signalements(&self) -> Result<Vec<MonSignalementDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/signalements/miens", None)
            .await
    }

    /// `GET /discipline/signalements` (`?tous=true` : y compris ceux déjà traités).
    pub async fn discipline_signalements(
        &self,
        tous: bool,
    ) -> Result<Vec<SignalementDto>, ApiError> {
        let chemin = if tous {
            "/discipline/signalements?tous=true"
        } else {
            "/discipline/signalements"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `POST /discipline/signalements/{id}/non-fonde` (204).
    pub async fn discipline_signalement_non_fonde(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/signalements/{id}/non-fonde"),
            corps(&MotifBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `GET /discipline/situations` (`?closes=true` : y compris les situations closes).
    pub async fn discipline_situations(&self, closes: bool) -> Result<Vec<SituationDto>, ApiError> {
        let chemin = if closes {
            "/discipline/situations?closes=true"
        } else {
            "/discipline/situations"
        };
        self.appel(Methode::Get, chemin, None).await
    }

    /// `POST /discipline/situations`.
    pub async fn discipline_ouvrir_situation(
        &self,
        b: &OuvrirSituationBody,
    ) -> Result<SituationDetailDto, ApiError> {
        self.appel(Methode::Post, "/discipline/situations", corps(b)?)
            .await
    }

    /// `GET /discipline/situations/{id}`.
    pub async fn discipline_situation(&self, id: Uuid) -> Result<SituationDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/discipline/situations/{id}"), None)
            .await
    }

    /// `POST /discipline/situations/{id}/personnes`.
    pub async fn discipline_situation_designer(
        &self,
        id: Uuid,
        b: &PersonneBody,
    ) -> Result<IdDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/personnes"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/personnes/{id}/retrait` (204).
    pub async fn discipline_situation_retirer_personne(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/situations/personnes/{id}/retrait"),
            None,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/referents`.
    pub async fn discipline_situation_ajouter_referent(
        &self,
        id: Uuid,
        user: Uuid,
    ) -> Result<IdDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/referents"),
            corps(&ReferentBody { user_id: user })?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/referents/{uid}/retrait` (204).
    pub async fn discipline_situation_retirer_referent(
        &self,
        id: Uuid,
        user: Uuid,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/situations/{id}/referents/{user}/retrait"),
            None,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/etapes`.
    pub async fn discipline_situation_prevoir_etape(
        &self,
        id: Uuid,
        b: &PrevoirEtapeBody,
    ) -> Result<IdDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/etapes"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/etapes/faite`.
    pub async fn discipline_situation_faire_etape(
        &self,
        id: Uuid,
        b: &FaireEtapeBody,
    ) -> Result<SituationDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/etapes/faite"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/faits-etablis`.
    pub async fn discipline_situation_faits_etablis(
        &self,
        id: Uuid,
        b: &FaitsEtablisBody,
    ) -> Result<SituationDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/faits-etablis"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/suites`.
    pub async fn discipline_situation_lier_suite(
        &self,
        id: Uuid,
        b: &SuiteBody,
    ) -> Result<SituationDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/suites"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/transmissions` : ScolIA garde la trace, il n'envoie rien.
    pub async fn discipline_situation_transmettre(
        &self,
        id: Uuid,
        b: &TransmissionBody,
    ) -> Result<SituationDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/transmissions"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/famille-non-informee` (204).
    pub async fn discipline_situation_famille_non_informee(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/situations/{id}/famille-non-informee"),
            corps(&MotifBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/information-famille`.
    pub async fn discipline_situation_informer_famille(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<InformationFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/information-famille"),
            corps(&EleveBody { eleve_id: eleve })?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/cloture`.
    pub async fn discipline_situation_clore(
        &self,
        id: Uuid,
        b: &ClotureBody,
    ) -> Result<SituationDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/situations/{id}/cloture"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/situations/{id}/point-suivi` (204).
    pub async fn discipline_situation_point_suivi(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/situations/{id}/point-suivi"),
            None,
        )
        .await
    }

    /// `GET /discipline/situations/{id}/auteurs/{eleve}/autres`.
    pub async fn discipline_autres_situations_auteur(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<AutreSituationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/situations/{id}/auteurs/{eleve}/autres"),
            None,
        )
        .await
    }

    /// `POST /discipline/eloignements`.
    pub async fn discipline_eloigner(&self, b: &EloignerBody) -> Result<EloignementDto, ApiError> {
        self.appel(Methode::Post, "/discipline/eloignements", corps(b)?)
            .await
    }

    /// `POST /discipline/eloignements/{id}/levee` (204).
    pub async fn discipline_lever_eloignement(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/eloignements/{id}/levee"),
            corps(&MotifBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/consignes`.
    pub async fn discipline_consignes_eleve(&self, id: Uuid) -> Result<Vec<ConsigneDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{id}/consignes"),
            None,
        )
        .await
    }

    /// `POST /discipline/protections`.
    pub async fn discipline_proteger(&self, b: &ProtegerBody) -> Result<ProtectionDto, ApiError> {
        self.appel(Methode::Post, "/discipline/protections", corps(b)?)
            .await
    }

    /// `POST /discipline/protections/{id}/fin` (204).
    pub async fn discipline_terminer_protection(
        &self,
        id: Uuid,
        fin: chrono::NaiveDate,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/protections/{id}/fin"),
            corps(&FinProtectionBody { fin })?,
        )
        .await
    }

    /// `GET /discipline/famille/eleves/{id}/situations` : ce que la famille de l'élève cible a le droit de lire.
    pub async fn discipline_situations_famille(
        &self,
        id: Uuid,
    ) -> Result<Vec<SituationFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/famille/eleves/{id}/situations"),
            None,
        )
        .await
    }
}
