//! Socle 30 (assistant IA), lot CH5b : incidents d'accès à une conversation (migration 2609, R-CH12).
//!
//! Une conversation n'appartient qu'à son auteur. Pour un incident grave, **une personne ouvre, une autre valide** (jamais la même, jamais
//! l'auteur de la conversation) ; l'accès au contenu dure alors 7 jours au plus, chaque lecture est journalisée sans contenu, l'auteur peut
//! voir qu'un incident le concerne, et la conversation est **gelée** (ni purge à l'échéance, ni effacement par son auteur) jusqu'à la clôture.
//! Droit exigé : `ia.journal.lire` (administration, direction), relu à chaque appel. Aucun texte libre : le motif est d'une liste fermée.

use crate::champs_chiffres::ChampsSensibles;
use crate::ia_conversations::{ConversationComplete, ConversationResume, MessageConversation};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use uuid::Uuid;

/// Durée de l'accès accordé après validation (jours).
pub const ACCES_JOURS: i64 = 7;
pub const MOTIFS_INCIDENT: &[&str] = &[
    "fuite_donnees",
    "contenu_illicite",
    "signalement_personne",
    "enquete_interne",
    "autre",
];

#[derive(Debug, Clone)]
pub struct IncidentVu {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub motif: String,
    pub etat: String,
    pub ouvert_par: Uuid,
    pub ouvert_le: DateTime<Utc>,
    pub decide_par: Option<Uuid>,
    pub decide_le: Option<DateTime<Utc>>,
    pub acces_jusqu_au: Option<DateTime<Utc>>,
    pub clos_le: Option<DateTime<Utc>>,
}

/// Ce que l'auteur de la conversation voit : qu'un incident existe, son motif et son état. Jamais qui l'a ouvert.
#[derive(Debug, Clone)]
pub struct IncidentPourAuteur {
    pub id: Uuid,
    pub conversation_id: Uuid,
    pub motif: String,
    pub etat: String,
    pub ouvert_le: DateTime<Utc>,
    pub acces_jusqu_au: Option<DateTime<Utc>>,
}

type LigneIncident = (
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    DateTime<Utc>,
    Option<Uuid>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
    Option<DateTime<Utc>>,
);

const COLONNES: &str =
    "id, conversation_id, motif, etat, ouvert_par, ouvert_le, decide_par, decide_le, acces_jusqu_au, clos_le";

fn vue(l: LigneIncident) -> IncidentVu {
    IncidentVu {
        id: l.0,
        conversation_id: l.1,
        motif: l.2,
        etat: l.3,
        ouvert_par: l.4,
        ouvert_le: l.5,
        decide_par: l.6,
        decide_le: l.7,
        acces_jusqu_au: l.8,
        clos_le: l.9,
    }
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn scelle<T>(r: Result<T, domain_eleve::DomainError>) -> Result<T, EntDbError> {
    r.map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))
}

