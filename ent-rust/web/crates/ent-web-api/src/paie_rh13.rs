//! Socle 49 (paie), RH13 : les routes IJSS, indemnité de congés payés et provision d'`ent-api`, inchangées.

use chrono::NaiveDate;
use ent_types::paie_rh13a::{ArretDto, IjssDto, MaintienDto, SimulerMaintienBody};
use ent_types::paie_rh13b::{IndemniteCongesDto, ProvisionCongesDto};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /rh/salaries/{id}/ijss` : les relevés d'IJSS d'un salarié.
    pub async fn paie_ijss(&self, salarie: Uuid) -> Result<Vec<IjssDto>, ApiError> {
        self.appel(Methode::Get, &format!("/rh/salaries/{salarie}/ijss"), None)
            .await
    }

    /// `POST /rh/salaries/{id}/ijss` : saisit un relevé d'IJSS.
    pub async fn paie_saisir_ijss(
        &self,
        salarie: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        montant_centimes: i64,
        subrogation: bool,
    ) -> Result<IjssDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/ijss"),
            Some(json!({ "du": du, "au": au, "montant_centimes": montant_centimes, "subrogation": subrogation })),
        )
        .await
    }

    /// `POST /rh/ijss/{id}/percue` : note la réception des IJSS d'un relevé subrogé.
    pub async fn paie_ijss_percue(&self, id: Uuid, le: NaiveDate) -> Result<IjssDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/ijss/{id}/percue"),
            Some(json!({ "le": le })),
        )
        .await
    }

    /// `POST /paie/maintien/simulation` : maintien légal d'un mois d'arrêt, sans effet.
    pub async fn paie_simuler_maintien(
        &self,
        corps: &SimulerMaintienBody,
    ) -> Result<MaintienDto, ApiError> {
        self.appel(
            Methode::Post,
            "/paie/maintien/simulation",
            Some(serde_json::to_value(corps).unwrap_or_default()),
        )
        .await
    }

    /// `GET /rh/salaries/{id}/indemnite-conges`.
    pub async fn paie_indemnites_conges(
        &self,
        salarie: Uuid,
    ) -> Result<Vec<IndemniteCongesDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/indemnite-conges"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/indemnite-conges` : calcule l'indemnité (maintien ou dixième, le plus favorable).
    pub async fn paie_calculer_indemnite_conges(
        &self,
        salarie: Uuid,
        annee_reference: i32,
        jours_pris_milli: i64,
    ) -> Result<IndemniteCongesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/indemnite-conges"),
            Some(
                json!({ "annee_reference": annee_reference, "jours_pris_milli": jours_pris_milli }),
            ),
        )
        .await
    }

    /// `GET /paie/employeurs/{id}/provision-conges`.
    pub async fn paie_provisions_conges(
        &self,
        employeur: Uuid,
    ) -> Result<Vec<ProvisionCongesDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/employeurs/{employeur}/provision-conges"),
            None,
        )
        .await
    }

    /// `POST /paie/employeurs/{id}/provision-conges` : calcule la provision (agrégée).
    pub async fn paie_calculer_provision_conges(
        &self,
        employeur: Uuid,
        au: NaiveDate,
        taux_charges_pm: i64,
    ) -> Result<ProvisionCongesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/employeurs/{employeur}/provision-conges"),
            Some(json!({ "au": au, "taux_charges_pm": taux_charges_pm })),
        )
        .await
    }

    /// `GET /rh/salaries/{id}/arrets` : les arrêts déclarés (dates et origine, aucune donnée médicale).
    pub async fn paie_arrets(&self, salarie: Uuid) -> Result<Vec<ArretDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/arrets"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/arrets` : déclare un arrêt, base du maintien légal au bulletin.
    pub async fn paie_declarer_arret(
        &self,
        salarie: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        professionnel: bool,
    ) -> Result<ArretDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/arrets"),
            Some(json!({ "du": du, "au": au, "professionnel": professionnel })),
        )
        .await
    }

    /// `POST /rh/arrets/{id}/annuler` : annule un arrêt déclaré par erreur.
    pub async fn paie_annuler_arret(&self, id: Uuid) -> Result<ArretDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/arrets/{id}/annuler"),
            Some(json!({})),
        )
        .await
    }
}

