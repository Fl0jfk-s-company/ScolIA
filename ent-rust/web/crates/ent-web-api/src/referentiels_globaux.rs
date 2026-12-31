//! Référentiels publics (communes, base adresse nationale) servis par notre propre base : aucune adresse ne part
//! vers un service extérieur.

use serde::Deserialize;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct CommuneRef {
    pub code: String,
    pub libelle: String,
    pub departement: String,
    /// Date de disparition (fusion) : valable pour un lieu de naissance, pas pour une adresse actuelle.
    #[serde(default)]
    pub disparue_le: Option<String>,
}

#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct AdresseRef {
    pub numero: String,
    pub voie: String,
    pub code_postal: String,
    pub commune: String,
    pub code_insee: String,
}

fn encoder(v: &str) -> String {
    v.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

impl crate::ClientPreinscription {
    /// Propositions d'adresse pendant la préinscription (accès par le lien vérifié).
    pub async fn adresses(&self, q: &str, code_postal: &str) -> Result<Vec<AdresseRef>, ApiError> {
        let cp = if code_postal.is_empty() {
            String::new()
        } else {
            format!("&code_postal={}", encoder(code_postal))
        };
        self.appel(
            Methode::Get,
            &format!("/preinscription/adresses?q={}{cp}", encoder(q)),
            None,
        )
        .await
    }
}

impl ApiClient {
    pub async fn referentiel_adresses(
        &self,
        q: &str,
        code_postal: &str,
    ) -> Result<Vec<AdresseRef>, ApiError> {
        let cp = if code_postal.is_empty() {
            String::new()
        } else {
            format!("&code_postal={}", encoder(code_postal))
        };
        self.appel(
            Methode::Get,
            &format!("/referentiels/adresses?q={}{cp}", encoder(q)),
            None,
        )
        .await
    }

    pub async fn referentiel_communes(&self, q: &str) -> Result<Vec<CommuneRef>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/referentiels/communes?q={}", encoder(q)),
            None,
        )
        .await
    }
}
