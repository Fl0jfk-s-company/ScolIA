//! Situations sanitaires et évictions (socle 34, lot S8) et statut vaccinal d'admission (lot S6) : routes
//! `/sante/crises…`, `/sante/evictions…`, `/sante/vaccination…`. Les noms ne sont servis qu'au cercle de soins.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CriseSanitaire {
    pub id: Uuid,
    pub nature: String,
    pub debut: NaiveDate,
    pub close_le: Option<chrono::DateTime<chrono::Utc>>,
    pub bilan_cas: Option<i32>,
    pub bilan_graves: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct CasCrise {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub debut: NaiveDate,
    pub niveau: String,
    pub cas_index: bool,
    pub gueri_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecompteCrise {
    pub cas: i64,
    pub legers: i64,
    pub moderes: i64,
    pub graves: i64,
    pub gueris: i64,
    pub evictions_ouvertes: i64,
    /// Cercle de soins seulement ; `None` pour la direction.
    pub liste: Option<Vec<CasCrise>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ContactArs {
    pub nom: String,
    pub prenom: String,
    pub lien: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ContactsArs {
    pub fenetre_jours: i32,
    pub contacts: Vec<ContactArs>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EleveARisque {
    pub nom: String,
    pub prenom: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Eviction {
    pub id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub cause: String,
    pub debut: NaiveDate,
    pub fin_prevue: Option<NaiveDate>,
    pub certificat_requis: bool,
    pub retour_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, Serialize)]
pub struct EvictionSaisie {
    pub eleve_id: Uuid,
    pub cause: String,
    pub debut: Option<NaiveDate>,
    pub fin_prevue: Option<NaiveDate>,
    pub certificat_requis: bool,
    pub crise_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct EcheanceVaccin {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub statut: String,
    pub echeance: Option<NaiveDate>,
    pub alerte: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct StatutVaccin {
    pub statut: String,
    pub echeance: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AdmissionVaccin {
    pub courant: Option<StatutVaccin>,
}

impl ApiClient {
    pub async fn sante_crises(&self) -> Result<Vec<CriseSanitaire>, ApiError> {
        self.appel(Methode::Get, "/sante/crises", None).await
    }

    pub async fn sante_crise_ouvrir(&self, nature: &str) -> Result<CriseSanitaire, ApiError> {
        self.appel(
            Methode::Post,
            "/sante/crises",
            Some(serde_json::json!({ "nature": nature })),
        )
        .await
    }

    pub async fn sante_crise_decompte(&self, id: Uuid) -> Result<DecompteCrise, ApiError> {
        self.appel(Methode::Get, &format!("/sante/crises/{id}/decompte"), None)
            .await
    }

    pub async fn sante_crise_cas(
        &self,
        id: Uuid,
        eleve: Uuid,
        niveau: &str,
        cas_index: bool,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/crises/{id}/cas"),
            Some(
                serde_json::json!({ "eleve_id": eleve, "niveau": niveau, "cas_index": cas_index }),
            ),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_crise_guerir(&self, id: Uuid, cas: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/crises/{id}/cas/{cas}/guerison"),
            Some(serde_json::json!({})),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_crise_contacts(
        &self,
        id: Uuid,
        cas: Uuid,
        reference: &str,
    ) -> Result<ContactsArs, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/sante/crises/{id}/cas/{cas}/contacts"),
            Some(serde_json::json!({ "reference": reference })),
        )
        .await
    }

    pub async fn sante_crise_a_risque(&self, id: Uuid) -> Result<Vec<EleveARisque>, ApiError> {
        self.appel(Methode::Get, &format!("/sante/crises/{id}/a-risque"), None)
            .await
    }

    pub async fn sante_crise_cloturer(&self, id: Uuid) -> Result<CriseSanitaire, ApiError> {
        self.appel(Methode::Post, &format!("/sante/crises/{id}/cloture"), None)
            .await
    }

    pub async fn sante_evictions(&self) -> Result<Vec<Eviction>, ApiError> {
        self.appel(Methode::Get, "/sante/evictions", None).await
    }

    pub async fn sante_eviction_enregistrer(&self, e: &EvictionSaisie) -> Result<(), ApiError> {
        let corps = serde_json::to_value(e).map_err(|x| ApiError::Decodage(x.to_string()))?;
        self.appel::<serde_json::Value>(Methode::Post, "/sante/evictions", Some(corps))
            .await
            .map(|_| ())
    }

    pub async fn sante_eviction_retour(
        &self,
        id: Uuid,
        certificat_depose: bool,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/evictions/{id}/retour"),
            Some(serde_json::json!({ "certificat_depose": certificat_depose })),
        )
        .await
        .map(|_| ())
    }

    pub async fn vaccination_echeances(&self) -> Result<Vec<EcheanceVaccin>, ApiError> {
        self.appel(Methode::Get, "/sante/vaccination/echeances", None)
            .await
    }

    pub async fn vaccination_eleve(&self, eleve: Uuid) -> Result<AdmissionVaccin, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/sante/vaccination/eleves/{eleve}"),
            None,
        )
        .await
    }

    pub async fn vaccination_enregistrer(
        &self,
        eleve: Uuid,
        statut: &str,
        echeance: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Put,
            &format!("/sante/vaccination/eleves/{eleve}"),
            Some(serde_json::json!({ "statut": statut, "echeance": echeance })),
        )
        .await
        .map(|_| ())
    }
}
