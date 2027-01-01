//! Socle 40, lot R9 : ce que la commission des menus examine (RES-241) et le signal « ne passe plus au self » (RES-225).

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct RemarqueRepas {
    pub id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub texte: String,
    pub suite: Option<String>,
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

impl PgEnt {
    /// Plaintes et propositions d'une période, pour préparer la commission.
    pub async fn repas_remarques_for_actor(&self, etab: Uuid, role: &str, du: NaiveDate, au: NaiveDate) -> Result<Vec<RemarqueRepas>, EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT id, jour, nature, texte, suite FROM ent_repas_remarque
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 ORDER BY jour DESC, cree_le DESC LIMIT 500",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn repas_remarque_noter_for_actor(&self, etab: Uuid, role: &str, acteur: Uuid, nature: &str, texte: &str) -> Result<Uuid, EntDbError> {
        Self::exiger_restauration(role)?;
        let texte = texte.trim();
        if !matches!(nature, "plainte" | "proposition") || !(3..=500).contains(&texte.chars().count()) {
            return Err(invalide("une remarque est une plainte ou une proposition de 3 à 500 caractères"));
        }
        let id = Uuid::new_v4();
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_repas_remarque (id, etablissement_id, jour, nature, texte, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(jour)
            .bind(nature)
            .bind(texte)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// La suite décidée en commission (vide : retirée).
    pub async fn repas_remarque_suite_for_actor(&self, etab: Uuid, role: &str, id: Uuid, suite: &str) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        let suite = suite.trim();
        if suite.chars().count() > 500 {
            return Err(invalide("500 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_repas_remarque SET suite = NULLIF($3, '') WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(suite)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(invalide("remarque introuvable"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Jours de repas manqués avant le signal au CPE (0 : désactivé, valeur de départ). Lire ou régler.
    pub async fn repas_signal_reglage_for_actor(&self, etab: Uuid, role: &str, acteur: Uuid, nouveau: Option<i16>) -> Result<i16, EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(j) = nouveau {
            if !(0..=15).contains(&j) {
                return Err(invalide("entre 0 et 15 jours"));
            }
            sqlx::query(
                "INSERT INTO ent_repas_signal_reglage (etablissement_id, jours, maj_par) VALUES ($1, $2, $3)
                 ON CONFLICT (etablissement_id) DO UPDATE SET jours = $2, maj_par = $3, maj_le = now()",
            )
            .bind(etab)
            .bind(j)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let j: Option<i16> = sqlx::query_scalar("SELECT jours FROM ent_repas_signal_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(j.unwrap_or(0))
    }

    /// Passage planifié : tous les établissements qui ont activé le signal. Idempotent (clé par élève et dernier passage).
    pub async fn repas_signal_cpe_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(self.pool(), crate::tenant_tx::ContexteSysteme::JobPlanifie("repas_signal_cpe"))
            .await
            .map_err(db)?
        {
            let jour = self.aujourdhui_etablissement(etab).await?;
            match self.repas_signaler_absents_au(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "signal restauration non posé pour un établissement"),
            }
        }
        Ok(total)
    }

    /// Demi-pensionnaires **présents en cours** les N derniers jours attendus (grille, self ouvert, pas de non-repas connu)
    /// et sans aucun passage, alors qu'ils passaient avant : information aux seuls CPE.
    pub async fn repas_signaler_absents_au(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jours: Option<i16> = sqlx::query_scalar("SELECT jours FROM ent_repas_signal_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some(jours) = jours.filter(|j| *j > 0) else {
            return Ok(0);
        };
        let eleves: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "WITH ouverts AS (
                 SELECT DISTINCT jour FROM ent_repas_passage
                  WHERE etablissement_id = $1 AND NOT annule AND jour < $2 AND jour >= $2 - 60),
             attendus AS (
                 SELECT g.eleve_id, o.jour, row_number() OVER (PARTITION BY g.eleve_id ORDER BY o.jour DESC) AS rang,
                        EXISTS (SELECT 1 FROM ent_repas_passage p WHERE p.etablissement_id = $1 AND p.eleve_id = g.eleve_id
                                 AND p.jour = o.jour AND NOT p.annule) AS passe
                   FROM ouverts o
                   JOIN ent_eleve_grille_repas g ON g.etablissement_id = $1 AND g.date_debut <= o.jour
                        AND (g.date_fin IS NULL OR g.date_fin >= o.jour)
                        AND (ARRAY[g.lun, g.mar, g.mer, g.jeu, g.ven, g.sam, g.dim])[extract(isodow FROM o.jour)::int]
                  WHERE EXISTS (SELECT 1 FROM ent_appel_ligne l JOIN ent_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id
                                 WHERE l.etablissement_id = $1 AND l.eleve_id = g.eleve_id AND a.jour = o.jour AND l.etat IN ('present', 'retard'))
                    AND NOT EXISTS (SELECT 1 FROM ent_repas_non_repas_v n WHERE n.etablissement_id = $1 AND n.eleve_id = g.eleve_id AND n.jour = o.jour)
                  GROUP BY g.eleve_id, o.jour)
             SELECT a.eleve_id, max(p.jour) FROM attendus a
               JOIN ent_repas_passage p ON p.etablissement_id = $1 AND p.eleve_id = a.eleve_id AND NOT p.annule AND p.jour >= $2 - 90
              WHERE a.rang <= $3
              GROUP BY a.eleve_id
             HAVING count(DISTINCT a.jour) = $3 AND NOT bool_or(a.passe)",
        )
        .bind(etab)
        .bind(jour)
        .bind(i64::from(jours))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let cpe: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'cpe' AND etat = 'ouvert'")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut envoyes = 0;
        for (eleve, dernier) in eleves {
            crate::notif_modules::notifier_comptes(
                &mut tx,
                &crate::notif_modules::Avis {
                    etablissement_id: etab,
                    kind: "repas.signal_cpe",
                    titre: "Un demi-pensionnaire ne passe plus au self",
                    corps: "Présent en cours, il n'est pas passé au self depuis plusieurs jours. Ouvrez sa fiche pour voir qui c'est.",
                    eleve_id: Some(eleve),
                    objet_id: eleve,
                    cle: format!("repas-signal:{eleve}:{dernier}"),
                },
                &cpe,
            )
            .await?;
            envoyes += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(envoyes)
    }
}
