//! Socle 30 (assistant IA), lot CH10 : retours des utilisateurs sur une réponse (migration 2608).
//!
//! Liste fermée, **jamais de texte libre** : un retour ne transmet donc ni contenu de réponse ni donnée d'élève, et n'est jamais envoyé à un
//! fournisseur (R-CH22). On ne peut donner un retour que sur **sa propre** demande (ligne du journal dont on est l'acteur) ; un second retour
//! sur la même demande remplace le premier. La synthèse par tâche est réservée à `ia.journal.lire`.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use uuid::Uuid;

pub const MOTIFS: [&str; 6] = [
    "inexact",
    "incomplet",
    "ton",
    "inutilisable",
    "sensible",
    "autre",
];

/// Valide un retour : « utile » sans motif ; « pas utile » avec un motif de la liste ou sans.
pub fn valider_retour(utile: bool, motif: Option<&str>) -> Result<(), EntDbError> {
    match (utile, motif) {
        (true, Some(_)) => Err(refus("un retour « utile » n'a pas de motif")),
        (false, Some(m)) if !MOTIFS.contains(&m) => Err(refus("motif inconnu")),
        _ => Ok(()),
    }
}

/// Synthèse d'une tâche : nombre de retours utiles, pas utiles, et dont le motif est « sensible » (à examiner).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SyntheseRetours {
    pub tache_code: String,
    pub utiles: i64,
    pub pas_utiles: i64,
    pub sensibles: i64,
}

impl PgEnt {
    /// Donne (ou remplace) mon retour sur une de mes demandes.
    pub async fn ia_retour_poser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        journal_id: Uuid,
        utile: bool,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        valider_retour(utile, motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let tache: Option<String> = sqlx::query_scalar(
            "SELECT tache_code FROM ent_ia_journal WHERE etablissement_id = $1 AND id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(journal_id)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(tache) = tache else {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        };
        sqlx::query(
            "INSERT INTO ent_ia_retour (id, etablissement_id, user_id, journal_id, tache_code, appreciation, motif) VALUES ($1,$2,$3,$4,$5,$6,$7) \
             ON CONFLICT (etablissement_id, user_id, journal_id) DO UPDATE SET appreciation = EXCLUDED.appreciation, motif = EXCLUDED.motif, cree_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(acteur)
        .bind(journal_id)
        .bind(&tache)
        .bind(if utile { "utile" } else { "pas_utile" })
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // AST-209 : un contenu sensible signalé met la fonction en observation, si l'établissement a gardé l'automatisme.
        if motif == Some("sensible")
            && crate::ia_repo::lire_reglage(&mut tx, etab, false).await?.observation_automatique
            && crate::ia_observation::inscrire(&mut tx, etab, &tache, "signalement", acteur).await?
        {
            self.ia_observation_prevenir(&mut tx, etab, &tache, journal_id).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Synthèse des retours par tâche (`ia.journal.lire`) : des comptes, jamais d'identité ni de contenu.
    pub async fn ia_retours_synthese(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SyntheseRetours>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaJournalLire)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<SyntheseRetours> = sqlx::query_as(
            "SELECT tache_code, count(*) FILTER (WHERE appreciation = 'utile') AS utiles, \
             count(*) FILTER (WHERE appreciation = 'pas_utile') AS pas_utiles, count(*) FILTER (WHERE motif = 'sensible') AS sensibles \
             FROM ent_ia_retour WHERE etablissement_id = $1 GROUP BY tache_code ORDER BY tache_code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retour_liste_fermee() {
        assert!(valider_retour(true, None).is_ok());
        assert!(valider_retour(true, Some("ton")).is_err());
        assert!(valider_retour(false, None).is_ok());
        assert!(valider_retour(false, Some("inexact")).is_ok());
        assert!(valider_retour(false, Some("texte libre ici")).is_err());
    }
}
