//! Trousses d'urgence et protocoles de soins (socle 34, lot S2c) : routes `/sante/trousses…` et
//! `/sante/protocoles-v2…`. Le contenu des trousses individuelles n'est jamais servi.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct InventaireTrousse {
    pub fait_le: DateTime<Utc>,
    pub conforme: bool,
    pub manquants: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TrousseUrgence {
    pub id: Uuid,
    pub nature: String,
    pub libelle: String,
    pub classe: Option<String>,
    pub lieu: String,
    pub portee_par_eleve: bool,
    pub conservation: String,
    pub peremption: Option<NaiveDate>,
    pub etat: String,
    /// `perimee`, `a_renouveler`, `ok`, `sans_date`.
    pub echeance: String,
    pub dernier_inventaire: Option<InventaireTrousse>,
}

#[derive(Clone, Debug, Serialize)]
pub struct TrousseSaisie {
    pub nature: String,
    pub eleve_id: Option<Uuid>,
    pub lieu: String,
    pub portee_par_eleve: bool,
    pub conservation: Option<String>,
    pub peremption: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VersionProtocoleSoins {
    pub version: i32,
    pub contenu: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct ProtocoleSoins {
    pub id: Uuid,
    pub theme: String,
    pub titre: String,
    pub en_vigueur: Option<VersionProtocoleSoins>,
    pub a_valider: Option<VersionProtocoleSoins>,
}

impl ApiClient {
    pub async fn sante_trousses(&self) -> Result<Vec<TrousseUrgence>, ApiError> {
        self.appel(Methode::Get, "/sante/trousses", None).await
    }

    pub async fn sante_trousse_enregistrer(&self, t: &TrousseSaisie) -> Result<(), ApiError> {
        let corps = serde_json::to_value(t).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel::<serde_json::Value>(Methode::Post, "/sante/trousses", Some(corps))
            .await
            .map(|_| ())
    }

    /// Lieu, péremption ou état (`presente`, `sortie`, `manquante`, `retiree`).
    pub async fn sante_trousse_modifier(
        &self,
        id: Uuid,
        etat: Option<&str>,
        peremption: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/trousses/{id}"),
            Some(serde_json::json!({ "etat": etat, "peremption": peremption })),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_trousse_inventaire(
        &self,
        id: Uuid,
        manquants: &[String],
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/trousses/{id}/inventaire"),
            Some(serde_json::json!({ "manquants": manquants })),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_protocoles(&self) -> Result<Vec<ProtocoleSoins>, ApiError> {
        self.appel(Methode::Get, "/sante/protocoles-v2", None).await
    }

    /// `protocole` absent : nouveau protocole (thème et titre) ; présent : nouvelle version.
    pub async fn sante_protocole_ecrire(
        &self,
        protocole: Option<Uuid>,
        theme: Option<&str>,
        titre: Option<&str>,
        contenu: &str,
    ) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            "/sante/protocoles-v2",
            Some(serde_json::json!({ "protocole_id": protocole, "theme": theme, "titre": titre, "contenu": contenu })),
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_protocole_valider(&self, id: Uuid, version: i32) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Post,
            &format!("/sante/protocoles-v2/{id}/versions/{version}/validation"),
            None,
        )
        .await
        .map(|_| ())
    }

    pub async fn sante_protocole_archiver(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/sante/protocoles-v2/{id}/archive"),
            None,
        )
        .await
    }
}
