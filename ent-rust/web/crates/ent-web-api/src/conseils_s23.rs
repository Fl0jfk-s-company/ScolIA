//! Routes `/conseils/*` (`ent-api/src/conseils_s23.rs`) : conseils de classe du socle 23. Le serveur juge les droits.

use ent_types::conseils::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn conseils_accueil(&self) -> Result<AccueilConseilsDto, ApiError> {
        self.appel(Methode::Get, "/conseils", None).await
    }

    pub async fn conseil_fiche(&self, id: Uuid) -> Result<FicheConseilDto, ApiError> {
        self.appel(Methode::Get, &format!("/conseils/{id}"), None)
            .await
    }

    pub async fn conseil_planifier(&self, b: &PlanifierBody) -> Result<ConseilDto, ApiError> {
        self.appel(Methode::Post, "/conseils", corps(b)?).await
    }

    /// BUL-114 : reprend la série d'une année passée.
    pub async fn conseil_serie_copier(
        &self,
        b: &CopieSerieDto,
    ) -> Result<CopieSerieResultatDto, ApiError> {
        self.appel(Methode::Post, "/conseils/series/copie", corps(b)?)
            .await
    }

    pub async fn conseil_serie_suite(&self, b: &SerieLocaleBody) -> Result<SerieDto, ApiError> {
        self.appel(Methode::Post, "/conseils/series/suite", corps(b)?)
            .await
    }

    pub async fn conseil_classe_convoquer(&self, id: Uuid) -> Result<ConvocationDto, ApiError> {
        self.appel(Methode::Post, &format!("/conseils/{id}/convocation"), None)
            .await
    }

    pub async fn conseil_alertes(&self) -> Result<ReglageAlertesDto, ApiError> {
        self.appel(Methode::Get, "/conseils/alertes", None).await
    }

    pub async fn conseil_regler_alertes(
        &self,
        r: &ReglageAlertesDto,
    ) -> Result<ReglageAlertesDto, ApiError> {
        self.appel(Methode::Put, "/conseils/alertes", corps(r)?)
            .await
    }

    pub async fn conseil_dossier(
        &self,
        id: Uuid,
        eleve: Uuid,
    ) -> Result<DossierEleveDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/conseils/{id}/eleves/{eleve}/dossier"),
            None,
        )
        .await
    }

    pub async fn conseil_mention_creer(
        &self,
        b: &MentionTypeSaisieDto,
    ) -> Result<MentionTypeDto, ApiError> {
        self.appel(Methode::Post, "/conseils/mentions", corps(b)?)
            .await
    }

    pub async fn conseil_mention_archiver(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/mentions/{id}/archiver"),
            None,
        )
        .await
    }

    pub async fn conseil_reporter(
        &self,
        id: Uuid,
        b: &ReporterBody,
    ) -> Result<ConseilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/reporter"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_annuler(&self, id: Uuid, motif: &str) -> Result<ConseilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/annuler"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    pub async fn conseil_secretaire(
        &self,
        id: Uuid,
        user: Option<Uuid>,
    ) -> Result<ConseilDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/secretaire"),
            Some(json!({ "secretaire_user_id": user })),
        )
        .await
    }

    pub async fn conseil_deleguer(&self, id: Uuid, b: &DelegationBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/delegation"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_ajouter_participant(
        &self,
        id: Uuid,
        b: &ParticipantSaisieDto,
    ) -> Result<Vec<ParticipantDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/participants"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_recalculer(&self, id: Uuid) -> Result<Vec<ParticipantDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/participants/recalculer"),
            None,
        )
        .await
    }

    pub async fn conseil_etat_preparation(&self, id: Uuid) -> Result<EtatPreparationDto, ApiError> {
        self.appel(Methode::Get, &format!("/conseils/{id}/preparation"), None)
            .await
    }

    pub async fn conseil_ouvrir_preparation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/preparation/ouvrir"),
            None,
        )
        .await
    }

    pub async fn conseil_avis(&self, id: Uuid) -> Result<Vec<AvisDto>, ApiError> {
        self.appel(Methode::Get, &format!("/conseils/{id}/avis"), None)
            .await
    }

    pub async fn conseil_deposer_avis(
        &self,
        id: Uuid,
        b: &AvisSaisieDto,
    ) -> Result<AvisDto, ApiError> {
        self.appel(Methode::Post, &format!("/conseils/{id}/avis"), corps(b)?)
            .await
    }

    pub async fn conseil_retirer_avis(
        &self,
        id: Uuid,
        eleve: Uuid,
        nature: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/avis/retirer"),
            Some(json!({ "eleve_id": eleve, "nature": nature })),
        )
        .await
    }

    pub async fn conseil_a_discuter(&self, id: Uuid) -> Result<Vec<EleveADiscuterDto>, ApiError> {
        self.appel(Methode::Get, &format!("/conseils/{id}/marquages"), None)
            .await
    }

    pub async fn conseil_marquer(&self, id: Uuid, b: &MarquageSaisieDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/marquages"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_demarquer(&self, id: Uuid, b: &MarquageSaisieDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/marquages/retirer"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_ouvrir_seance(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/seance/ouvrir"),
            None,
        )
        .await
    }

    pub async fn conseil_emarger(&self, id: Uuid, b: &EmargementDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/seance/emargement"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_rouvrir(&self, id: Uuid, b: &ReouvertureDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/seance/rouvrir"),
            Some(serde_json::to_value(b).unwrap_or_default()),
        )
        .await
    }

    pub async fn conseil_refermer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/seance/refermer"),
            None,
        )
        .await
    }

    pub async fn conseil_cloturer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/seance/cloturer"),
            None,
        )
        .await
    }

    pub async fn conseil_examens(&self, id: Uuid) -> Result<Vec<ExamenDto>, ApiError> {
        self.appel(Methode::Get, &format!("/conseils/{id}/examens"), None)
            .await
    }

    pub async fn conseil_arreter(
        &self,
        id: Uuid,
        b: &ArretExamenDto,
    ) -> Result<ExamenDto, ApiError> {
        self.appel(Methode::Post, &format!("/conseils/{id}/examens"), corps(b)?)
            .await
    }

    pub async fn conseil_arreter_en_lot(
        &self,
        id: Uuid,
        b: &ArretEnLotDto,
    ) -> Result<usize, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/examens/en-lot"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_delegues_sortis(
        &self,
        id: Uuid,
        b: &DeleguesSortisDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/delegues-sortis"),
            corps(b)?,
        )
        .await
    }

    pub async fn conseil_pv(&self, id: Uuid) -> Result<PvApercuDto, ApiError> {
        self.appel(Methode::Get, &format!("/conseils/{id}/pv"), None)
            .await
    }

    pub async fn conseil_noter_pv(&self, id: Uuid, b: &PvSaisieDto) -> Result<PvDto, ApiError> {
        self.appel(Methode::Post, &format!("/conseils/{id}/pv"), corps(b)?)
            .await
    }

    pub async fn conseil_valider_pv(&self, id: Uuid, version: i32) -> Result<PvDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/pv/valider"),
            Some(json!({ "version": version })),
        )
        .await
    }

    /// Le procès-verbal validé, en PDF.
    pub async fn conseil_pv_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/conseils/{id}/pv/document")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn conseil_synthese(&self, id: Uuid) -> Result<SyntheseDelegueDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/conseils/{id}/synthese-delegues"),
            None,
        )
        .await
    }

    pub async fn conseil_noter_synthese(
        &self,
        id: Uuid,
        texte: &str,
    ) -> Result<SyntheseDelegueDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/synthese-delegues"),
            Some(json!({ "texte": texte })),
        )
        .await
    }

    /// `POST /conseils/{id}/clore`.
    pub async fn conseil_clore(&self, id: Uuid) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Post, &format!("/conseils/{id}/clore"), None)
            .await
    }

    pub async fn conseil_valider_synthese(
        &self,
        id: Uuid,
        modifie_le: chrono::DateTime<chrono::Utc>,
    ) -> Result<SyntheseDelegueDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/conseils/{id}/synthese-delegues/valider"),
            Some(json!({ "modifie_le": modifie_le })),
        )
        .await
    }
}
