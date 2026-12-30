//! Messagerie : cartes d'action (MSG-116, §18) et réponse d'absence (§11.2, CM-39).
//!
//! * Une **carte d'action** est un raccourci joint par le personnel à son propre message : justifier une absence,
//!   répondre à un formulaire, signer, prendre rendez-vous, voir une facture. Elle ne porte que sa nature et
//!   n'exécute rien : l'écran visé revérifie les droits de la personne qui l'ouvre.
//! * La **réponse d'absence** dit à qui lit le fil que la personne de l'établissement avec qui il échange est
//!   absente, et jusqu'à quand. **Jamais le motif** (R-AP1). Une absence seulement signalée, refusée ou annulée ne
//!   produit rien (R-AP46) ; l'identité restreinte d'un agent (cas P35) n'est pas révélée aux familles.

use chrono::NaiveDate;
use ent_auth::Role;
use serde::Serialize;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;

/// Natures de carte d'action (mêmes codes que la contrainte SQL).
pub const NATURES_CARTE: [&str; 5] = [
    "justifier_absence",
    "formulaire",
    "signature",
    "rendez_vous",
    "facture",
];

#[derive(Debug, Clone, Serialize, PartialEq, Eq, sqlx::FromRow)]
pub struct CarteAction {
    pub message_id: Uuid,
    pub nature: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, sqlx::FromRow)]
pub struct AbsentDuFil {
    pub nom: String,
    pub jusqu_au: NaiveDate,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ContexteFil {
    pub cartes: Vec<CarteAction>,
    pub absents: Vec<AbsentDuFil>,
}

impl PgEnt {
    /// Cartes d'action du fil et personnes de l'établissement absentes en ce moment. Mêmes droits que la lecture du fil.
    pub async fn contexte_du_fil_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        fil_id: Uuid,
    ) -> Result<ContexteFil, EntDbError> {
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if !self.peut_lire_fil(etab, user, role, &fil).await? {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        let personnel = Role::parse(role).is_some_and(|r| r.is_staff());
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cartes: Vec<CarteAction> = sqlx::query_as(
            // Message retiré : ses raccourcis disparaissent avec lui. Conversation « à part » : les messages y sont des
            // copies, elles gardent les raccourcis posés avant la séparation (jamais ceux posés ensuite de l'autre côté).
            "SELECT m.id AS message_id, c.nature FROM ent_msg m
               JOIN ent_msg_fil f ON f.etablissement_id = m.etablissement_id AND f.id = m.fil_id
               JOIN ent_msg_carte_action c ON c.etablissement_id = m.etablissement_id
                AND (c.message_id = m.id OR (c.message_id = m.copie_de AND c.cree_le <= f.reprise_m1_le))
              WHERE m.etablissement_id = $1 AND m.fil_id = $2 AND m.retire_le IS NULL
              GROUP BY m.id, c.nature ORDER BY min(c.cree_le), c.nature",
        )
        .bind(etab)
        .bind(fil_id)
        .fetch_all(&mut *tx)
        .await?;
        let absents: Vec<AbsentDuFil> = sqlx::query_as(
            "SELECT COALESCE(ag.nom_affiche_familles,
                             CASE pe.civilite WHEN 'mme' THEN 'Mme ' WHEN 'm' THEN 'M. ' ELSE '' END || pe.nom) AS nom,
                    max(((ab.fin - interval '1 second') AT TIME ZONE 'Europe/Paris')::date) AS jusqu_au
               FROM ent_msg_participant p
               JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
               JOIN ent_agent ag ON ag.etablissement_id = p.etablissement_id AND ag.personne_id = p.personne_id
               JOIN ent_absp_absence ab ON ab.etablissement_id = ag.etablissement_id AND ab.agent_id = ag.id
              WHERE p.etablissement_id = $1 AND p.fil_id = $2 AND p.cote = 'etablissement'
                AND p.au IS NULL AND p.suspendu_le IS NULL
                AND pe.user_id IS DISTINCT FROM $3
                AND ($4 OR NOT ag.identite_restreinte)
                AND ab.etat NOT IN ('signalee', 'refusee', 'annulee')
                AND ab.debut <= now() AND ab.fin > now()
              GROUP BY 1 ORDER BY 1",
        )
        .bind(etab)
        .bind(fil_id)
        .bind(user)
        .bind(personnel)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(ContexteFil { cartes, absents })
    }

    /// Joint une carte d'action à **son propre** message. Personnel autorisé à écrire dans le fil ; sans effet si la
    /// même carte est déjà jointe.
    pub async fn ajouter_carte_action_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        message_id: Uuid,
        nature: &str,
    ) -> Result<(), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        if !NATURES_CARTE.contains(&nature) {
            return Err(EntDbError::Refus(
                crate::service::RefusMetier::Invalide,
                "nature de carte inconnue",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let message: Option<(Uuid, Uuid, bool, bool)> = sqlx::query_as(
            "SELECT fil_id, auteur_user_id, coalesce(remise_prevue_le > now(), false), retire_le IS NOT NULL
               FROM ent_msg WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(message_id)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let (fil_id, auteur, differe, retire) =
            message.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let fil = self
            .messages
            .get_fil(etab, fil_id)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if !self.peut_lire_fil(etab, user, role, &fil).await? {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        if auteur != user || !self.peut_ecrire_fil(etab, user, role, &fil).await? {
            return Err(EntDbError::Forbidden);
        }
        // Un message différé non remis n'a pas de carte : son annulation doit rester possible.
        if differe {
            return Err(EntDbError::ConflitDossier(
                "ce message n'est pas encore remis : joignez le raccourci après sa remise",
            ));
        }
        if retire {
            return Err(EntDbError::ConflitDossier("ce message a été retiré"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_msg_carte_action
                 (id, etablissement_id, message_id, nature, ajoutee_par_user_id)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (message_id, nature) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(message_id)
        .bind(nature)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
