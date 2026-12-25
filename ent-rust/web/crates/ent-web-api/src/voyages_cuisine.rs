//! Paniers-repas d'une sortie et avis d'annulation : client des routes `/voyages/{id}/restauration*` et
//! `/voyages/{id}/annulation*`. Seuls les champs affichés sont lus.

use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Debug, Clone, Deserialize)]
pub struct CommandeRepasDto {
    pub livraison_heure: Option<String>,
    pub livraison_lieu: Option<String>,
    pub rev: i32,
    pub statut: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PanierDto {
    pub jour: String,
    pub participant_id: Option<Uuid>,
    pub encadrant_id: Option<Uuid>,
    pub variante: String,
    pub etiquette_nominative: bool,
    pub ignoree: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AvisRepasDto {
    pub numero: i32,
    #[serde(rename = "type")]
    pub type_: String,
    pub statut: String,
}

/// Personne explicitement sans panier.
#[derive(Debug, Clone, Deserialize)]
pub struct SansPanierDto {
    pub participant_id: Option<Uuid>,
    pub encadrant_id: Option<Uuid>,
}

/// Ligne de commande : repas au self, boissons, goûters ou paniers (ceux-ci sont calculés).
#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct LigneRepasDto {
    pub jour: String,
    pub categorie: String,
    pub variante: String,
    pub quantite: i32,
}

/// Convives extérieurs : repris tels quels à l'écriture des lignes.
#[derive(Debug, Clone, PartialEq, Deserialize, serde::Serialize)]
pub struct ExterneRepasDto {
    pub jour: String,
    pub libelle: String,
    pub nombre: i32,
    pub variante: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RepasDto {
    pub commande: Option<CommandeRepasDto>,
    #[serde(default)]
    pub lignes: Vec<LigneRepasDto>,
    #[serde(default)]
    pub externes: Vec<ExterneRepasDto>,
    pub attributions: Vec<PanierDto>,
    #[serde(default)]
    pub sans_panier: Vec<SansPanierDto>,
    pub a_transmettre: bool,
    pub propositions: Vec<String>,
    pub avis: Vec<AvisRepasDto>,
    pub boite_configuree: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApercuRepasDto {
    pub objet: String,
    pub corps: String,
    pub avenant: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulationDto {
    pub prevenus_le: Option<String>,
    pub familles_comptes: usize,
    pub familles_sans_compte: usize,
    pub encadrants_comptes: usize,
    pub encadrants_sans_compte: usize,
    pub cuisine: bool,
    pub transporteurs: Vec<String>,
    pub message_familles: String,
}

impl ApiClient {
    /// `GET /voyages/{id}/restauration`.
    pub async fn voyage_repas(&self, id: Uuid) -> Result<RepasDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/restauration"), None)
            .await
    }

    /// `POST /voyages/{id}/restauration/calcul` : paniers calculés depuis les participants.
    pub async fn voyage_repas_calculer(
        &self,
        id: Uuid,
        saisie: Value,
    ) -> Result<RepasDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/restauration/calcul"),
            Some(saisie),
        )
        .await
    }

    /// `GET /voyages/{id}/restauration/apercu` : le message exact qui partirait.
    pub async fn voyage_repas_apercu(&self, id: Uuid) -> Result<ApercuRepasDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/voyages/{id}/restauration/apercu"),
            None,
        )
        .await
    }

    /// Envoi confirmé : commande (`motif` absent) ou avenant.
    pub async fn voyage_repas_envoyer(
        &self,
        id: Uuid,
        rev: i32,
        motif: Option<String>,
    ) -> Result<RepasDto, ApiError> {
        let (chemin, corps) = match motif {
            None => ("commande", json!({ "rev": rev, "confirme": true })),
            Some(motif) => (
                "avenants",
                json!({ "rev": rev, "motif": motif, "confirme": true }),
            ),
        };
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/restauration/{chemin}"),
            Some(corps),
        )
        .await
    }

    /// `PUT /voyages/reglage-restauration` (direction).
    pub async fn voyages_boite_restauration(&self, boite: &str) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Put,
            "/voyages/reglage-restauration",
            Some(json!({ "boite": boite })),
        )
        .await
    }

    /// `GET /voyages/{id}/annulation`.
    pub async fn voyage_annulation(&self, id: Uuid) -> Result<AnnulationDto, ApiError> {
        self.appel(Methode::Get, &format!("/voyages/{id}/annulation"), None)
            .await
    }

    /// `POST /voyages/{id}/annulation/prevenir` (envoi confirmé).
    pub async fn voyage_annulation_prevenir(&self, id: Uuid) -> Result<AnnulationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/voyages/{id}/annulation/prevenir"),
            Some(json!({ "confirme": true })),
        )
        .await
    }
}
