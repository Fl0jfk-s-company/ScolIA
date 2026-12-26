//! Push notifications ENT (famille / élève / staff).
//!
//! - Lab : `ENT_PUSH_DRY_RUN=1` → journal mémoire, pas d'APNs/FCM.
//! - Envoi réel : `ENT_PUSH_LIVE=1` **et** les secrets du canal (voir [`web`] et `mobile`). Sans les deux, rien
//!   ne sort du serveur.
//!
//! Un échec push ne doit **jamais** faire échouer le geste métier.

mod mobile;
pub mod web;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushPlatform {
    Ios,
    Android,
    Web,
}

impl PushPlatform {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ios => "ios",
            Self::Android => "android",
            Self::Web => "web",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "ios" | "apns" => Some(Self::Ios),
            "android" | "fcm" => Some(Self::Android),
            "web" => Some(Self::Web),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OutgoingPush {
    pub token: String,
    pub platform: PushPlatform,
    pub title: String,
    pub body: String,
    pub data_json: Option<String>,
    /// Clés de chiffrement d'un abonnement navigateur (`token` porte alors son adresse).
    pub web: Option<WebKeys>,
}

#[derive(Debug, Clone)]
pub struct WebKeys {
    pub p256dh: String,
    pub auth: String,
}

/// Erreur d'un appareil ou abonnement qui n'existe plus : à révoquer.
pub const ABONNEMENT_EXPIRE: &str = "abonnement_expire";

/// Chaîne JSON échappée.
pub(crate) fn json_texte(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    o.push('"');
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushSendStatus {
    DryRun,
    Sent,
    SkippedNoConfig,
    Failed,
}

#[derive(Debug, Clone)]
pub struct PushReceipt {
    pub token: String,
    pub platform: PushPlatform,
    pub title: String,
    pub body: String,
    pub status: PushSendStatus,
    pub error: Option<String>,
    pub message_id: Option<String>,
}

#[derive(Debug, Error)]
pub enum PushError {
    #[error("token vide")]
    EmptyToken,
    #[error("titre vide")]
    EmptyTitle,
    #[error("push: {0}")]
    Provider(String),
}

#[derive(Clone)]
pub struct PushService {
    live: bool,
    force_dry_run: bool,
    /// Présence d'une config provider (clés FCM/APNs) — pour live futur.
    configured: bool,
    log: Arc<Mutex<Vec<PushReceipt>>>,
    vapid: Option<web::Vapid>,
    fcm: Option<mobile::Fcm>,
    apns: Option<mobile::Apns>,
}

impl Default for PushService {
    fn default() -> Self {
        Self::from_env()
    }
}

impl PushService {
    pub fn from_env() -> Self {
        let (vapid, fcm, apns) = (
            web::Vapid::from_env(),
            mobile::Fcm::from_env(),
            mobile::Apns::from_env(),
        );
        let configured = vapid.is_some()
            || fcm.is_some()
            || apns.is_some()
            || first_nonempty(&["ENT_PUSH_KEY"]).is_some();
        Self {
            live: env_flag("ENT_PUSH_LIVE"),
            force_dry_run: env_flag("ENT_PUSH_DRY_RUN"),
            configured,
            log: Arc::new(Mutex::new(Vec::new())),
            vapid,
            fcm,
            apns,
        }
    }

    pub fn dry_run_only() -> Self {
        Self {
            live: false,
            force_dry_run: true,
            configured: first_nonempty(&["ENT_PUSH_KEY"]).is_some(),
            log: Arc::new(Mutex::new(Vec::new())),
            vapid: web::Vapid::from_env(),
            fcm: None,
            apns: None,
        }
    }

    /// Clé publique VAPID à donner au navigateur ; `None` : notifications navigateur non configurées.
    pub fn cle_publique_web(&self) -> Option<String> {
        self.vapid.as_ref().map(|v| v.publique().to_string())
    }

    pub fn is_ready(&self) -> bool {
        self.force_dry_run || self.configured
    }

    pub fn is_live(&self) -> bool {
        self.live && !self.force_dry_run && self.configured
    }

    pub fn receipts(&self) -> Vec<PushReceipt> {
        self.log.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub fn count_with_title_contains(&self, needle: &str) -> usize {
        self.receipts()
            .into_iter()
            .filter(|r| r.title.contains(needle))
            .count()
    }

    pub async fn send(&self, push: OutgoingPush) -> Result<PushReceipt, PushError> {
        let token = push.token.trim().to_string();
        let title = push.title.trim().to_string();
        let body = push.body.trim().to_string();
        if token.is_empty() {
            return Err(PushError::EmptyToken);
        }
        if title.is_empty() {
            return Err(PushError::EmptyTitle);
        }

        let receipt = if self.is_live() {
            let (status, error) = match self.envoyer_reel(&token, &title, &body, &push).await {
                Ok(200..=299) => (PushSendStatus::Sent, None),
                Ok(404 | 410) => (PushSendStatus::Failed, Some(ABONNEMENT_EXPIRE.to_string())),
                Ok(code) => (
                    PushSendStatus::Failed,
                    Some(format!("refus du service de notification ({code})")),
                ),
                Err(e) => (PushSendStatus::Failed, Some(e.to_string())),
            };
            PushReceipt {
                token: token.clone(),
                platform: push.platform,
                title: title.clone(),
                body: body.clone(),
                status,
                error,
                message_id: None,
            }
        } else if !self.configured && !self.force_dry_run {
            PushReceipt {
                token: token.clone(),
                platform: push.platform,
                title: title.clone(),
                body: body.clone(),
                status: PushSendStatus::SkippedNoConfig,
                error: None,
                message_id: None,
            }
        } else {
            PushReceipt {
                token: token.clone(),
                platform: push.platform,
                title: title.clone(),
                body: body.clone(),
                status: PushSendStatus::DryRun,
                error: None,
                message_id: Some(format!("drypush-{}", self.receipts().len() + 1)),
            }
        };

        if let Ok(mut g) = self.log.lock() {
            g.push(receipt.clone());
        }
        Ok(receipt)
    }
}

impl PushService {
    /// Appel réel du service de notification de la plateforme ; rend le code HTTP.
    async fn envoyer_reel(
        &self,
        token: &str,
        title: &str,
        body: &str,
        push: &OutgoingPush,
    ) -> Result<u16, PushError> {
        let manque = |m: &str| PushError::Provider(format!("{m} non configuré"));
        // Données d'ouverture : un objet JSON de textes produit par le serveur ; tout autre contenu est écarté.
        let donnees = push
            .data_json
            .as_deref()
            .map(str::trim)
            .filter(|d| d.starts_with('{') && d.ends_with('}') && !d.contains('\n'));
        let maintenant = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or_default();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| PushError::Provider("client HTTP".into()))?;
        match push.platform {
            PushPlatform::Web => {
                let v = self.vapid.as_ref().ok_or_else(|| manque("Web Push"))?;
                let cles = push
                    .web
                    .as_ref()
                    .ok_or_else(|| PushError::Provider("abonnement sans clés".into()))?;
                if !web::adresse_admise(token) {
                    return Err(PushError::Provider("adresse d'abonnement refusée".into()));
                }
                let charge = format!(
                    "{{\"title\":{},\"body\":{}}}",
                    json_texte(title),
                    json_texte(body)
                );
                let corps = web::chiffrer(&cles.p256dh, &cles.auth, charge.as_bytes())?;
                let r = http
                    .post(token)
                    .header("authorization", v.autorisation(token, maintenant)?)
                    .header("content-encoding", "aes128gcm")
                    .header("content-type", "application/octet-stream")
                    .header("ttl", "86400")
                    .body(corps)
                    .send()
                    .await
                    .map_err(|_| PushError::Provider("service du navigateur injoignable".into()))?;
                Ok(r.status().as_u16())
            }
            PushPlatform::Android => {
                let f = self.fcm.as_ref().ok_or_else(|| manque("FCM"))?;
                f.envoyer(&http, token, title, body, donnees, maintenant).await
            }
            PushPlatform::Ios => {
                let a = self.apns.as_ref().ok_or_else(|| manque("APNs"))?;
                a.envoyer(&http, token, title, body, donnees, maintenant).await
            }
        }
    }
}

fn env_flag(name: &str) -> bool {
    match std::env::var(name) {
        Ok(v) => {
            let t = v.trim();
            t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
        }
        Err(_) => false,
    }
}

fn first_nonempty(keys: &[&str]) -> Option<String> {
    for k in keys {
        if let Ok(v) = std::env::var(k) {
            let t = v.trim();
            if !t.is_empty() {
                return Some(t.to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dry_run_ok() {
        let svc = PushService::dry_run_only();
        let r = svc
            .send(OutgoingPush {
                token: "lab-token-lily".into(),
                platform: PushPlatform::Ios,
                title: "Carnet de liaison".into(),
                body: "Nouvelle entrée".into(),
                data_json: None,
                web: None,
            })
            .await
            .unwrap();
        assert_eq!(r.status, PushSendStatus::DryRun);
        assert_eq!(svc.count_with_title_contains("Carnet"), 1);
    }
}
