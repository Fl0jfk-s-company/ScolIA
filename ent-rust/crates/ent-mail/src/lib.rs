//! SMTP plateforme ENT — même contrat d'env que `app/lib/tenant-mail.ts`.
//!
//! - Config : `MAILER_*` / `SMTP_*` (From, host, user, pass, port).
//! - Lab : `ENT_MAIL_DRY_RUN=1` (défaut recommandé) → enregistre sans socket.
//! - Live : `ENT_MAIL_LIVE=1` + config complète → envoi réel via lettre.
//!
//! Un échec SMTP ne doit **jamais** faire échouer le geste métier appelant.

use std::sync::{Arc, Mutex};

use thiserror::Error;

pub mod entrant;
mod config;
mod smtp;

pub use config::{SmtpConfig, SmtpConfigError};

/// Pièce jointe optionnelle (PDF courrier, etc.).
#[derive(Debug, Clone)]
pub struct MailAttachment {
    pub filename: String,
    pub mime: String,
    pub bytes: Vec<u8>,
}

/// Message sortant (texte brut — HTML plus tard).
#[derive(Debug, Clone)]
pub struct OutgoingMail {
    pub to: String,
    pub subject: String,
    pub body_text: String,
    pub attachments: Vec<MailAttachment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailSendStatus {
    /// Enregistré sans socket (lab / pas de live).
    DryRun,
    /// Socket SMTP OK.
    Sent,
    /// Config absente — rien envoyé.
    SkippedNoConfig,
    /// Tentative live échouée (détail dans `error`).
    Failed,
}

#[derive(Debug, Clone)]
pub struct MailReceipt {
    pub to: String,
    pub subject: String,
    pub status: MailSendStatus,
    pub error: Option<String>,
    pub message_id: Option<String>,
    /// En-tête `Reply-To` posé sur le message (adresse de réponse de l'établissement).
    pub reply_to: Option<String>,
}

#[derive(Debug, Error)]
pub enum MailError {
    #[error("adresse destinataire vide")]
    EmptyTo,
    #[error("sujet vide")]
    EmptySubject,
    #[error("SMTP: {0}")]
    Smtp(String),
}

/// Corps de mails conservés en dry-run (labo / tests) : `(destinataire, sujet, corps)`.
type CorpsDryRun = Arc<Mutex<Vec<(String, String, String)>>>;

/// Service mail partageable (PgEnt / lab).
#[derive(Clone)]
pub struct MailService {
    config: Option<SmtpConfig>,
    live: bool,
    force_dry_run: bool,
    log: Arc<Mutex<Vec<MailReceipt>>>,
    /// Corps des messages dry-run `(destinataire, sujet, texte)` — **seulement**
    /// pour `dry_run_only()` (labo / tests : lire les liens envoyés). `None`
    /// partout ailleurs : un corps (donc un jeton) n'est jamais conservé en mémoire.
    corps_dry_run: Option<CorpsDryRun>,
}

impl Default for MailService {
    fn default() -> Self {
        Self::from_env()
    }
}

impl MailService {
    /// Construit depuis l'environnement process.
    pub fn from_env() -> Self {
        let force_dry_run = env_flag("ENT_MAIL_DRY_RUN");
        let live = env_flag("ENT_MAIL_LIVE");
        let config = SmtpConfig::from_env().ok();
        Self {
            config,
            live,
            force_dry_run,
            log: Arc::new(Mutex::new(Vec::new())),
            corps_dry_run: None,
        }
    }

    /// Lab / tests : dry-run forcé, config optionnelle (pour `is_ready`).
    pub fn dry_run_only() -> Self {
        Self {
            config: SmtpConfig::from_env().ok(),
            live: false,
            force_dry_run: true,
            log: Arc::new(Mutex::new(Vec::new())),
            corps_dry_run: Some(Arc::new(Mutex::new(Vec::new()))),
        }
    }

    pub fn with_config(config: SmtpConfig, live: bool) -> Self {
        Self {
            config: Some(config),
            live,
            force_dry_run: !live,
            log: Arc::new(Mutex::new(Vec::new())),
            corps_dry_run: None,
        }
    }

    /// Prêt à « notifier » (dry-run ou live). Toujours vrai en dry-run forcé.
    pub fn is_ready(&self) -> bool {
        self.force_dry_run || self.config.is_some()
    }

    pub fn is_live(&self) -> bool {
        self.live && !self.force_dry_run && self.config.is_some()
    }

    pub fn from_address(&self) -> Option<&str> {
        self.config.as_ref().map(|c| c.from.as_str())
    }

    /// Reçus en mémoire (lab assertions).
    pub fn receipts(&self) -> Vec<MailReceipt> {
        self.log.lock().map(|g| g.clone()).unwrap_or_default()
    }

    /// Corps `(destinataire, sujet, texte)` des messages dry-run (vide hors
    /// `dry_run_only()`). Réservé aux tests / au labo.
    pub fn dry_run_corps(&self) -> Vec<(String, String, String)> {
        self.corps_dry_run
            .as_ref()
            .and_then(|c| c.lock().ok().map(|g| g.clone()))
            .unwrap_or_default()
    }

