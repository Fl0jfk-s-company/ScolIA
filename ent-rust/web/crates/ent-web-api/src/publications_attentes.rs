//! Socle 17, lot AN4 : campagnes à attentes (routes `/publications/*/attentes`). Le droit, la portée et l'état de
//! chaque élève sont jugés par le serveur ; aucun contenu de réponse ni montant ne circule.

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct AttenteDto {
    #[serde(default)]
    pub id: Uuid,
    pub type_attente: String,
    pub libelle: String,
    pub echeance: NaiveDate,
    #[serde(default)]
    pub relances_auto: bool,
    #[serde(default)]
    pub formulaire_id: Option<Uuid>,
    #[serde(default)]
    pub type_piece: Option<String>,
    #[serde(default)]
    pub rencontre_id: Option<Uuid>,
    #[serde(default)]
    pub facture_libelle: Option<String>,
    #[serde(default)]
    pub close: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChoixDto {
    pub id: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChoixAttentesDto {
    pub formulaires: Vec<ChoixDto>,
    pub types_piece: Vec<ChoixDto>,
    pub rencontres: Vec<ChoixDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LigneAttenteDto {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub synthese: String,
    pub etats: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClasseAttenteDto {
    pub classe: String,
    pub a_jour: i64,
    pub en_partie: i64,
    pub rien: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SuiviAttentesDto {
    pub attentes: Vec<AttenteDto>,
    pub classes: Vec<ClasseAttenteDto>,
    pub lignes: Vec<LigneAttenteDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CouponAttenteDto {
    pub libelle: String,
    pub echeance: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CouponDto {
    pub code: String,
    pub nom: String,
    pub prenom: String,
    #[serde(default)]
    pub classe: Option<String>,
    pub titre: String,
    pub attentes: Vec<CouponAttenteDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MonAttenteDto {
    pub titre: String,
    pub libelle: String,
    pub echeance: NaiveDate,
    pub eleve_prenom: String,
    pub etat: String,
    pub lien: String,
}

/// Tableur « à jour / pas à jour » (téléchargé par le navigateur avec le cookie de session).
pub fn lien_export_attentes(id: Uuid) -> String {
    format!(
        "{}/publications/{id}/attentes/export.csv",
        crate::PREFIXE_RELAIS
    )
}

impl ApiClient {
    pub async fn attentes_publication(&self, id: Uuid) -> Result<Vec<AttenteDto>, ApiError> {
        self.appel(Methode::Get, &format!("/publications/{id}/attentes"), None)
            .await
    }

    pub async fn choix_attentes(&self) -> Result<ChoixAttentesDto, ApiError> {
        self.appel(Methode::Get, "/publications/attentes-choix", None)
            .await
    }

    pub async fn definir_attentes(
        &self,
        id: Uuid,
        attentes: &[AttenteDto],
    ) -> Result<Vec<AttenteDto>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/publications/{id}/attentes"),
            Some(json!({ "attentes": attentes })),
        )
        .await
    }

    pub async fn suivi_attentes(&self, id: Uuid) -> Result<SuiviAttentesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/publications/{id}/attentes/suivi"),
            None,
        )
        .await
    }

    pub async fn coupons_attentes(&self, id: Uuid) -> Result<Vec<CouponDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/publications/{id}/attentes/coupons"),
            None,
        )
        .await
    }

    pub async fn saisir_coupon(
        &self,
        id: Uuid,
        attente: Uuid,
        eleve: Uuid,
    ) -> Result<bool, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/attentes/{attente}/papier"),
            Some(json!({ "eleve_id": eleve })),
        )
        .await
    }

    pub async fn prolonger_attente(
        &self,
        id: Uuid,
        attente: Uuid,
        echeance: NaiveDate,
    ) -> Result<Vec<AttenteDto>, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/publications/{id}/attentes/{attente}/prolonger"),
            Some(json!({ "echeance": echeance })),
        )
        .await
    }

    pub async fn cloturer_attente(
        &self,
        id: Uuid,
        attente: Uuid,
    ) -> Result<Vec<AttenteDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/publications/{id}/attentes/{attente}/cloturer"),
            Some(json!({})),
        )
        .await
    }

    pub async fn mes_attentes(&self) -> Result<Vec<MonAttenteDto>, ApiError> {
        self.appel(Methode::Get, "/publications/mes-attentes", None)
            .await
    }
}
