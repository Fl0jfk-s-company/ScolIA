//! Emploi du temps, lot T3 : grève, modifications groupées, salle fermée et rattrapage.

use chrono::NaiveDate;
use ent_types::edt_t3::{
    AjoutSeanceBody, CandidatGreveDto, ChiffresLotDto, CorrectionPasseBody, GreveEdtBody,
    LotEdtBody, ModifierSeanceBody, PlageRattrapageDto, PropositionSalleDto, ResultatCorrectionDto,
    ResultatLotDto, ResultatModifDto, ResultatSalleFermeeDto, SalleFermeeBody, SeanceDuJourDto,
    SeanceNonAssureeDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Un conflit bloquant répond 409 **avec** le résultat : l'écran doit pouvoir dire pourquoi.
fn sinon_refus(r: Result<ResultatModifDto, ApiError>) -> Result<ResultatModifDto, ApiError> {
    match r {
        Err(ApiError::Conflit(corps)) => {
            serde_json::from_str(&corps).map_err(|_| ApiError::Conflit(corps))
        }
        autre => autre,
    }
}

fn corps<T: serde::Serialize>(b: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(b).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn candidats_greve(
        &self,
        jour: NaiveDate,
        demi_journee: &str,
    ) -> Result<Vec<CandidatGreveDto>, ApiError> {
        let chemin = format!("/edt/greve/candidats?jour={jour}&demi_journee={demi_journee}");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn greve_edt(&self, b: &GreveEdtBody) -> Result<ResultatLotDto, ApiError> {
        self.appel(Methode::Post, "/edt/greve", Some(corps(b)?))
            .await
    }

    pub async fn apercu_lot_edt(&self, b: &LotEdtBody) -> Result<ChiffresLotDto, ApiError> {
        self.appel(Methode::Post, "/edt/lots/apercu", Some(corps(b)?))
            .await
    }

    pub async fn appliquer_lot_edt(&self, b: &LotEdtBody) -> Result<ResultatLotDto, ApiError> {
        self.appel(Methode::Post, "/edt/lots", Some(corps(b)?))
            .await
    }

    pub async fn lever_lot_edt(&self, lot: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Delete, &format!("/edt/lots/{lot}"), None)
            .await?;
        Ok(())
    }

    pub async fn propositions_salle_fermee(
        &self,
        salle: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<PropositionSalleDto>, ApiError> {
        let chemin = format!("/edt/salles/{salle}/fermeture/propositions?du={du}&au={au}");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn fermer_salle_edt(
        &self,
        salle: Uuid,
        b: &SalleFermeeBody,
    ) -> Result<ResultatSalleFermeeDto, ApiError> {
        let chemin = format!("/edt/salles/{salle}/fermeture");
        self.appel(Methode::Post, &chemin, Some(corps(b)?)).await
    }

    pub async fn seances_non_assurees(
        &self,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<SeanceNonAssureeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/edt/seances-non-assurees?du={du}&au={au}"),
            None,
        )
        .await
    }

    pub async fn plages_rattrapage(
        &self,
        seance: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<PlageRattrapageDto>, ApiError> {
        let chemin = format!("/edt/seances/{seance}/rattrapage?du={du}&au={au}");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn ajouter_seance_edt(
        &self,
        b: &AjoutSeanceBody,
    ) -> Result<ResultatModifDto, ApiError> {
        sinon_refus(
            self.appel(Methode::Post, "/edt/modifications", Some(corps(b)?))
                .await,
        )
    }

    /// Séances réelles d'un jour, d'une classe ou d'un professeur.
    pub async fn seances_du_jour(
        &self,
        jour: NaiveDate,
        classe_id: Option<Uuid>,
        prof_user_id: Option<Uuid>,
    ) -> Result<Vec<SeanceDuJourDto>, ApiError> {
        let mut chemin = format!("/edt/seances-du-jour?jour={jour}");
        if let Some(c) = classe_id {
            chemin.push_str(&format!("&classe_id={c}"));
        }
        if let Some(p) = prof_user_id {
            chemin.push_str(&format!("&prof_user_id={p}"));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /edt/modifications` : un refus pour conflit revient comme une erreur 409 du serveur.
    pub async fn modifier_seance(
        &self,
        b: &ModifierSeanceBody,
    ) -> Result<ResultatModifDto, ApiError> {
        sinon_refus(
            self.appel(Methode::Post, "/edt/modifications", Some(corps(b)?))
                .await,
        )
    }

    pub async fn lever_modification(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Delete, &format!("/edt/modifications/{id}"), None)
            .await?;
        Ok(())
    }

    pub async fn corriger_seance_passee(
        &self,
        b: &CorrectionPasseBody,
    ) -> Result<ResultatCorrectionDto, ApiError> {
        self.appel(Methode::Post, "/edt/corrections-passe", Some(corps(b)?))
            .await
    }
}
