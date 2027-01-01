//! Discipline (socle 13, lot D8) : suivi éducatif, mesures éducatives et commission éducative. Routes de
//! `ent-api/src/discipline_d8.rs` ; types d'`ent-types::discipline_d8`. Les droits (`discipline.suivi.gerer`,
//! `discipline.commission.gerer`, appartenance à l'équipe d'un suivi), la confidentialité des entrées et les refus
//! sont décidés par le serveur.

use ent_types::discipline_d8::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    // ── Catalogue des mesures ──

    /// `GET /discipline/mesures/types`.
    pub async fn discipline_mesure_types(&self) -> Result<Vec<MesureTypeDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/mesures/types", None)
            .await
    }

    /// `POST /discipline/mesures/types`.
    pub async fn discipline_creer_mesure_type(
        &self,
        b: &MesureTypeBody,
    ) -> Result<MesureTypeDto, ApiError> {
        self.appel(Methode::Post, "/discipline/mesures/types", corps(b)?)
            .await
    }

    /// `POST /discipline/mesures/types/{id}/actif`.
    pub async fn discipline_activer_mesure_type(
        &self,
        id: Uuid,
        actif: bool,
    ) -> Result<MesureTypeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/mesures/types/{id}/actif"),
            corps(&ActifBody { actif })?,
        )
        .await
    }

    // ── Suivi éducatif ──

    /// `GET /discipline/suivis` (avec `?eleve_id=` pour un seul élève).
    pub async fn discipline_suivis(&self, eleve: Option<Uuid>) -> Result<Vec<SuiviDto>, ApiError> {
        let chemin = match eleve {
            Some(e) => format!("/discipline/suivis?eleve_id={e}"),
            None => "/discipline/suivis".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /discipline/suivis`.
    pub async fn discipline_ouvrir_suivi(
        &self,
        b: &OuvrirSuiviBody,
    ) -> Result<SuiviDetailDto, ApiError> {
        self.appel(Methode::Post, "/discipline/suivis", corps(b)?)
            .await
    }

    /// `GET /discipline/suivis/{id}` : `motif_lecture` seulement pour la lecture tracée d'un texte confidentiel.
    pub async fn discipline_suivi(
        &self,
        id: Uuid,
        motif_lecture: Option<&str>,
    ) -> Result<SuiviDetailDto, ApiError> {
        let chemin = match motif_lecture {
            Some(m) => format!("/discipline/suivis/{id}?motif_lecture={m}"),
            None => format!("/discipline/suivis/{id}"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /discipline/suivis/{id}/membres`.
    pub async fn discipline_suivi_ajouter_membre(
        &self,
        id: Uuid,
        user: Uuid,
    ) -> Result<Vec<MembreSuiviDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/suivis/{id}/membres"),
            corps(&MembreBody { user_id: user })?,
        )
        .await
    }

    /// `POST /discipline/suivis/{id}/membres/{uid}/retrait`.
    pub async fn discipline_suivi_retirer_membre(
        &self,
        id: Uuid,
        user: Uuid,
    ) -> Result<Vec<MembreSuiviDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/suivis/{id}/membres/{user}/retrait"),
            None,
        )
        .await
    }

    /// `POST /discipline/suivis/{id}/entrees`.
    pub async fn discipline_suivi_ajouter_entree(
        &self,
        id: Uuid,
        b: &EntreeBody,
    ) -> Result<EntreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/suivis/{id}/entrees"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/suivis/entrees/{id}/retrait` (204).
    pub async fn discipline_suivi_retirer_entree(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/suivis/entrees/{id}/retrait"),
            corps(&MotifBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `POST /discipline/suivis/entrees/{id}/signature`.
    pub async fn discipline_suivi_signer(
        &self,
        id: Uuid,
        b: &SignatureBody,
    ) -> Result<EntreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/suivis/entrees/{id}/signature"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/suivis/{id}/entretien` : inscrit un entretien à l'agenda (DIS-234).
    pub async fn discipline_planifier_entretien(
        &self,
        id: Uuid,
        jour: chrono::NaiveDate,
        debut: chrono::NaiveTime,
        fin: chrono::NaiveTime,
        lieu: Option<&str>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/discipline/suivis/{id}/entretien"),
                Some(serde_json::json!({ "jour": jour, "debut": debut, "fin": fin, "lieu": lieu })),
            )
            .await?;
        Ok(())
    }

    /// `POST /discipline/suivis/{id}/cloture`.
    pub async fn discipline_clore_suivi(
        &self,
        id: Uuid,
        bilan: &str,
    ) -> Result<SuiviDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/suivis/{id}/cloture"),
            corps(&BilanBody {
                bilan: bilan.to_string(),
            })?,
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/suivi-pastille`.
    pub async fn discipline_suivi_pastille(
        &self,
        eleve: Uuid,
    ) -> Result<PastilleSuiviDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{eleve}/suivi-pastille"),
            None,
        )
        .await
    }

    /// `GET /discipline/famille/eleves/{id}/suivis` : ce que la famille a le droit de lire.
    pub async fn discipline_suivis_famille(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<SuiviFamilleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/famille/eleves/{eleve}/suivis"),
            None,
        )
        .await
    }

    // ── Mesures éducatives ──

    /// `POST /discipline/mesures`.
    pub async fn discipline_prevoir_mesure(&self, b: &MesureBody) -> Result<MesureDto, ApiError> {
        self.appel(Methode::Post, "/discipline/mesures", corps(b)?)
            .await
    }

    /// `POST /discipline/mesures/{id}/geste`.
    pub async fn discipline_geste_mesure(
        &self,
        id: Uuid,
        b: &GesteMesureBody,
    ) -> Result<MesureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/mesures/{id}/geste"),
            corps(b)?,
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/mesures`.
    pub async fn discipline_mesures_eleve(&self, eleve: Uuid) -> Result<Vec<MesureDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{eleve}/mesures"),
            None,
        )
        .await
    }

    /// `GET /discipline/educatif/echeances`.
    pub async fn discipline_echeances_educatives(
        &self,
    ) -> Result<EcheancesEducativesDto, ApiError> {
        self.appel(Methode::Get, "/discipline/educatif/echeances", None)
            .await
    }

    // ── Commission éducative ──

    /// `GET /discipline/commission/membres`.
    pub async fn discipline_membres_commission(
        &self,
    ) -> Result<Vec<MembreCommissionDto>, ApiError> {
        self.appel(Methode::Get, "/discipline/commission/membres", None)
            .await
    }

    /// `POST /discipline/commission/membres`.
    pub async fn discipline_ajouter_membre_commission(
        &self,
        b: &MembreCommissionBody,
    ) -> Result<MembreCommissionDto, ApiError> {
        self.appel(Methode::Post, "/discipline/commission/membres", corps(b)?)
            .await
    }

    /// `POST /discipline/commission/membres/{id}/fin` (204).
    pub async fn discipline_terminer_membre_commission(
        &self,
        id: Uuid,
        b: &FinMembreBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/discipline/commission/membres/{id}/fin"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/commission/cas`.
    pub async fn discipline_proposer_cas(&self, b: &CasBody) -> Result<CasDto, ApiError> {
        self.appel(Methode::Post, "/discipline/commission/cas", corps(b)?)
            .await
    }

    /// `POST /discipline/commission/cas/{id}/saisine`.
    pub async fn discipline_saisir_cas(
        &self,
        id: Uuid,
        b: &SaisineBody,
    ) -> Result<CasDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/cas/{id}/saisine"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/commission/cas/{id}/retrait`.
    pub async fn discipline_retirer_cas(&self, id: Uuid, motif: &str) -> Result<CasDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/cas/{id}/retrait"),
            corps(&MotifBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `POST /discipline/commission/cas/{id}/desinscription`.
    pub async fn discipline_desinscrire_cas(&self, id: Uuid) -> Result<CasDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/cas/{id}/desinscription"),
            None,
        )
        .await
    }

    /// `POST /discipline/commission/cas/{id}/examen`.
    pub async fn discipline_examiner_cas(
        &self,
        id: Uuid,
        b: &ExamenBody,
    ) -> Result<CasExamineDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/cas/{id}/examen"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/commission/seances`.
    pub async fn discipline_planifier_commission(
        &self,
        b: &SeanceCommissionBody,
    ) -> Result<SeanceCommissionDto, ApiError> {
        self.appel(Methode::Post, "/discipline/commission/seances", corps(b)?)
            .await
    }

    /// `GET /discipline/commission/seances/{id}`.
    pub async fn discipline_seance_commission(
        &self,
        id: Uuid,
    ) -> Result<SeanceCommissionDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/commission/seances/{id}"),
            None,
        )
        .await
    }

    /// `POST /discipline/commission/seances/{id}/cas`.
    pub async fn discipline_inscrire_cas(
        &self,
        seance: Uuid,
        b: &InscriptionBody,
    ) -> Result<InscriptionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/seances/{seance}/cas"),
            corps(b)?,
        )
        .await
    }

    /// `POST /discipline/commission/seances/{id}/cloture`.
    pub async fn discipline_clore_commission(
        &self,
        id: Uuid,
    ) -> Result<SeanceCommissionDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/seances/{id}/cloture"),
            None,
        )
        .await
    }

    /// `POST /discipline/commission/seances/{id}/annulation`.
    pub async fn discipline_annuler_commission(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<SeanceCommissionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/commission/seances/{id}/annulation"),
            corps(&MotifBody {
                motif: motif.to_string(),
            })?,
        )
        .await
    }

    /// `GET /discipline/eleves/{id}/commission`.
    pub async fn discipline_cas_eleve(&self, eleve: Uuid) -> Result<Vec<CasDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/eleves/{eleve}/commission"),
            None,
        )
        .await
    }
}
