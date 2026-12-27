//! Emploi du temps, lot T3 : grève, modifications groupées, salle fermée et rattrapage.

use chrono::NaiveDate;
use ent_types::edt_t3::{
    AjoutSeanceBody, CandidatGreveDto, ChiffresLotDto, GreveEdtBody, LotEdtBody,
    PlageRattrapageDto, PropositionSalleDto, ResultatLotDto, ResultatModifDto,
    ResultatSalleFermeeDto, SalleFermeeBody, SeanceNonAssureeDto,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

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
        self.appel(Methode::Post, "/edt/modifications", Some(corps(b)?))
            .await
    }
}
