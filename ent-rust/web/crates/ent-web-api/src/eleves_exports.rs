//! Exports nominatifs (`/eleves/export.csv`, `/eleves/export-responsables.csv`, réversibilité) et organismes
//! (`/organismes`). Le serveur décide de tout : droits, colonnes, élèves protégés, trace.

use ent_types::organismes::{
    AjouterContactOrganismeBody, OrganismeSaisieBody, OrganismesDto, RattacherCompteBody,
};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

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

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Chemin d'un export nominatif.
pub fn chemin_export(
    responsables: bool,
    classe: &str,
    statut: &str,
    avec_proteges: bool,
    etiquettes: bool,
) -> String {
    // Chemin d'API (lu par `telecharger_export`, qui ajoute le relais), jamais un lien de page.
    let fichier = if responsables {
        "export-responsables.csv"
    } else {
        "export.csv"
    };
    let mut c = format!("/eleves/{fichier}?statut={}", encoder(statut));
    if !classe.trim().is_empty() {
        c.push_str(&format!("&classe={}", encoder(classe.trim())));
    }
    if avec_proteges {
        c.push_str("&avec_proteges=true");
    }
    if etiquettes {
        c.push_str("&etiquettes=true");
    }
    c
}

impl ApiClient {
    /// Fichier rendu par l'API (export), chemin relatif à l'API.
    pub async fn telecharger_export(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn organismes(&self) -> Result<OrganismesDto, ApiError> {
        self.appel(Methode::Get, "/organismes", None).await
    }

    pub async fn creer_organisme(&self, b: &OrganismeSaisieBody) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/organismes", Some(corps(b)?))
            .await
    }

    pub async fn modifier_organisme(
        &self,
        id: Uuid,
        b: &OrganismeSaisieBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Put, &format!("/organismes/{id}"), Some(corps(b)?))
            .await
    }

    pub async fn ajouter_contact_organisme(
        &self,
        id: Uuid,
        b: &AjouterContactOrganismeBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/organismes/{id}/contacts"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn clore_contact_organisme(&self, contact: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/organismes/contacts/{contact}/clore"),
            None,
        )
        .await
    }

    pub async fn rattacher_compte_organisme(
        &self,
        id: Uuid,
        b: &RattacherCompteBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/organismes/{id}/compte"),
            Some(corps(b)?),
        )
        .await
    }
}
