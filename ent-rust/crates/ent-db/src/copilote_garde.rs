//! Socle 30, lot CH0 — correctifs urgents du copilote (DI-01 à DI-07).
//!
//! Aides de lecture du copilote : résolution d'une classe **par identifiant** (DI-07), effectif d'une classe
//! par identifiant (DI-02), journal minimal sans contenu (DI-03). Aucune migration : le journal métier
//! existant (`ent_journal_modif`, domaine `copilote`) reçoit l'intention, le volume et le refus, jamais la
//! question ni la réponse.

use chrono::NaiveDate;
use serde_json::json;
use uuid::Uuid;

use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Domaine du journal métier pour les questions posées au copilote.
pub const DOMAINE_JOURNAL_COPILOTE: &str = "copilote";

/// Plafond d'une liste nominative servie par le copilote (DI-05).
pub const COPILOTE_PLAFOND_LISTE: usize = 50;

/// Issue de la résolution d'une classe citée dans une question.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClasseResolue {
    /// Aucune classe de ce code dans l'année en cours.
    Aucune,
    /// Une seule classe : son identifiant et son code.
    Une { id: Uuid, code: String },
    /// Plusieurs classes possibles : liste de choix (identifiant, code, libellé).
    Ambigue(Vec<(Uuid, String, String)>),
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("copilote", e))
}

/// Forme de comparaison d'un code de classe : sans espaces, sans point, en majuscules.
pub fn cle_classe(texte: &str) -> String {
    texte
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(|c| c.to_uppercase())
        .collect()
}

impl PgEnt {
    /// DI-07 : classe de l'année contenant `jour`, retrouvée par son **code** exact (ou son libellé complet),
    /// jamais par fragment. Une classe archivée est ignorée. Plusieurs correspondances → choix.
    pub(crate) async fn copilote_resoudre_classe(
        &self,
        etablissement_id: Uuid,
        texte: &str,
        jour: NaiveDate,
    ) -> Result<ClasseResolue, EntDbError> {
        let cle = cle_classe(texte);
        if cle.is_empty() {
            return Ok(ClasseResolue::Aucune);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT c.id, c.code, c.libelle
               FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1
                AND a.date_debut <= $2 AND a.date_fin >= $2
                AND c.archivee_le IS NULL
                AND (upper(regexp_replace(c.code, '[^[:alnum:]]', '', 'g')) = $3
                  OR upper(regexp_replace(c.libelle, '[^[:alnum:]]', '', 'g')) = $3)
              ORDER BY c.code",
        )
        .bind(etablissement_id)
        .bind(jour)
        .bind(&cle)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(match rows.len() {
            0 => ClasseResolue::Aucune,
            1 => {
                let (id, code, _) = rows.into_iter().next().expect("une ligne");
                ClasseResolue::Une { id, code }
            }
            _ => ClasseResolue::Ambigue(rows),
        })
    }

    /// Classes de l'année en cours d'un niveau de collège écrit « 3e » (codes `3A`, `3B`…) : (identifiant, code).
    pub(crate) async fn copilote_classes_du_niveau(
        &self,
        etablissement_id: Uuid,
        niveau: &str,
        jour: NaiveDate,
    ) -> Result<Vec<(Uuid, String)>, EntDbError> {
        let Some(chiffre) = niveau.chars().next().filter(|c| ('3'..='6').contains(c)) else {
            return Ok(Vec::new());
        };
        let motif = format!("^{chiffre}[A-Z]{{1,2}}$");
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let rows: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT c.id, c.code
               FROM ent_classe c
               JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1
                AND a.date_debut <= $2 AND a.date_fin >= $2
                AND c.archivee_le IS NULL
                AND upper(regexp_replace(c.code, '[^[:alnum:]]', '', 'g')) ~ $3
              ORDER BY c.code",
        )
        .bind(etablissement_id)
        .bind(jour)
        .bind(&motif)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows)
    }

    /// DI-02 : élèves présents dans la classe `classe_id` au `jour` (par identifiant de classe).
    pub(crate) async fn copilote_eleves_de_classe(
        &self,
        etablissement_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT e.id
               FROM ent_eleve e
               JOIN ent_eleve_periode p ON p.etablissement_id = e.etablissement_id AND p.eleve_id = e.id
              WHERE e.etablissement_id = $1
                AND p.kind = 'classe' AND p.classe_id = $2
                AND p.date_debut <= $3 AND (p.date_fin IS NULL OR p.date_fin >= $3)
                AND (e.date_entree IS NULL OR e.date_entree <= $3)
                AND (e.date_sortie IS NULL OR e.date_sortie > $3)",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }

    /// DI-03 : trace d'une question posée au copilote. Intention, volume et refus seulement : ni la
    /// question, ni la réponse, ni un nom ne sont écrits. Un échec d'écriture ne bloque pas la réponse
    /// (la lecture est déjà faite) mais est consigné.
    pub(crate) async fn copilote_journaliser(
        &self,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        intention: &str,
        volume: i64,
        refusee: bool,
    ) {
        let r = async {
            let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle,
                                                 payload, visible_famille, actor_user_id, created_at)
                 VALUES ($1,$2,NULL,$3,$4,$5,$6,false,$7, now())",
            )
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(DOMAINE_JOURNAL_COPILOTE)
            .bind(if refusee { "question_refusee" } else { "question" })
            .bind("Question posée au copilote")
            .bind(json!({ "intention": intention, "volume": volume }))
            .bind(actor_user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            Ok::<(), EntDbError>(())
        }
        .await;
        if let Err(e) = r {
            tracing::warn!("journal du copilote non écrit : {e:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cle_classe;

    #[test]
    fn la_cle_de_classe_ignore_casse_espaces_et_ponctuation() {
        assert_eq!(cle_classe("4 b"), "4B");
        assert_eq!(cle_classe("4.B"), "4B");
        assert_eq!(cle_classe("4B"), cle_classe("4b"));
        assert_ne!(cle_classe("4B"), cle_classe("4"));
        assert_eq!(cle_classe("  "), "");
    }
}
