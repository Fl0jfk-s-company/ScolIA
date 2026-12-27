//! Administration des espaces, conservation et portfolio de l'élève (socle 32 ET9 à ET11).

use chrono::{DateTime, Utc};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Lien, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct VolumeType {
    pub type_espace: String,
    pub espaces: i64,
    pub octets: i64,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct EspaceAdministre {
    pub id: Uuid,
    pub libelle: String,
    pub type_espace: String,
    pub etat: String,
    pub octets: i64,
    pub quota_octets: i64,
    pub derniere_activite_le: DateTime<Utc>,
    pub contentieux: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct QuotaProfil {
    pub profil: String,
    pub gio: i64,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct LotEffacement {
    pub id: Uuid,
    pub propose_le: DateTime<Utc>,
    pub propose_par_moi: bool,
    pub etat: String,
    pub espaces: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct TableauEspaces {
    pub volumes: Vec<VolumeType>,
    pub gros: Vec<EspaceAdministre>,
    pub dormants: Vec<EspaceAdministre>,
    pub a_effacer: Vec<EspaceAdministre>,
    pub quotas: Vec<QuotaProfil>,
    pub mois_conservation: i32,
    pub lots: Vec<LotEffacement>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PortfolioElement {
    pub id: Uuid,
    pub element_id: Uuid,
    pub titre: String,
    pub matiere: Option<String>,
    pub reflexion: Option<String>,
    pub visibilite: String,
    pub ajoute_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct PropositionPortfolio {
    pub id: Uuid,
    pub nom: String,
    pub de_nom: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Portfolio {
    pub elements: Vec<PortfolioElement>,
    pub propositions: Vec<PropositionPortfolio>,
}

fn eleve_q(eleve: Option<Uuid>) -> String {
    eleve.map(|e| format!("?eleve={e}")).unwrap_or_default()
}

impl ApiClient {
    pub async fn espaces_tableau(&self) -> Result<TableauEspaces, ApiError> {
        self.appel(Methode::Get, "/espaces/administration", None)
            .await
    }

    pub async fn espaces_quota_profil(&self, profil: &str, gio: i64) -> Result<(), ApiError> {
        let corps = json!({ "profil": profil, "gio": gio });
        self.appel(
            Methode::Put,
            "/espaces/administration/quota-profil",
            Some(corps),
        )
        .await
    }

    pub async fn espaces_quota_ajuster(&self, espace: Uuid, gio: i64) -> Result<(), ApiError> {
        let chemin = format!("/espaces/{espace}/quota-ajuste");
        self.appel(Methode::Put, &chemin, Some(json!({ "gio": gio })))
            .await
    }

    pub async fn espaces_conservation(&self, mois: i32) -> Result<(), ApiError> {
        let corps = json!({ "mois": mois });
        self.appel(
            Methode::Put,
            "/espaces/administration/conservation",
            Some(corps),
        )
        .await
    }

    pub async fn espaces_contentieux_poser(
        &self,
        espace: Uuid,
        motif: &str,
    ) -> Result<(), ApiError> {
        let chemin = format!("/espaces/{espace}/contentieux");
        self.appel(Methode::Post, &chemin, Some(json!({ "motif": motif })))
            .await
    }

    pub async fn espaces_contentieux_lever(&self, id: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/espaces/administration/contentieux/{id}/lever");
        self.appel(Methode::Post, &chemin, None).await
    }

    pub async fn espaces_lot_proposer(&self, espaces: Vec<Uuid>) -> Result<Uuid, ApiError> {
        let corps = json!({ "espaces": espaces });
        self.appel(Methode::Post, "/espaces/administration/lots", Some(corps))
            .await
    }

    pub async fn espaces_lot_traiter(&self, lot: Uuid, valider: bool) -> Result<u64, ApiError> {
        let chemin = format!("/espaces/administration/lots/{lot}");
        self.appel(Methode::Post, &chemin, Some(json!({ "valider": valider })))
            .await
    }

    pub async fn espaces_sans_ouverture(
        &self,
        espace: Uuid,
        jours: i64,
    ) -> Result<Vec<String>, ApiError> {
        let chemin = format!("/espaces/{espace}/sans-ouverture?jours={jours}");
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn portfolio(&self, eleve: Option<Uuid>) -> Result<Portfolio, ApiError> {
        let chemin = format!("/portfolio{}", eleve_q(eleve));
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn portfolio_verser(
        &self,
        element: Uuid,
        titre: &str,
        visibilite: &str,
    ) -> Result<Uuid, ApiError> {
        let corps = json!({ "element_id": element, "titre": titre, "visibilite": visibilite });
        self.appel(Methode::Post, "/portfolio", Some(corps)).await
    }

    pub async fn portfolio_modifier(
        &self,
        id: Uuid,
        titre: &str,
        matiere: &str,
        reflexion: &str,
        visibilite: &str,
    ) -> Result<(), ApiError> {
        let corps = json!({ "titre": titre, "matiere": matiere, "reflexion": reflexion, "visibilite": visibilite });
        let chemin = format!("/portfolio/{id}");
        self.appel(Methode::Put, &chemin, Some(corps)).await
    }

    pub async fn portfolio_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        let chemin = format!("/portfolio/{id}");
        self.appel(Methode::Delete, &chemin, None).await
    }

    pub async fn portfolio_repondre(&self, id: Uuid, accepter: bool) -> Result<(), ApiError> {
        let chemin = format!("/portfolio/propositions/{id}");
        self.appel(
            Methode::Post,
            &chemin,
            Some(json!({ "accepter": accepter })),
        )
        .await
    }

    pub async fn portfolio_lien(&self, id: Uuid, eleve: Option<Uuid>) -> Result<Lien, ApiError> {
        let chemin = format!("/portfolio/{id}/lien{}", eleve_q(eleve));
        self.appel(Methode::Post, &chemin, None).await
    }
}
