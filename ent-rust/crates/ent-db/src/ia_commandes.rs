//! Socle 30 (assistant IA), lot CH7a : les premières commandes concrètes branchées sur la confirmation (`CommandeIa`).
//!
//! **`message.envoyer_brouillon`** (socle 16, N3, irréversible) : l'assistant rédige un message à partir de la consigne de la personne ; le
//! texte est enregistré comme **brouillon de messagerie** (socle 16, strictement personnel), puis une carte de confirmation montre
//! l'aperçu écrit par le serveur. À la confirmation, l'envoi passe par **le service de l'écran** (`envoyer_brouillon_for_actor` : plage
//! calme, matrice de messagerie, droits de lecture du fil) ; l'assistant n'a jamais plus de droits que la personne.
//!
//! Le texte du message ne voyage pas dans les paramètres de la carte (ils sont courts et fermés) : le seul paramètre est l'identifiant du
//! brouillon de messagerie. L'empreinte de la carte contient la date de dernière modification du brouillon : s'il a été modifié depuis
//! l'aperçu, la confirmation est refusée et un nouvel aperçu est proposé (re-simulation).
//!
//! Atomicité : l'envoi de la messagerie ouvre ses propres transactions. Si la validation finale échouait après l'envoi, le brouillon de
//! messagerie est déjà supprimé : un rejeu échoue en « introuvable », il ne renvoie jamais le message deux fois.

use std::sync::Arc;

use crate::brouillons::{NouveauBrouillon, OrigineBrouillon};
use crate::ia_confirmation::{CommandeIa, Futur, Simulation};
use crate::internat_nuit::db;
use crate::msg_m4::{BrouillonSaisie, BrouillonVu};
use crate::service::{EntDbError, PgEnt};
use domain_eleve::brouillon::{Parametre, Valeur};
use domain_eleve::DomainError;
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

pub const COMMANDE_MESSAGE_ENVOYER: &str = "message.envoyer_brouillon";
const PARAM_BROUILLON: &str = "brouillon_id";
/// Longueur du début du message montré dans l'aperçu (le texte entier reste lisible dans la messagerie, brouillon).
const APERCU_CORPS_MAX: usize = 1500;

/// Cible d'un message préparé : une réponse dans un fil, ou un premier message à propos d'un élève.
#[derive(Debug, Clone, Copy)]
pub enum CibleMessage {
    Fil(Uuid),
    Eleve(Uuid),
}

fn apercu(b: &BrouillonVu) -> String {
    let debut: String = b.corps.chars().take(APERCU_CORPS_MAX).collect();
    let suite = if b.corps.chars().count() > APERCU_CORPS_MAX {
        "…"
    } else {
        ""
    };
    let cible = if b.fil_id.is_some() {
        "Réponse dans un fil existant".to_string()
    } else {
        format!("Nouveau message — objet : {}", b.sujet)
    };
    format!("{cible}\n\n{debut}{suite}\n\nUn message envoyé ne se reprend pas.")
}

fn etat_simule(b: &BrouillonVu) -> String {
    format!(
        "brouillon:{}:{}:{}",
        b.id,
        b.maj_le.timestamp_micros(),
        b.corps.chars().count()
    )
}

fn id_brouillon(parametres: &[Parametre]) -> Result<Uuid, EntDbError> {
    parametres
        .iter()
        .find(|p| p.nom == PARAM_BROUILLON)
        .and_then(|p| match p.valeur {
            Valeur::Uuid(u) => Some(u),
            _ => None,
        })
        .ok_or(EntDbError::SaisieInvalide("brouillon de message manquant"))
}

async fn lire_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    id: Uuid,
) -> Result<BrouillonVu, EntDbError> {
    sqlx::query_as::<_, BrouillonVu>(
        "SELECT id, fil_id, eleve_id, sujet, corps, maj_le FROM ent_msg_brouillon
          WHERE etablissement_id = $1 AND id = $2 AND auteur_user_id = $3 AND expire_le > now()",
    )
    .bind(etab)
    .bind(id)
    .bind(acteur)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or(EntDbError::Domain(DomainError::NotFound))
}

/// `message.envoyer_brouillon`.
pub struct EnvoyerBrouillonMessage {
    ent: Arc<PgEnt>,
}

impl EnvoyerBrouillonMessage {
    pub fn new(ent: Arc<PgEnt>) -> Self {
        Self { ent }
    }
}

impl CommandeIa for EnvoyerBrouillonMessage {
    fn code(&self) -> &'static str {
        COMMANDE_MESSAGE_ENVOYER
    }
    fn droit(&self) -> Action {
        Action::IaUtiliser
    }
    fn simuler<'a>(
        &'a self,
        conn: &'a mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        parametres: &'a [Parametre],
    ) -> Futur<'a, Simulation> {
        Box::pin(async move {
            let b = lire_brouillon(conn, etab, acteur, id_brouillon(parametres)?).await?;
            Ok(Simulation {
                etat_simule: etat_simule(&b),
                apercu_texte: apercu(&b),
            })
        })
    }
    fn executer<'a>(
        &'a self,
        _conn: &'a mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &'a str,
        parametres: &'a [Parametre],
        _retenus: &'a [(String, Uuid)],
        _origine: &'a str,
        _cle_idempotence: Uuid,
    ) -> Futur<'a, ()> {
        Box::pin(async move {
            let id = id_brouillon(parametres)?;
            self.ent
                .envoyer_brouillon_for_actor(etab, acteur, role, id)
                .await?;
            Ok(())
        })
    }
}

impl PgEnt {
    /// Enregistre le texte rédigé comme brouillon de messagerie de la personne (mêmes contrôles d'accès que l'écran), puis crée la carte
    /// de confirmation `message.envoyer_brouillon` (N3). Rend l'identifiant de la **carte**.
    #[allow(clippy::too_many_arguments)]
    pub async fn ia_message_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cible: CibleMessage,
        sujet: &str,
        corps: &str,
        conversation_id: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        let (fil_id, eleve_id) = match cible {
            CibleMessage::Fil(f) => (Some(f), None),
            CibleMessage::Eleve(e) => (None, Some(e)),
        };
        let brouillon = self
            .enregistrer_brouillon_for_actor(
                etab,
                acteur,
                role,
                BrouillonSaisie {
                    id: None,
                    fil_id,
                    eleve_id,
                    sujet: sujet.to_string(),
                    corps: corps.to_string(),
                },
            )
            .await?;
        let vu = self
            .lister_brouillons_for_actor(etab, acteur)
            .await?
            .into_iter()
            .find(|b| b.id == brouillon)
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        self.brouillon_creer(
            etab,
            NouveauBrouillon {
                origine: OrigineBrouillon::Assistant,
                commande_code: COMMANDE_MESSAGE_ENVOYER.to_string(),
                auteur_user_id: Some(acteur),
                destinataire: None,
                regle_execution_id: None,
                conversation_id,
                niveau: "N3".to_string(),
                apercu_texte: apercu(&vu),
                commentaire_ia: None,
                parametres: vec![Parametre {
                    nom: PARAM_BROUILLON.to_string(),
                    valeur: Valeur::Uuid(brouillon),
                }],
                elements: vec![],
                etat_simule: etat_simule(&vu),
                validite_minutes: Some(60),
                session_creation_id: None,
            },
        )
        .await
    }
}
