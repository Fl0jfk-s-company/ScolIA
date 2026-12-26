//! Socle 49 (paie), module temps et variables (RH3b, RH4a, RH4b, RH4c) : les routes `/paie/periodes*`, `/paie/variables*`,
//! `/paie/decisions`, `/paie/contestations*`, `/rh/heures*` d'`ent-api`, inchangées. Types d'`ent-types::paie_rh`.

use ent_types::paie_rh::{
    AnomaliePeriodeDto, ContestationDto, DecisionPaieDto, DecompteCongesBody, EmployeurDto,
    HeureDto, ImportVariablesDto, PeriodeDto, SalarieDto, VariableDto,
};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/employeurs` : les employeurs de l'établissement.
    pub async fn rh_employeurs(&self) -> Result<Vec<EmployeurDto>, ApiError> {
        self.appel(Methode::Get, "/rh/employeurs", None).await
    }

    /// `PUT /rh/employeurs/{id}/conges` : décompte des congés payés et fériés travaillés.
    pub async fn rh_regler_decompte_conges(
        &self,
        employeur: Uuid,
        corps: &DecompteCongesBody,
    ) -> Result<EmployeurDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/rh/employeurs/{employeur}/conges"),
            Some(serde_json::to_value(corps).unwrap_or_default()),
        )
        .await
    }

    /// `GET /rh/salaries` : les salariés de l'établissement (matricule, jamais de NIR ni d'IBAN en clair).
    pub async fn rh_salaries(&self) -> Result<Vec<SalarieDto>, ApiError> {
        self.appel(Methode::Get, "/rh/salaries", None).await
    }

    /// `GET /paie/periodes` : les périodes de paie, la plus récente d'abord.
    pub async fn paie_periodes(&self) -> Result<Vec<PeriodeDto>, ApiError> {
        self.appel(Methode::Get, "/paie/periodes", None).await
    }

    /// `POST /paie/periodes` : ouvre (ou retrouve) la période d'un mois pour un employeur.
    pub async fn paie_ouvrir_periode(
        &self,
        employeur_id: Uuid,
        mois: chrono::NaiveDate,
    ) -> Result<PeriodeDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/periodes",
            Some(json!({ "employeur_id": employeur_id, "mois": mois })),
        )
        .await
    }

    /// `POST /paie/periodes/{id}/collecte` : collecte absences, éléments de paie et heures validées (rejouable).
    pub async fn paie_collecter(&self, periode: Uuid) -> Result<ImportVariablesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/periodes/{periode}/collecte"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /paie/periodes/{id}/variables` : les variables de la période (gestionnaire).
    pub async fn paie_variables(&self, periode: Uuid) -> Result<Vec<VariableDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/periodes/{periode}/variables"),
            None,
        )
        .await
    }

    /// `POST /paie/periodes/{id}/variables` : variable posée à la main (retenue, acompte, avance, transport, ou prime
    /// adossée à une décision).
    pub async fn paie_poser_variable(
        &self,
        periode: Uuid,
        salarie_id: Uuid,
        rubrique: &str,
        montant_centimes: Option<i64>,
        decision_id: Option<Uuid>,
        motif: Option<&str>,
    ) -> Result<VariableDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/periodes/{periode}/variables"),
            Some(json!({
                "salarie_id": salarie_id,
                "rubrique": rubrique,
                "montant_centimes": montant_centimes,
                "decision_id": decision_id,
                "motif": motif,
            })),
        )
        .await
    }

    /// `POST /paie/periodes/{id}/validation-variables` : valide les brouillons ; rend le nombre validé.
    pub async fn paie_valider_variables(&self, periode: Uuid) -> Result<u32, ApiError> {
        let v: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/periodes/{periode}/validation-variables"),
                Some(json!({})),
            )
            .await?;
        Ok(v.get("validees")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0) as u32)
    }

    /// `POST /paie/variables/{id}/annulation` : annule une variable, avec un motif.
    pub async fn paie_annuler_variable(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/variables/{id}/annulation"),
                Some(json!({ "motif": motif })),
            )
            .await?;
        Ok(())
    }

    /// `POST /paie/decisions` : prime ou indemnité décidée par la direction.
    pub async fn paie_prendre_decision(
        &self,
        salarie_id: Uuid,
        nature: &str,
        montant_centimes: i64,
        motif: &str,
    ) -> Result<DecisionPaieDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/decisions",
            Some(json!({
                "salarie_id": salarie_id,
                "nature": nature,
                "montant_centimes": montant_centimes,
                "motif": motif,
            })),
        )
        .await
    }

    /// `GET /paie/mes-periodes` : les périodes où j'ai des variables.
    pub async fn paie_mes_periodes(&self) -> Result<Vec<PeriodeDto>, ApiError> {
        self.appel(Methode::Get, "/paie/mes-periodes", None).await
    }

    /// `GET /paie/periodes/{id}/mes-variables` : mes propres variables du mois.
    pub async fn paie_mes_variables(&self, periode: Uuid) -> Result<Vec<VariableDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/periodes/{periode}/mes-variables"),
            None,
        )
        .await
    }

    /// `POST /paie/variables/{id}/contestation` : je conteste une variable qui me concerne.
    pub async fn paie_contester(
        &self,
        variable: Uuid,
        motif: &str,
    ) -> Result<ContestationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/variables/{variable}/contestation"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /paie/periodes/{id}/contestations` : les contestations de la période (gestionnaire).
    pub async fn paie_contestations(
        &self,
        periode: Uuid,
    ) -> Result<Vec<ContestationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/periodes/{periode}/contestations"),
            None,
        )
        .await
    }

    /// `POST /paie/contestations/{id}/reponse` : la gestion répond.
    pub async fn paie_repondre_contestation(
        &self,
        id: Uuid,
        reponse: &str,
    ) -> Result<ContestationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/contestations/{id}/reponse"),
            Some(json!({ "reponse": reponse })),
        )
        .await
    }

    /// `GET /paie/periodes/{id}/controles` : anomalies de la période.
    pub async fn paie_controles(&self, periode: Uuid) -> Result<Vec<AnomaliePeriodeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/periodes/{periode}/controles"),
            None,
        )
        .await
    }

    /// `POST /paie/periodes/{id}/anomalies-motivees` : motive une anomalie avant l'arrêté.
    pub async fn paie_motiver_anomalie(
        &self,
        periode: Uuid,
        code: &str,
        salarie_id: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/paie/periodes/{periode}/anomalies-motivees"),
                Some(json!({ "code": code, "salarie_id": salarie_id, "motif": motif })),
            )
            .await?;
        Ok(())
    }

    /// `POST /paie/periodes/{id}/arret` : arrête la période (rejouable).
    pub async fn paie_arreter_periode(&self, periode: Uuid) -> Result<PeriodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/periodes/{periode}/arret"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /paie/periodes/{id}/reouverture` : rouvre une période arrêtée, avec un motif.
    pub async fn paie_rouvrir_periode(
        &self,
        periode: Uuid,
        motif: &str,
    ) -> Result<PeriodeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/periodes/{periode}/reouverture"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `GET /rh/salaries/{id}/heures?mois=` : heures complémentaires et supplémentaires du mois.
    pub async fn rh_heures(
        &self,
        salarie: Uuid,
        mois: chrono::NaiveDate,
    ) -> Result<Vec<HeureDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/heures?mois={mois}"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/heures` : déclare une heure à faire valider.
    pub async fn rh_demander_heure(
        &self,
        salarie: Uuid,
        le: chrono::NaiveDate,
        nature: &str,
        duree_centi: i32,
        attestee: bool,
    ) -> Result<HeureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/heures"),
            Some(json!({ "le": le, "nature": nature, "duree_centi": duree_centi, "attestee": attestee })),
        )
        .await
    }

    /// `POST /rh/heures/{id}/decision` : valide ou refuse (motif obligatoire pour un refus).
    pub async fn rh_decider_heure(
        &self,
        heure: Uuid,
        accepter: bool,
        motif: Option<&str>,
    ) -> Result<HeureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/heures/{heure}/decision"),
            Some(json!({ "accepter": accepter, "motif": motif })),
        )
        .await
    }

    /// `POST /rh/heures/{id}/annulation` : annule une heure déclarée.
    pub async fn rh_annuler_heure(&self, heure: Uuid) -> Result<HeureDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/heures/{heure}/annulation"),
            Some(json!({})),
        )
        .await
    }
}
