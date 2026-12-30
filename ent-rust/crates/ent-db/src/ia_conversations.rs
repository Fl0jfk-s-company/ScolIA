//! Socle 30 (assistant IA), lot CH5a : conversations, préférences et formation (migrations 2606 et 2607).
//!
//! - **Propriétaire seul** : chaque requête filtre sur le propriétaire ; une conversation d'autrui répond « introuvable » (jamais « interdit »,
//!   pour ne pas révéler son existence). La direction ne lit pas le contenu (R-CH12).
//! - **Texte scellé** (titre et messages, `champs_chiffres.rs`) : sans clé, tout échoue (fail-closed).
//! - **L'historique n'est jamais reçu du client** (R-CH11) : [`PgEnt::ia_conversation_lire`] relit la base.
//! - **Effacement à l'échéance** : [`PgEnt::ia_conversations_purger`], rejouée au démarrage et par le planificateur ; l'échéance est
//!   `création + conservation_jours` de l'établissement (30 jours au plus, borné par la base).
//! - Usage = droit `ia.utiliser` **et** assistant activé dans l'établissement ; formation exigée si l'établissement l'a demandée.

use crate::champs_chiffres::ChampsSensibles;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use uuid::Uuid;

/// Nombre de messages d'une conversation (borne dure, protège la base et la fenêtre de contexte).
pub const MESSAGES_PAR_CONVERSATION_MAX: i32 = 200;
/// Longueur maximale d'un message, en caractères.
pub const MESSAGE_LONGUEUR_MAX: usize = 4000;
/// Version courante du support de formation (art. 4 du règlement européen sur l'IA).
pub const VERSION_SUPPORT_FORMATION: i32 = 1;
/// États d'incident qui gèlent l'effacement d'une conversation (R-CH12).
const ETATS_GEL: &str = "'ouvert', 'valide'";
const TABLE_CONV: &str = "ent_ia_conversation";
const TABLE_MSG: &str = "ent_ia_message";
/// Tours d'historique renvoyés au modèle, au plus (30 §21.3).
const TOURS_AU_MODELE_MAX: i64 = 6;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn champs() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

fn scelle<T>(r: Result<T, domain_eleve::DomainError>) -> Result<T, EntDbError> {
    r.map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))
}

/// Auteur d'un message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuteurMessage {
    Personne,
    Assistant,
}

