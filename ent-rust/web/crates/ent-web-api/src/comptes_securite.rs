//! Sécurité de son compte (socle 1, lots A8 et A9), casquettes (socle 6, P2), accès et engagements d'un agent
//! (P0 et P1). Le serveur décide de tout : droits, hiérarchie des comptes, dernier administrateur.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::personnels::{CasquettesDto, IdentiteAgentDto, ModifierIdentiteBody};
use ent_types::personnels_renouvellement::RenouvellementDto;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, ChallengeEnrolement, Connexion, Methode, PolitiqueSecurite};

/// `GET /auth/codes-secours` : combien il en reste, jamais les codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct EtatCodesSecours {
    pub restants: i64,
    pub crees_le: Option<DateTime<Utc>>,
}

#[derive(Deserialize)]
struct CodesCrees {
    codes: Vec<String>,
}

#[derive(Deserialize)]
struct Preuve {
    preuve: String,
}

/// Réponse de `DELETE /auth/users/{id}/passkeys`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub struct PasskeysRetirees {
    pub removed: u64,
    /// Date d'effet quand l'établissement a fixé un délai ; `None` : retirées tout de suite.
    #[serde(default)]
    pub effectif_le: Option<DateTime<Utc>>,
}

impl ApiClient {
    pub async fn codes_secours_etat(&self) -> Result<EtatCodesSecours, ApiError> {
        self.appel(Methode::Get, "/auth/codes-secours", None).await
    }

    /// Crée dix codes et annule les précédents. `confirmation` : mot de passe actuel ou preuve de passkey.
    pub async fn codes_secours_creer(&self, confirmation: &str) -> Result<Vec<String>, ApiError> {
        let r: CodesCrees = self
            .appel(
                Methode::Post,
                "/auth/codes-secours",
                Some(json!({ "current_password": confirmation })),
            )
            .await?;
        Ok(r.codes)
    }

    /// Connexion par mot de passe et code de secours, sans passkey sous la main.
    pub async fn connexion_code_secours(
        &self,
        email: &str,
        mot_de_passe: &str,
        etablissement_id: Uuid,
        code: &str,
    ) -> Result<Connexion, ApiError> {
        self.connexion_corps(json!({
            "email": email,
            "password": mot_de_passe,
            "etablissement_id": etablissement_id,
            "code_secours": code,
        }))
        .await
    }

    /// Défi de passkey pour confirmer une action sensible (session déjà ouverte).
    pub async fn confirmer_passkey_debut(&self) -> Result<ChallengeEnrolement, ApiError> {
        self.appel(Methode::Post, "/auth/passkey/confirmer/start", None)
            .await
    }

    /// Rend la preuve à usage unique (5 minutes) à envoyer à la place du mot de passe actuel.
    pub async fn confirmer_passkey_fin(
        &self,
        jeton: &str,
        assertion: serde_json::Value,
    ) -> Result<String, ApiError> {
        let r: Preuve = self
            .appel(
                Methode::Post,
                "/auth/passkey/confirmer/finish",
                Some(json!({ "token": jeton, "credential": assertion })),
            )
            .await?;
        Ok(r.preuve)
    }

    /// Délai avant qu'une réinitialisation de passkey prenne effet (0, 4 ou 24 heures).
    pub async fn definir_politique_securite_delai(
        &self,
        roles: &[String],
        delai_heures: i32,
        obligatoire_le: &str,
    ) -> Result<PolitiqueSecurite, ApiError> {
        self.appel(
            Methode::Put,
            "/etablissement/securite",
            Some(json!({
                "passkey_obligatoire_roles": roles,
                "passkey_reset_delai_heures": delai_heures,
                "passkey_obligatoire_le": obligatoire_le,
            })),
        )
        .await
    }

    // ---- Casquettes (PRS-29) ---------------------------------------------------------------------

    pub async fn casquettes(&self) -> Result<CasquettesDto, ApiError> {
        self.appel(Methode::Get, "/auth/casquettes", None).await
    }