impl PgEnt {
    async fn ia_incident_droit(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaJournalLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Ouvre un incident sur une conversation (existante, d'une autre personne que l'ouvreur). Aucun accès au contenu avant validation.
    pub async fn ia_incident_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        conversation: Uuid,
        motif: &str,
    ) -> Result<Uuid, EntDbError> {
        self.ia_incident_droit(etab, acteur, role).await?;
        if !MOTIFS_INCIDENT.contains(&motif) {
            return Err(refus("motif d'incident inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let proprio: Option<Uuid> = sqlx::query_scalar(
            "SELECT proprietaire_user_id FROM ent_ia_conversation WHERE etablissement_id = $1 AND id = $2 AND effacer_apres > now() FOR UPDATE",
        )
        .bind(etab)
        .bind(conversation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(proprio) = proprio else {
            return Err(introuvable());
        };
        if proprio == acteur {
            return Err(refus(
                "on n'ouvre pas d'incident sur sa propre conversation",
            ));
        }
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_ia_incident (id, etablissement_id, conversation_id, proprietaire_user_id, motif, ouvert_par) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(conversation)
        .bind(proprio)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await;
        match r {
            Ok(_) => {}
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                return Err(EntDbError::ConflitDossier(
                    "un incident est déjà en cours sur cette conversation",
                ));
            }
            Err(e) => return Err(db(e)),
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Une **autre** personne valide (accès 7 jours) ou refuse. Ni l'ouvreur, ni l'auteur de la conversation.
    pub async fn ia_incident_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident: Uuid,
        valider: bool,
    ) -> Result<IncidentVu, EntDbError> {
        self.ia_incident_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT ouvert_par, proprietaire_user_id, etat FROM ent_ia_incident WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(incident)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((ouvert_par, proprio, etat)) = l else {
            return Err(introuvable());
        };
        if etat != "ouvert" {
            return Err(EntDbError::ConflitDossier("incident déjà décidé ou clos"));
        }
        if crate::individu::meme_individu(&mut tx, etab, ouvert_par, acteur).await?
            || crate::individu::meme_individu(&mut tx, etab, proprio, acteur).await?
        {
            return Err(EntDbError::Forbidden);
        }
        let sql = if valider {
            format!(
                "UPDATE ent_ia_incident SET etat = 'valide', decide_par = $3, decide_le = now(), acces_jusqu_au = now() + make_interval(days => {ACCES_JOURS}) \
                 WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
            )
        } else {
            format!(
                "UPDATE ent_ia_incident SET etat = 'refuse', decide_par = $3, decide_le = now() \
                 WHERE etablissement_id = $1 AND id = $2 RETURNING {COLONNES}"
            )
        };
        let l: LigneIncident = sqlx::query_as(&sql)
            .bind(etab)
            .bind(incident)
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(vue(l))
    }

    /// Clôt un incident (ouvert, validé) : l'accès cesse et la conversation n'est plus gelée.
    pub async fn ia_incident_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident: Uuid,
    ) -> Result<(), EntDbError> {
        self.ia_incident_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // L'auteur de la conversation (même sous un autre compte) ne lève pas lui-même le gel de l'incident qui le vise.
        let proprio: Option<Uuid> = sqlx::query_scalar(
            "SELECT proprietaire_user_id FROM ent_ia_incident WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(incident)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(proprio) = proprio else {
            return Err(introuvable());
        };
        if crate::individu::meme_individu(&mut tx, etab, proprio, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        let n = sqlx::query(
            "UPDATE ent_ia_incident SET etat = 'clos', clos_par = $3, clos_le = now() \
             WHERE etablissement_id = $1 AND id = $2 AND etat IN ('ouvert', 'valide')",
        )
        .bind(etab)
        .bind(incident)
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

    /// Lit le contenu de la conversation d'un incident **validé**, dans la fenêtre de 7 jours ; la lecture est journalisée (qui, quand).
    pub async fn ia_incident_lire_conversation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        incident: Uuid,
    ) -> Result<ConversationComplete, EntDbError> {
        self.ia_incident_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let conv: Option<Uuid> = sqlx::query_scalar(
            "SELECT conversation_id FROM ent_ia_incident WHERE etablissement_id = $1 AND id = $2 AND etat = 'valide' \
             AND acces_jusqu_au > now() AND proprietaire_user_id <> $3",
        )
        .bind(etab)
        .bind(incident)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(conv) = conv else {
            return Err(EntDbError::Forbidden);
        };
        sqlx::query("INSERT INTO ent_ia_incident_acces (etablissement_id, incident_id, user_id) VALUES ($1,$2,$3)")
            .bind(etab)
            .bind(incident)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let l: Option<(Option<Uuid>, String, DateTime<Utc>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT eleve_id, titre, cree_le, maj_le, effacer_apres FROM ent_ia_conversation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conv)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((eleve_id, titre, cree_le, maj_le, effacer_apres)) = l else {
            return Err(introuvable());
        };
        let m: Vec<(Uuid, i32, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, rang, auteur, contenu, cree_le FROM ent_ia_message WHERE etablissement_id = $1 AND conversation_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(conv)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let c = ChampsSensibles::depuis_env();
        let mut messages = Vec::with_capacity(m.len());
        for (mid, rang, auteur, contenu, cree) in m {
            messages.push(MessageConversation {
                rang,
                auteur,
                contenu: scelle(c.ouvrir("ent_ia_message", "contenu", mid, &contenu))?,
                cree_le: cree,
            });
        }
        Ok(ConversationComplete {
            resume: ConversationResume {
                id: conv,
                eleve_id,
                titre: scelle(c.ouvrir("ent_ia_conversation", "titre", conv, &titre))?,
                cree_le,
                maj_le,
                effacer_apres,
            },
            messages,
        })
    }

    /// Les incidents de l'établissement (plus récents d'abord), sans contenu.
    pub async fn ia_incidents_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IncidentVu>, EntDbError> {
        self.ia_incident_droit(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneIncident> = sqlx::query_as(&format!(
            "SELECT {COLONNES} FROM ent_ia_incident WHERE etablissement_id = $1 ORDER BY ouvert_le DESC LIMIT 200"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vue).collect())
    }

    /// Les incidents qui concernent **mes** conversations (l'auteur est informé), sans qui les a ouverts ni leur contenu.
    pub async fn ia_incidents_me_concernant(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<IncidentPourAuteur>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, String, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, conversation_id, motif, etat, ouvert_le, acces_jusqu_au FROM ent_ia_incident \
             WHERE etablissement_id = $1 AND proprietaire_user_id = $2 AND etat <> 'refuse' ORDER BY ouvert_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, conversation_id, motif, etat, ouvert_le, acces_jusqu_au)| {
                    IncidentPourAuteur {
                        id,
                        conversation_id,
                        motif,
                        etat,
                        ouvert_le,
                        acces_jusqu_au,
                    }
                },
            )
            .collect())
    }
}