impl AuteurMessage {
    pub fn code(self) -> &'static str {
        match self {
            Self::Personne => "personne",
            Self::Assistant => "assistant",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ConversationResume {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub titre: String,
    pub cree_le: DateTime<Utc>,
    pub maj_le: DateTime<Utc>,
    pub effacer_apres: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct MessageConversation {
    pub rang: i32,
    pub auteur: String,
    pub contenu: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct ConversationComplete {
    pub resume: ConversationResume,
    pub messages: Vec<MessageConversation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreferenceIa {
    pub ton: String,
    pub langue: String,
}

impl Default for PreferenceIa {
    fn default() -> Self {
        Self {
            ton: "neutre".into(),
            langue: "fr".into(),
        }
    }
}

/// Valide une préférence (listes fermées, pas de texte libre : aucune mémoire de faits, R-CH9).
pub fn valider_preference(p: &PreferenceIa) -> Result<(), EntDbError> {
    if !matches!(p.ton.as_str(), "neutre" | "court" | "detaille") {
        return Err(refus("ton inconnu"));
    }
    let l = p.langue.as_bytes();
    if !(2..=3).contains(&l.len()) || !l.iter().all(u8::is_ascii_lowercase) {
        return Err(refus("langue inconnue"));
    }
    Ok(())
}

/// Valide le texte d'un message : non vide, borné.
pub fn valider_message(texte: &str) -> Result<(), EntDbError> {
    let t = texte.trim();
    if t.is_empty() {
        return Err(refus("message vide"));
    }
    if t.chars().count() > MESSAGE_LONGUEUR_MAX {
        return Err(refus("message trop long"));
    }
    Ok(())
}

/// Échéance d'effacement : création + durée de conservation, bornée à 30 jours (et au moins un jour).
pub fn echeance(cree: DateTime<Utc>, conservation_jours: u8) -> DateTime<Utc> {
    cree + Duration::days(i64::from(conservation_jours.clamp(1, 30)))
}

impl PgEnt {
    /// Droit d'usage : `ia.utiliser`, assistant activé, formation suivie si l'établissement l'exige. Renvoie la durée de conservation.
    async fn ia_conv_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<u8, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let r = self.ia_reglage(etab, acteur, role).await?;
        if !r.actif {
            return Err(EntDbError::Forbidden);
        }
        if r.formation_obligatoire {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_ia_formation WHERE etablissement_id = $1 AND user_id = $2 AND version_support >= $3)",
            )
            .bind(etab)
            .bind(acteur)
            .bind(VERSION_SUPPORT_FORMATION)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            if !ok {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(r.conservation_jours)
    }

    /// La formation est-elle exigée par l'établissement et pas encore suivie par cette personne ?
    pub async fn ia_formation_a_suivre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        let r = self.ia_reglage(etab, acteur, role).await?;
        if !(r.actif && r.formation_obligatoire) {
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ia_formation WHERE etablissement_id = $1 AND user_id = $2 AND version_support >= $3)",
        )
        .bind(etab)
        .bind(acteur)
        .bind(VERSION_SUPPORT_FORMATION)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(!ok)
    }

    /// Ouvre une conversation (éventuellement sur un élève : une conversation = un élève, R-CH8).
    pub async fn ia_conversation_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
        titre: &str,
    ) -> Result<Uuid, EntDbError> {
        let jours = self.ia_conv_exiger(etab, acteur, role).await?;
        if titre.chars().count() > 120 {
            return Err(refus("titre trop long"));
        }
        let id = Uuid::new_v4();
        let cree = Utc::now();
        let titre_scelle = scelle(champs().sceller(TABLE_CONV, "titre", id, titre.trim()))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(e) = eleve_id {
            let existe: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !existe {
                return Err(introuvable());
            }
        }
        sqlx::query(
            "INSERT INTO ent_ia_conversation (id, etablissement_id, proprietaire_user_id, eleve_id, titre, cree_le, maj_le, effacer_apres) \
             VALUES ($1,$2,$3,$4,$5,$6,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(acteur)
        .bind(eleve_id)
        .bind(titre_scelle)
        .bind(cree)
        .bind(echeance(cree, jours))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Mes conversations, de la plus récente à la plus ancienne.
    pub async fn ia_conversations_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        limite: i64,
    ) -> Result<Vec<ConversationResume>, EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Uuid,
            Option<Uuid>,
            String,
            DateTime<Utc>,
            DateTime<Utc>,
            DateTime<Utc>,
        )> = sqlx::query_as(
            "SELECT id, eleve_id, titre, cree_le, maj_le, effacer_apres FROM ent_ia_conversation \
             WHERE etablissement_id = $1 AND proprietaire_user_id = $2 AND effacer_apres > now() \
             ORDER BY maj_le DESC, id DESC LIMIT $3",
        )
        .bind(etab)
        .bind(acteur)
        .bind(limite.clamp(1, 500))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let c = champs();
        l.into_iter()
            .map(|(id, eleve_id, titre, cree_le, maj_le, effacer_apres)| {
                Ok(ConversationResume {
                    id,
                    eleve_id,
                    titre: scelle(c.ouvrir(TABLE_CONV, "titre", id, &titre))?,
                    cree_le,
                    maj_le,
                    effacer_apres,
                })
            })
            .collect()
    }

