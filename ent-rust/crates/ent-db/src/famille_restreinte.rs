//! Responsable visé par une interdiction (remise, visite, contact avec l'élève, communication) : règle d'établissement.
//!
//! Par défaut, il n'est **ni acteur ni lecteur** : aucune information nominative sur l'enfant ni sur l'autre parent. Seule
//! exception permanente, l'argent (ses propres factures et mandats, `ent_eleve_lien_actif`), et ses demandes RGPD, qui ont
//! leur propre circuit. La direction peut laisser au titulaire de l'autorité parentale la lecture des notes et des
//! bulletins ; jamais sous interdiction de communication ni sous ordonnance de protection (vues de la migration 6437).

use chrono::{DateTime, Utc};
use ent_auth::Action;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, sqlx::FromRow)]
pub struct ReglageResponsableInterdit {
    /// `false` (défaut) : rien. `true` : notes et bulletins, sauf interdiction de communication ou ordonnance de protection.
    pub lit_scolarite: bool,
    pub motif: Option<String>,
    pub modifie_le: Option<DateTime<Utc>>,
}

impl PgEnt {
    /// Réglage en vigueur : réservé à qui peut poser une interdiction (`remise.interdire`).
    pub async fn reglage_responsable_interdit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglageResponsableInterdit, EntDbError> {
        if !self
            .a_action_etablissement(etab, actor, role, Action::RemiseInterdire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query_as::<_, ReglageResponsableInterdit>(
            "SELECT restreint_lit_scolarite AS lit_scolarite, restreint_motif AS motif, restreint_le AS modifie_le
               FROM ent_etablissement_parametre WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(r.unwrap_or_default())
    }

    /// Règle ce qu'un titulaire interdit peut encore lire (`remise.interdire`). Ouvrir demande un motif ; chaque
    /// changement est écrit au journal avec son auteur.
    pub async fn definir_reglage_responsable_interdit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lit_scolarite: bool,
        motif: Option<&str>,
    ) -> Result<ReglageResponsableInterdit, EntDbError> {
        if !self
            .a_action_etablissement(etab, actor, role, Action::RemiseInterdire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(EntDbError::SaisieInvalide(
                "motif trop long (300 caractères au plus)",
            ));
        }
        if lit_scolarite && motif.is_none() {
            return Err(EntDbError::SaisieInvalide(
                "motif obligatoire pour ouvrir la lecture des notes",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_etablissement_parametre
                (etablissement_id, restreint_lit_scolarite, restreint_motif, restreint_par, restreint_le)
             VALUES ($1, $2, $3, $4, now())
             ON CONFLICT (etablissement_id) DO UPDATE
                SET restreint_lit_scolarite = EXCLUDED.restreint_lit_scolarite,
                    restreint_motif = EXCLUDED.restreint_motif,
                    restreint_par = EXCLUDED.restreint_par, restreint_le = now()",
        )
        .bind(etab)
        .bind(lit_scolarite)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload,
                                             visible_famille, actor_user_id, created_at)
             VALUES ($1, $2, NULL, 'dossier', 'reglage_responsable_interdit', $3, $4, false, $5, now())",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind("Lecture des notes par un responsable visé par une interdiction")
        .bind(json!({ "lit_scolarite": lit_scolarite }))
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.reglage_responsable_interdit_for_actor(etab, actor, role)
            .await
    }
}
