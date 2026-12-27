//! Socle 9, lot X8 : connexion avec un compte externe.

use ent_types::sso::{SsoReglage, SsoRetour};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Connexion, LoginResponseDto, Methode};

/// Fournisseur proposé sur la page de connexion.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FournisseurPublic {
    pub slug: String,
    pub libelle: String,
}

/// Fournisseur vu par la direction (le secret ne revient jamais).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Fournisseur {
    pub slug: String,
    pub libelle: String,
    pub issuer: String,
    pub redirect_uri: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaisieFournisseur {
    pub slug: String,
    pub libelle: String,
    pub issuer: String,
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: Option<String>,
}

#[derive(Deserialize)]
struct Depart {
    url: String,
}

fn corps<T: Serialize>(v: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(v).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn sso_publics(
        &self,
        etablissement_id: Option<Uuid>,
    ) -> Result<Vec<FournisseurPublic>, ApiError> {
        let chemin = match etablissement_id {
            Some(e) => format!("/sso/publics?etablissement_id={e}"),
            None => "/sso/publics".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// Adresse du fournisseur à ouvrir pour se connecter.
    pub async fn sso_debut(
        &self,
        slug: &str,
        etablissement_id: Option<Uuid>,
    ) -> Result<String, ApiError> {
        let c = serde_json::json!({ "slug": slug, "etablissement_id": etablissement_id });
        let d: Depart = self
            .appel_adresse(Methode::Post, "/web/session/sso/debut", Some(c))
            .await?;
        Ok(d.url)
    }

    pub async fn sso_fin(&self, retour: &SsoRetour) -> Result<Connexion, ApiError> {
        let mut v: serde_json::Value = self
            .appel_adresse(Methode::Post, "/web/session/sso/fin", Some(corps(retour)?))
            .await?;
        if let Some(o) = v.as_object_mut() {
            if o.get("mfa_required").and_then(|m| m.as_bool()) != Some(true) {
                o.entry("token").or_insert_with(|| "".into());
            }
        }
        let r: LoginResponseDto =
            serde_json::from_value(v).map_err(|e| ApiError::Decodage(e.to_string()))?;
        match (r.mfa_required, r.session, r.passkey) {
            (false, Some(s), _) => Ok(Connexion::Ouverte(s)),
            (true, _, Some(defi)) => Ok(Connexion::PasskeyRequise(Box::new(defi))),
            _ => Err(ApiError::Decodage("réponse de connexion incomplète".into())),
        }
    }

    /// Ouvre le parcours de liaison ; le serveur vérifie d'abord le mot de passe actuel.
    pub async fn sso_lier(&self, slug: &str, mot_de_passe: &str) -> Result<String, ApiError> {
        let c = serde_json::json!({ "slug": slug, "current_password": mot_de_passe });
        let d: Depart = self
            .appel_adresse(Methode::Post, "/web/session/sso/lier", Some(c))
            .await
            // Le serveur dit quoi faire (ajouter une passkey, se reconnecter) : on montre sa phrase.
            .map_err(|e| match e {
                ApiError::Interdit(m) if !m.to_lowercase().contains("mot de passe actuel") => {
                    ApiError::Invalide(m)
                }
                autre => autre,
            })?;
        Ok(d.url)
    }

    pub async fn sso_lier_fin(&self, retour: &SsoRetour) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel_adresse(
                Methode::Post,
                "/web/session/sso/lier-fin",
                Some(corps(retour)?),
            )
            .await?;
        Ok(())
    }

    pub async fn sso_mes_liens(&self) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, "/sso/mes-liens", None).await
    }

    pub async fn sso_delier(&self, slug: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/sso/mes-liens/{slug}"), None)
            .await?;
        Ok(())
    }

    pub async fn sso_reglage(&self) -> Result<SsoReglage, ApiError> {
        self.appel(Methode::Get, "/sso/reglage", None).await
    }

    pub async fn sso_reglage_definir(&self, r: &SsoReglage) -> Result<SsoReglage, ApiError> {
        self.appel(Methode::Put, "/sso/reglage", Some(corps(r)?))
            .await
    }

    pub async fn sso_fournisseurs(&self) -> Result<Vec<Fournisseur>, ApiError> {
        self.appel(Methode::Get, "/sso/fournisseurs", None).await
    }

    pub async fn sso_fournisseur_definir(
        &self,
        f: &SaisieFournisseur,
    ) -> Result<Fournisseur, ApiError> {
        self.appel(Methode::Put, "/sso/fournisseurs", Some(corps(f)?))
            .await
    }

    pub async fn sso_fournisseur_supprimer(&self, slug: &str) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(Methode::Delete, &format!("/sso/fournisseurs/{slug}"), None)
            .await?;
        Ok(())
    }
}
