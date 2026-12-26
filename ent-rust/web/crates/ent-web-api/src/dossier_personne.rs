//! Fiche d'une personne (socle 4, lot A2) : identité versionnée, coordonnées et vérification par code,
//! préférences de contact, consentements, fusion. `personne = None` désigne la personne connectée
//! (routes `/dossier/moi/…`). Le serveur décide de tout ; ce client ne fait que transporter.

use ent_types::dossier::{
    CodeBody, ConsentementBody, ConsentementDto, ConsentementsDto, CoordonneeDto, CoordonneesDto,
    FusionBody, FusionDto, HistoriqueCoordonneeDto, IdentiteBody, PersonneDto, PreferencesDto,
    VerificationEnvoyeeDto, VersionIdentiteDto,
};
use serde::Serialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Racine des routes : la personne désignée, ou soi.
fn racine(personne: Option<Uuid>) -> String {
    match personne {
        Some(id) => format!("/dossier/personnes/{id}"),
        None => "/dossier/moi".to_string(),
    }
}

impl ApiClient {
    /// `GET /dossier/personnes/{id}`.
    pub async fn pers_lire(&self, personne: Uuid) -> Result<PersonneDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/personnes/{personne}"),
            None,
        )
        .await
    }

    /// `POST /dossier/personnes/{id}/identite` : correction ou changement d'état civil.
    pub async fn pers_modifier_identite(
        &self,
        personne: Uuid,
        body: &IdentiteBody,
    ) -> Result<PersonneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/personnes/{personne}/identite"),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET /dossier/personnes/{id}/identite/historique`.
    pub async fn pers_historique_identite(
        &self,
        personne: Uuid,
    ) -> Result<Vec<VersionIdentiteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/personnes/{personne}/identite/historique"),
            None,
        )
        .await
    }

    /// `GET …/coordonnees`.
    pub async fn pers_coordonnees(
        &self,
        personne: Option<Uuid>,
    ) -> Result<CoordonneesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{}/coordonnees", racine(personne)),
            None,
        )
        .await
    }

    /// `GET …/coordonnees/historique` : qui a changé quoi, jamais les valeurs.
    pub async fn pers_historique_coordonnees(
        &self,
        personne: Uuid,
    ) -> Result<Vec<HistoriqueCoordonneeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/personnes/{personne}/coordonnees/historique"),
            None,
        )
        .await
    }

    /// `POST …/coordonnees/{cid}/verification` : envoie un code (jamais renvoyé ici).
    pub async fn pers_demander_code(
        &self,
        personne: Option<Uuid>,
        coordonnee: Uuid,
    ) -> Result<VerificationEnvoyeeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{}/coordonnees/{coordonnee}/verification", racine(personne)),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST …/coordonnees/{cid}/verification/confirmer`.
    pub async fn pers_confirmer_code(
        &self,
        personne: Option<Uuid>,
        coordonnee: Uuid,
        code: String,
    ) -> Result<CoordonneeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!(
                "{}/coordonnees/{coordonnee}/verification/confirmer",
                racine(personne)
            ),
            Some(corps(&CodeBody { code })?),
        )
        .await
    }

    /// `GET …/preferences`.
    pub async fn pers_preferences(
        &self,
        personne: Option<Uuid>,
    ) -> Result<PreferencesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{}/preferences", racine(personne)),
            None,
        )
        .await
    }

    /// `PUT …/preferences` : remplace toutes les préférences.
    pub async fn pers_definir_preferences(
        &self,
        personne: Option<Uuid>,
        body: &PreferencesDto,
    ) -> Result<PreferencesDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("{}/preferences", racine(personne)),
            Some(corps(body)?),
        )
        .await
    }

    /// `GET …/consentements`.
    pub async fn pers_consentements(
        &self,
        personne: Option<Uuid>,
    ) -> Result<ConsentementsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{}/consentements", racine(personne)),
            None,
        )
        .await
    }

    /// `POST …/consentements`.
    pub async fn pers_enregistrer_consentement(
        &self,
        personne: Option<Uuid>,
        body: &ConsentementBody,
    ) -> Result<ConsentementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{}/consentements", racine(personne)),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST …/consentements/{objet}/retirer` (204).
    pub async fn pers_retirer_consentement(
        &self,
        personne: Option<Uuid>,
        objet: &str,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("{}/consentements/{objet}/retirer", racine(personne)),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /dossier/fusions` : fusions de personnes (les annulées comprises).
    pub async fn pers_fusions(&self) -> Result<Vec<FusionDto>, ApiError> {
        self.appel(Methode::Get, "/dossier/fusions", None).await
    }

    /// `POST /dossier/fusions` : la fiche `source` est absorbée par la fiche `cible`.
    pub async fn pers_fusionner(&self, body: &FusionBody) -> Result<FusionDto, ApiError> {
        self.appel(Methode::Post, "/dossier/fusions", Some(corps(body)?))
            .await
    }

    /// `POST /dossier/fusions/{id}/annuler`.
    pub async fn pers_defusionner(&self, fusion: Uuid) -> Result<FusionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/fusions/{fusion}/annuler"),
            Some(serde_json::json!({})),
        )
        .await
    }
}