    /// Relit une conversation **en base** (jamais depuis le client). Celle d'autrui, ou échue : « introuvable ».
    pub async fn ia_conversation_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conversation: Uuid,
    ) -> Result<ConversationComplete, EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Option<Uuid>, String, DateTime<Utc>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, eleve_id, titre, cree_le, maj_le, effacer_apres FROM ent_ia_conversation \
             WHERE etablissement_id = $1 AND id = $2 AND proprietaire_user_id = $3 AND effacer_apres > now()",
        )
        .bind(etab)
        .bind(conversation)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((id, eleve_id, titre, cree_le, maj_le, effacer_apres)) = l else {
            return Err(introuvable());
        };
        let m: Vec<(Uuid, i32, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, rang, auteur, contenu, cree_le FROM ent_ia_message \
             WHERE etablissement_id = $1 AND conversation_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let c = champs();
        let mut messages = Vec::with_capacity(m.len());
        for (mid, rang, auteur, contenu, cree) in m {
            messages.push(MessageConversation {
                rang,
                auteur,
                contenu: scelle(c.ouvrir(TABLE_MSG, "contenu", mid, &contenu))?,
                cree_le: cree,
            });
        }
        Ok(ConversationComplete {
            resume: ConversationResume {
                id,
                eleve_id,
                titre: scelle(c.ouvrir(TABLE_CONV, "titre", id, &titre))?,
                cree_le,
                maj_le,
                effacer_apres,
            },
            messages,
        })
    }

    /// Ajoute un message à **ma** conversation ; renvoie son rang. Borné à [`MESSAGES_PAR_CONVERSATION_MAX`].
    pub async fn ia_conversation_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conversation: Uuid,
        auteur: AuteurMessage,
        texte: &str,
    ) -> Result<i32, EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        valider_message(texte)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou de la conversation : deux ajouts simultanés ne prennent pas le même rang.
        let proprio: Option<(Uuid,)> = sqlx::query_as(
            "SELECT proprietaire_user_id FROM ent_ia_conversation WHERE etablissement_id = $1 AND id = $2 AND effacer_apres > now() FOR UPDATE",
        )
        .bind(etab)
        .bind(conversation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if proprio.map(|p| p.0) != Some(acteur) {
            return Err(introuvable());
        }
        let rang: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(rang), 0) + 1 FROM ent_ia_message WHERE etablissement_id = $1 AND conversation_id = $2",
        )
        .bind(etab)
        .bind(conversation)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if rang > MESSAGES_PAR_CONVERSATION_MAX {
            return Err(refus("conversation pleine : ouvrez-en une nouvelle"));
        }
        let mid = Uuid::new_v4();
        let scelle_txt = scelle(champs().sceller(TABLE_MSG, "contenu", mid, texte.trim()))?;
        sqlx::query(
            "INSERT INTO ent_ia_message (id, etablissement_id, conversation_id, rang, auteur, contenu) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(mid)
        .bind(etab)
        .bind(conversation)
        .bind(rang)
        .bind(auteur.code())
        .bind(scelle_txt)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_ia_conversation SET maj_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conversation)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rang)
    }

    /// Efface **ma** conversation (messages compris, par cascade). Celle d'autrui : « introuvable ».
    pub async fn ia_conversation_effacer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conversation: Uuid,
    ) -> Result<(), EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Conversation gelée par un incident en cours (R-CH12) : l'auteur ne l'efface pas.
        let gelee: bool = sqlx::query_scalar(&format!("SELECT EXISTS (SELECT 1 FROM ent_ia_incident WHERE etablissement_id = $1 AND conversation_id = $2 AND etat IN ({ETATS_GEL}))"))
            .bind(etab)
            .bind(conversation)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if gelee {
            return Err(EntDbError::ConflitDossier(
                "conversation conservée : un incident est en cours",
            ));
        }
        let n = sqlx::query(
            "DELETE FROM ent_ia_conversation WHERE etablissement_id = $1 AND id = $2 AND proprietaire_user_id = $3",
        )
        .bind(etab)
        .bind(conversation)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Marque les messages d'un tour **traité par le modèle** (les seuls qu'on pourra lui renvoyer comme historique).
    pub async fn ia_conversation_marquer_au_modele(
        &self,
        etab: Uuid,
        acteur: Uuid,
        conversation: Uuid,
        rangs: &[i32],
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_ia_message m SET au_modele = true FROM ent_ia_conversation c
              WHERE m.etablissement_id = $1 AND m.conversation_id = $2 AND m.rang = ANY($3)
                AND c.etablissement_id = m.etablissement_id AND c.id = m.conversation_id AND c.proprietaire_user_id = $4",
        )
        .bind(etab)
        .bind(conversation)
        .bind(rangs)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les derniers tours traités par le modèle ([`TOURS_AU_MODELE_MAX`] au plus), du plus ancien au plus récent : `(assistant, texte)`.
    pub async fn ia_conversation_historique_modele(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conversation: Uuid,
    ) -> Result<Vec<(bool, String)>, EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT m.id, m.auteur, m.contenu FROM ent_ia_message m
               JOIN ent_ia_conversation c ON c.etablissement_id = m.etablissement_id AND c.id = m.conversation_id
              WHERE m.etablissement_id = $1 AND m.conversation_id = $2 AND c.proprietaire_user_id = $3 AND m.au_modele
              ORDER BY m.rang DESC LIMIT $4",
        )
        .bind(etab)
        .bind(conversation)
        .bind(acteur)
        .bind(TOURS_AU_MODELE_MAX * 2)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let c = champs();
        l.into_iter()
            .rev()
            .map(|(id, auteur, contenu)| {
                Ok((
                    auteur == "assistant",
                    scelle(c.ouvrir(TABLE_MSG, "contenu", id, &contenu))?,
                ))
            })
            .collect()
    }

    /// Efface les conversations échues de **tous** les établissements (planificateur du serveur).
    pub async fn ia_conversations_purger_tous(&self) -> Result<u64, EntDbError> {
        let etabs = crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("ia_conversations_purge"),
        )
        .await
        .map_err(db)?;
        let mut n = 0;
        for etab in etabs {
            n += self.ia_conversations_purger(etab).await?;
        }
        Ok(n)
    }

    /// Efface les conversations échues de l'établissement (démarrage, planificateur). Renvoie leur nombre. Aucune autorisation de personne :
    /// routine d'exploitation, appelée par le serveur seul.
    pub async fn ia_conversations_purger(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(&format!("DELETE FROM ent_ia_conversation c WHERE c.etablissement_id = $1 AND c.effacer_apres <= now() \
             AND NOT EXISTS (SELECT 1 FROM ent_ia_incident i WHERE i.etablissement_id = c.etablissement_id AND i.conversation_id = c.id AND i.etat IN ({ETATS_GEL}))"))
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Mes préférences (valeurs par défaut sans ligne).
    pub async fn ia_preference_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<PreferenceIa, EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, String)> =
            sqlx::query_as("SELECT ton, langue FROM ent_ia_preference WHERE etablissement_id = $1 AND user_id = $2")
                .bind(etab)
                .bind(acteur)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.map(|(ton, langue)| PreferenceIa { ton, langue })
            .unwrap_or_default())
    }

    /// Pose mes préférences.
    pub async fn ia_preference_poser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: &PreferenceIa,
    ) -> Result<(), EntDbError> {
        self.ia_conv_exiger(etab, acteur, role).await?;
        valider_preference(p)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_ia_preference (etablissement_id, user_id, ton, langue) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET ton = EXCLUDED.ton, langue = EXCLUDED.langue, maj_le = now()",
        )
        .bind(etab)
        .bind(acteur)
        .bind(&p.ton)
        .bind(&p.langue)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Enregistre que j'ai suivi la formation (version courante du support). Hors porte de formation : sinon on ne pourrait jamais la suivre.
    pub async fn ia_formation_suivie(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_ia_formation (etablissement_id, user_id, version_support) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(acteur)
        .bind(VERSION_SUPPORT_FORMATION)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn echeance_bornee_a_trente_jours() {
        let t = Utc::now();
        assert_eq!(echeance(t, 30), t + Duration::days(30));
        assert_eq!(echeance(t, 200), t + Duration::days(30));
        assert_eq!(echeance(t, 0), t + Duration::days(1));
    }

    #[test]
    fn message_borne() {
        assert!(valider_message("   ").is_err());
        assert!(valider_message("bonjour").is_ok());
        assert!(valider_message(&"a".repeat(MESSAGE_LONGUEUR_MAX + 1)).is_err());
    }

    #[test]
    fn preference_listes_fermees() {
        assert!(valider_preference(&PreferenceIa::default()).is_ok());
        assert!(valider_preference(&PreferenceIa {
            ton: "bavard".into(),
            langue: "fr".into()
        })
        .is_err());
        assert!(valider_preference(&PreferenceIa {
            ton: "court".into(),
            langue: "FR".into()
        })
        .is_err());
        assert!(valider_preference(&PreferenceIa {
            ton: "court".into(),
            langue: "français".into()
        })
        .is_err());
    }
}