impl ApiClient {
    /// `GET /paie/calculs/{id}/journal` : le journal de paie d'un calcul validé.
    pub async fn paie_journal(
        &self,
        calcul: Uuid,
    ) -> Result<ent_types::paie_rh19b::JournalPaieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/calculs/{calcul}/journal"),
            None,
        )
        .await
    }

    /// `GET /paie/employeurs/{id}/taxe-salaires`.
    pub async fn paie_taxes_salaires(
        &self,
        employeur: Uuid,
    ) -> Result<Vec<ent_types::paie_rh19b::TaxeSalairesDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/employeurs/{employeur}/taxe-salaires"),
            None,
        )
        .await
    }

    /// `POST /paie/employeurs/{id}/taxe-salaires` : calcule la taxe sur les salaires d'une année (agrégée).
    pub async fn paie_calculer_taxe_salaires(
        &self,
        employeur: Uuid,
        annee: i32,
        coefficient_pm: i64,
    ) -> Result<ent_types::paie_rh19b::TaxeSalairesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/employeurs/{employeur}/taxe-salaires"),
            Some(json!({ "annee": annee, "coefficient_pm": coefficient_pm })),
        )
        .await
    }
}

impl ApiClient {
    /// `GET /rh/salaries/{id}/annualisations`.
    pub async fn paie_annualisations(
        &self,
        salarie: Uuid,
    ) -> Result<Vec<ent_types::paie_rh13e::AnnualisationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/salaries/{salarie}/annualisations"),
            None,
        )
        .await
    }

    /// `POST /rh/salaries/{id}/annualisations` : déclare une période d'annualisation (rémunération lissée).
    pub async fn paie_declarer_annualisation(
        &self,
        salarie: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<ent_types::paie_rh13e::AnnualisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/salaries/{salarie}/annualisations"),
            Some(json!({ "du": du, "au": au })),
        )
        .await
    }

    /// `POST /rh/annualisations/{id}/annuler`.
    pub async fn paie_annuler_annualisation(
        &self,
        id: Uuid,
    ) -> Result<ent_types::paie_rh13e::AnnualisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/annualisations/{id}/annuler"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /rh/annualisations/{id}/regularisation`.
    pub async fn paie_regularisations(
        &self,
        id: Uuid,
    ) -> Result<Vec<ent_types::paie_rh13e::RegularisationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/rh/annualisations/{id}/regularisation"),
            None,
        )
        .await
    }

    /// `POST /rh/annualisations/{id}/regularisation` : proposition de fin de période, rien n'est appliqué au bulletin.
    pub async fn paie_calculer_regularisation(
        &self,
        id: Uuid,
        heures_effectuees_centiemes: i64,
    ) -> Result<ent_types::paie_rh13e::RegularisationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/rh/annualisations/{id}/regularisation"),
            Some(json!({ "heures_effectuees_centiemes": heures_effectuees_centiemes })),
        )
        .await
    }
}

impl ApiClient {
    /// `GET /paie/schema-comptable` : le compte de chaque rôle du schéma de paie.
    pub async fn paie_schema_comptable(
        &self,
    ) -> Result<Vec<ent_types::paie_rh19c::CompteSchemaDto>, ApiError> {
        self.appel(Methode::Get, "/paie/schema-comptable", None)
            .await
    }

    /// `PUT /paie/schema-comptable/{role}` : choisit le compte d'un rôle.
    pub async fn paie_definir_compte(
        &self,
        role: &str,
        compte_numero: &str,
    ) -> Result<ent_types::paie_rh19c::CompteSchemaDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/paie/schema-comptable/{role}"),
            Some(json!({ "compte_numero": compte_numero })),
        )
        .await
    }

    /// `GET /paie/calculs/{id}/ecritures` : aperçu de l'écriture du journal de paie.
    pub async fn paie_ecriture_journal(
        &self,
        calcul: Uuid,
    ) -> Result<ent_types::paie_rh19c::EcriturePaieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/calculs/{calcul}/ecritures"),
            None,
        )
        .await
    }

    /// `POST /paie/calculs/{id}/ecritures` : crée l'écriture en brouillard dans la comptabilité (jamais validée).
    pub async fn paie_transmettre_journal(
        &self,
        calcul: Uuid,
    ) -> Result<ent_types::paie_rh19c::EcriturePaieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/calculs/{calcul}/ecritures"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /paie/provisions/{id}/ecritures`.
    pub async fn paie_ecriture_provision(
        &self,
        provision: Uuid,
    ) -> Result<ent_types::paie_rh19c::EcriturePaieDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/paie/provisions/{provision}/ecritures"),
            None,
        )
        .await
    }

    /// `POST /paie/provisions/{id}/ecritures`.
    pub async fn paie_transmettre_provision(
        &self,
        provision: Uuid,
    ) -> Result<ent_types::paie_rh19c::EcriturePaieDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/paie/provisions/{provision}/ecritures"),
            Some(json!({})),
        )
        .await
    }
}