    pub async fn basculer_casquette(&self, code: &str) -> Result<CasquettesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/auth/casquette",
            Some(json!({ "casquette": code })),
        )
        .await
    }

    // ---- Accès d'un agent (P0) -------------------------------------------------------------------

    async fn acces(
        &self,
        methode: Methode,
        user: Uuid,
        geste: &str,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                methode,
                &format!("/etablissement/personnel/{user}/acces/{geste}"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    pub async fn acces_fermer(&self, user: Uuid, motif: &str) -> Result<(), ApiError> {
        self.acces(Methode::Post, user, "fermer", json!({ "motif": motif }))
            .await
    }

    pub async fn acces_suspendre(&self, user: Uuid, motif: &str) -> Result<(), ApiError> {
        self.acces(Methode::Post, user, "suspendre", json!({ "motif": motif }))
            .await
    }

    pub async fn acces_rouvrir(&self, user: Uuid) -> Result<(), ApiError> {
        self.acces(Methode::Post, user, "rouvrir", json!({})).await
    }

    /// Dernier jour d'accès (`None` : sans fin).
    pub async fn acces_fin(&self, user: Uuid, fin: Option<NaiveDate>) -> Result<(), ApiError> {
        self.acces(Methode::Put, user, "fin", json!({ "date_fin": fin }))
            .await
    }

    /// Retire les passkeys perdues d'un compte : il se reconnecte par mot de passe puis en enregistre une autre.
    pub async fn retirer_passkeys(&self, user: Uuid) -> Result<PasskeysRetirees, ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/auth/users/{user}/passkeys"),
            None,
        )
        .await
    }

    // ---- Engagements et fiche d'un agent (P1) ----------------------------------------------------

    /// `geste` : `prolonger`, `terminer`, `corriger`, `suspendre` ou `reprendre`.
    pub async fn engagement_geste(
        &self,
        engagement: Uuid,
        geste: &str,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/personnels/engagements/{engagement}/{geste}"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// Renouvelle ; `apercu` : ne rien écrire, dire seulement ce qui prend fin à la même date.
    pub async fn renouveler_engagement(
        &self,
        engagement: Uuid,
        au: NaiveDate,
        apercu: bool,
    ) -> Result<RenouvellementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/personnels/engagements/{engagement}/renouvellement"),
            Some(json!({ "au": au, "apercu": apercu })),
        )
        .await
    }

    pub async fn modifier_identite_agent(
        &self,
        agent: Uuid,
        b: &ModifierIdentiteBody,
    ) -> Result<IdentiteAgentDto, ApiError> {
        let corps =
            serde_json::to_value(b).map_err(|_| ApiError::Decodage("requête illisible".into()))?;
        self.appel(
            Methode::Put,
            &format!("/personnels/agents/{agent}/identite"),
            Some(corps),
        )
        .await
    }

    /// Écriture d'une ligne de la fiche : `element` = `fonctions`, `disciplines`, `qualifications`,
    /// `identifiants`, `mineur` ou `identite-restreinte`.
    pub async fn fiche_agent_ecrire(
        &self,
        agent: Uuid,
        element: &str,
        corps: serde_json::Value,
    ) -> Result<(), ApiError> {
        let methode = match element {
            "mineur" | "identite-restreinte" => Methode::Put,
            _ => Methode::Post,
        };
        let _: serde_json::Value = self
            .appel(
                methode,
                &format!("/personnels/agents/{agent}/{element}"),
                Some(corps),
            )
            .await?;
        Ok(())
    }

    /// Clôt une ligne datée : `element` = `fonctions-agent` ou `disciplines-agent`.
    pub async fn ligne_agent_terminer(
        &self,
        element: &str,
        id: Uuid,
        au: NaiveDate,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/personnels/{element}/{id}/terminer"),
                Some(json!({ "au": au })),
            )
            .await?;
        Ok(())
    }
}