    pub fn clear_receipts(&self) {
        if let Some(Ok(mut g)) = self.corps_dry_run.as_ref().map(|c| c.lock()) {
            g.clear();
        }
        if let Ok(mut g) = self.log.lock() {
            g.clear();
        }
    }

    pub fn count_with_subject_contains(&self, needle: &str) -> usize {
        self.receipts()
            .into_iter()
            .filter(|r| r.subject.contains(needle))
            .count()
    }

    /// Envoi best-effort. Erreurs métier → `Failed` dans le reçu, pas de panic.
    pub async fn send(&self, mail: OutgoingMail) -> Result<MailReceipt, MailError> {
        self.send_avec_reponse(mail, None).await
    }

    /// Comme [`send`](Self::send), avec des en-têtes en plus (désabonnement en un clic, RFC 8058). Un nom ou une
    /// valeur portant un saut de ligne est écarté.
    pub async fn send_avec_entetes(
        &self,
        mail: OutgoingMail,
        entetes: Vec<(String, String)>,
    ) -> Result<MailReceipt, MailError> {
        self.envoyer(mail, None, entetes, None).await
    }

    /// Comme [`send_avec_entetes`](Self::send_avec_entetes), avec une version HTML à côté du texte brut.
    pub async fn send_compose(
        &self,
        mail: OutgoingMail,
        html: String,
        entetes: Vec<(String, String)>,
    ) -> Result<MailReceipt, MailError> {
        self.envoyer(mail, None, entetes, Some(html)).await
    }

    /// Comme [`send`](Self::send), avec une adresse de réponse (`Reply-To`). Une adresse illisible est
    /// ignorée : elle ne doit pas empêcher le message de partir.
    pub async fn send_avec_reponse(
        &self,
        mail: OutgoingMail,
        reply_to: Option<&str>,
    ) -> Result<MailReceipt, MailError> {
        self.envoyer(mail, reply_to, Vec::new(), None).await
    }

    async fn envoyer(
        &self,
        mail: OutgoingMail,
        reply_to: Option<&str>,
        entetes: Vec<(String, String)>,
        html: Option<String>,
    ) -> Result<MailReceipt, MailError> {
        let entetes: Vec<(String, String)> = entetes
            .into_iter()
            .filter(|(n, v)| !format!("{n}{v}").chars().any(|c| matches!(c, '\r' | '\n' | '\0')))
            .collect();
        let reply_to = reply_to
            .map(str::trim)
            .filter(|r| r.parse::<lettre::message::Mailbox>().is_ok())
            .map(str::to_string);
        let to = mail.to.trim().to_string();
        let subject = mail.subject.trim().to_string();
        if to.is_empty() {
            return Err(MailError::EmptyTo);
        }
        if subject.is_empty() {
            return Err(MailError::EmptySubject);
        }

        let want_live = self.is_live();
        if let (false, Some(corps)) = (want_live, self.corps_dry_run.as_ref()) {
            if let Ok(mut g) = corps.lock() {
                g.push((to.clone(), subject.clone(), mail.body_text.clone()));
            }
        }
        let receipt = if !want_live {
            if self.config.is_none() && !self.force_dry_run {
                MailReceipt {
                    to: to.clone(),
                    subject: subject.clone(),
                    status: MailSendStatus::SkippedNoConfig,
                    error: None,
                    message_id: None,
                    reply_to: reply_to.clone(),
                }
            } else {
                MailReceipt {
                    to: to.clone(),
                    subject: subject.clone(),
                    status: MailSendStatus::DryRun,
                    error: None,
                    message_id: Some(format!("dryrun-{}", self.receipts().len() + 1)),
                    reply_to: reply_to.clone(),
                }
            }
        } else {
            let cfg = self.config.as_ref().expect("is_live implies config");
            match smtp::send_smtp(cfg, &mail, reply_to.as_deref(), &entetes, html.as_deref()).await {
                Ok(message_id) => MailReceipt {
                    to: to.clone(),
                    subject: subject.clone(),
                    status: MailSendStatus::Sent,
                    error: None,
                    message_id,
                    reply_to: reply_to.clone(),
                },
                Err(e) => MailReceipt {
                    to: to.clone(),
                    subject: subject.clone(),
                    status: MailSendStatus::Failed,
                    error: Some(e.to_string()),
                    message_id: None,
                    reply_to: reply_to.clone(),
                },
            }
        };

        if let Ok(mut g) = self.log.lock() {
            g.push(receipt.clone());
        }
        Ok(receipt)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn dry_run_enregistre() {
        let svc = MailService::dry_run_only();
        let r = svc
            .send(OutgoingMail {
                to: "parent@example.dev".into(),
                subject: "Carnet de liaison — test".into(),
                body_text: "Bonjour".into(),
                attachments: vec![],
            })
            .await
            .unwrap();
        assert_eq!(r.status, MailSendStatus::DryRun);
        assert_eq!(svc.count_with_subject_contains("Carnet"), 1);
    }
}
