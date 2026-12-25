//! Socle 30 (assistant IA), lot CH8 : fournisseurs de modèles.
//!
//! Décision de Florian (2026-12-11) : **Mistral en direct via l'API**, compte et contrat gérés par lui. Ce crate ne fait
//! que parler au fournisseur ; il ne décide de **rien** (droits, minimisation du contexte, confirmation humaine, journal :
//! tout cela reste au cœur IA, qui appelle ce crate après ses contrôles).
//!
//! Garde-fous (IA-P9, R-CH21) :
//! * **liste blanche dans le code** : une seule adresse, `https://api.mistral.ai/v1/chat/completions` ; aucune URL libre
//!   (pas de SSRF), aucune redirection suivie (la clé ne part jamais ailleurs) ;
//! * **aucun repli** : en cas de panne, d'expiration ou de quota, l'erreur est [`ErreurFournisseur::Indisponible`] et le
//!   cœur répond « sans modèle » ; ce crate ne réessaie pas et n'appelle aucun autre fournisseur ;
//! * **la clé vient de l'environnement d'exploitation** (`ENT_IA_MISTRAL_API_KEY`), jamais de la base, jamais du code ;
//!   `Debug` la masque ; aucune erreur ni trace ne reprend le corps d'une réponse ni d'une demande ;
//! * **mesure** : chaque réponse rend les jetons d'entrée et de sortie, pour le journal et les plafonds (CH11).

pub mod mistral;

use std::future::Future;
use std::pin::Pin;

use thiserror::Error;

/// Rôle d'un message de la conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Systeme,
    Utilisateur,
    Assistant,
}

impl Role {
    pub(crate) fn code(self) -> &'static str {
        match self {
            Role::Systeme => "system",
            Role::Utilisateur => "user",
            Role::Assistant => "assistant",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct MessageIa {
    pub role: Role,
    pub contenu: String,
}

// Le contenu peut porter des données d'élèves : jamais dans `Debug`.
impl std::fmt::Debug for MessageIa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MessageIa")
            .field("role", &self.role)
            .field(
                "contenu",
                &format_args!("[{} car.]", self.contenu.chars().count()),
            )
            .finish()
    }
}

/// Demande de complétion, déjà minimisée et autorisée par le cœur IA.
#[derive(Debug, Clone)]
pub struct DemandeIa {
    pub messages: Vec<MessageIa>,
    /// 0.0 à 1.0 ; absent = valeur par défaut du fournisseur.
    pub temperature: Option<f32>,
    /// Plafond de jetons en sortie (borné par [`mistral::MAX_JETONS_SORTIE`]).
    pub max_jetons_sortie: u32,
}

/// Réponse d'un modèle avec sa mesure.
#[derive(Clone, PartialEq, Eq)]
pub struct ReponseIa {
    pub texte: String,
    pub modele: String,
    pub jetons_entree: u32,
    pub jetons_sortie: u32,
    /// `stop`, `length`, … tel que rendu par le fournisseur.
    pub motif_arret: String,
}

impl std::fmt::Debug for ReponseIa {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ReponseIa")
            .field(
                "texte",
                &format_args!("[{} car.]", self.texte.chars().count()),
            )
            .field("modele", &self.modele)
            .field("jetons_entree", &self.jetons_entree)
            .field("jetons_sortie", &self.jetons_sortie)
            .field("motif_arret", &self.motif_arret)
            .finish()
    }
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ErreurFournisseur {
    /// Clé ou modèle absents : le fournisseur n'est pas branché.
    #[error("fournisseur IA non configuré")]
    NonConfigure,
    /// Demande refusée avant tout envoi (vide, trop grande, paramètre hors bornes).
    #[error("demande IA invalide : {0}")]
    DemandeInvalide(&'static str),
    /// Panne, expiration, quota, authentification refusée, réponse illisible : le cœur répond « sans modèle ».
    /// **Aucun repli vers un autre fournisseur** (R-CH21).
    #[error("fournisseur IA indisponible ({0})")]
    Indisponible(&'static str),
}

/// Un fournisseur de modèle. Le cœur IA n'en connaît que ce contrat.
pub trait FournisseurIa: Send + Sync {
    /// Code stable inscrit dans la liste blanche et dans le journal (`mistral`).
    fn code(&self) -> &'static str;

    fn completer<'a>(
        &'a self,
        demande: &'a DemandeIa,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseIa, ErreurFournisseur>> + Send + 'a>>;
}

/// Codes de fournisseurs autorisés (liste blanche du code, CH0 : `fournisseur_code` ∈ cette constante).
pub const FOURNISSEURS_AUTORISES: [&str; 1] = ["mistral"];
