//! Socle 7, lot D9 : **exécuteur de conservation des documents**. Le moteur du socle 27 calcule les échéances et ne
//! propose un sort final que pour une règle validée, sur un lot validé (et visé quand la règle l'exige). Ici : le fait
//! générateur (l'émission), et l'effacement des fichiers d'un document d'un lot exécutable. **Éteint par défaut** : tant
//! que l'établissement ne l'a pas allumé, rien n'est effacé et les lots attendent.

use chrono::NaiveDate;
use ent_auth::Action;
use uuid::Uuid;

use crate::conservation_execution::{ExecuteurSortFinal, PortFuture, Resultat};
use crate::conservation_moteur::FaitGenerateur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;

const CATEGORIE: &str = "doc.document";
const OBJET: &str = "document";

/// Les fichiers d'un document que nul autre document ne partage.
const FICHIERS: &str = "SELECT DISTINCT f.cle_objet FROM (
        SELECT cle_objet FROM ent_doc_version WHERE etablissement_id = $1 AND document_id = $2
        UNION ALL
        SELECT x.cle_objet FROM ent_doc_exemplaire x
          JOIN ent_doc_version v ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
         WHERE v.etablissement_id = $1 AND v.document_id = $2) f
    WHERE NOT EXISTS (SELECT 1 FROM ent_doc_version o
                       WHERE o.etablissement_id = $1 AND o.cle_objet = f.cle_objet AND o.document_id <> $2)";

struct ExecuteurDocuments<'a>(&'a PgEnt);

impl ExecuteurDocuments<'_> {
    async fn detruire(&self, etab: Uuid, document: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.0.pool(), etab).await?;
        let cles: Vec<String> = sqlx::query_scalar(FICHIERS).bind(etab).bind(document).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await?;
        // Les fichiers d'abord : un échec laisse le document entier, repris par un lot suivant.
        for cle in &cles {
            if self.0.objet_existe(cle).await? {
                self.0.objet_supprimer(cle).await?;
            }
        }
        let mut tx = TenantTx::begin(self.0.pool(), etab).await?;
        sqlx::query("SELECT set_config('ent.elimination_documents', 'on', true)").execute(&mut *tx).await.map_err(db)?;
        for cle in &cles {
            crate::objets::marquer_objet_supprime(&mut *tx, etab, cle).await?;
        }
        for sql in [
            "DELETE FROM ent_doc_version_donnee WHERE etablissement_id = $1 AND version_id IN
                (SELECT id FROM ent_doc_version WHERE etablissement_id = $1 AND document_id = $2)",
            "UPDATE ent_doc_mise_a_disposition SET retiree_le = now(), retrait_motif = 'document éliminé'
              WHERE etablissement_id = $1 AND retiree_le IS NULL AND exemplaire_id IN
                (SELECT x.id FROM ent_doc_exemplaire x JOIN ent_doc_version v
                     ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
                  WHERE v.etablissement_id = $1 AND v.document_id = $2)",
            "UPDATE ent_doc_document SET etat = 'elimine', maj_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('emis', 'annule')",
        ] {
            sqlx::query(sql).bind(etab).bind(document).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await?;
        Ok(())
    }
}

impl ExecuteurSortFinal for ExecuteurDocuments<'_> {
    fn executer(&self, etab: Uuid, _categorie: &str, sort_final: &str, objet_type: &str, objet_id: Uuid) -> PortFuture<'_, Resultat> {
        let admis = objet_type == OBJET && sort_final == "destruction";
        Box::pin(async move {
            if !admis {
                return Err("sort_non_pris_en_charge".to_string());
            }
            match self.detruire(etab, objet_id).await {
                Ok(()) => Ok(Resultat::Detruit),
                Err(e) => {
                    tracing::warn!("élimination d'un document : {e}");
                    Err("fichier_non_efface".to_string())
                }
            }
        })
    }

    fn subsiste(&self, etab: Uuid, _objet_type: &str, objet_id: Uuid) -> PortFuture<'_, bool> {
        Box::pin(async move {
            let mut tx = TenantTx::begin(self.0.pool(), etab).await.map_err(|_| "base".to_string())?;
            let cles: Vec<String> = sqlx::query_scalar(FICHIERS)
                .bind(etab)
                .bind(objet_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(|_| "base".to_string())?;
            for cle in cles {
                if self.0.objet_existe(&cle).await.map_err(|_| "stockage".to_string())? {
                    return Ok(true);
                }
            }
            Ok(false)
        })
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct BilanElimination {
    pub faits: usize,
    pub detruits: usize,
    pub refuses: usize,
}

impl PgEnt {
    /// L'effacement des fichiers est-il allumé ? (Droit `conformite.lire`.)
    pub async fn documents_elimination_active(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<bool, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire).await?;
        self.documents_elimination_lire(etab).await
    }

    async fn documents_elimination_lire(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let actif: Option<bool> =
            sqlx::query_scalar("SELECT effacement_actif FROM ent_doc_elimination_reglage WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        Ok(actif.unwrap_or(false))
    }

    /// Allume ou éteint l'effacement. Même droit que la validation des règles de conservation.
    pub async fn documents_elimination_regler(&self, etab: Uuid, acteur: Uuid, role: &str, actif: bool) -> Result<(), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationReglesValider).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_doc_elimination_reglage (etablissement_id, effacement_actif, modifie_par_user_id)
             VALUES ($1, $2, $3) ON CONFLICT (etablissement_id)
             DO UPDATE SET effacement_actif = $2, modifie_par_user_id = $3, updated_at = now()",
        )
        .bind(etab)
        .bind(actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Passage de la tâche de conformité : faits générateurs des documents émis (dès qu'une règle est validée), puis,
    /// **si l'effacement est allumé**, lots exécutables. Les bulletins de paie gardent leurs propres règles.
    pub async fn documents_elimination_passer(&self, etab: Uuid, jour: NaiveDate) -> Result<BilanElimination, EntDbError> {
        let mut bilan = BilanElimination::default();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let nouveaux: Vec<(Uuid, NaiveDate, Option<Uuid>)> = sqlx::query_as(
            "SELECT d.id, ent_aujourdhui_etab($1, d.cree_le), d.eleve_id FROM ent_doc_document d
              WHERE d.etablissement_id = $1 AND d.etat IN ('emis', 'annule') AND d.nature_code <> $3
                AND EXISTS (SELECT 1 FROM cons_regle r WHERE r.etablissement_id = $1 AND r.categorie_code = $2
                             AND r.etat = 'validee')
                AND NOT EXISTS (SELECT 1 FROM cons_echeance e WHERE e.etablissement_id = $1 AND e.categorie_code = $2
                             AND e.objet_type = $4 AND e.objet_id = d.id)
              ORDER BY d.cree_le, d.id LIMIT 500",
        )
        .bind(etab)
        .bind(CATEGORIE)
        .bind(crate::documents::PAIE_BULLETIN.code)
        .bind(OBJET)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        for (id, le, eleve_id) in nouveaux {
            let fait = FaitGenerateur { categorie: CATEGORIE.into(), objet_type: OBJET.into(), objet_id: id, le, eleve_id };
            if self.conservation_enregistrer_fait(etab, fait).await?.is_some() {
                bilan.faits += 1;
            }
        }
        if !self.documents_elimination_lire(etab).await? {
            return Ok(bilan);
        }
        self.conservation_passer_en_intermediaire(etab, jour).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lots: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM cons_lot WHERE etablissement_id = $1 AND categorie_code = $2
                AND (etat IN ('vise', 'en_execution') OR (etat = 'valide' AND NOT visa_exige))",
        )
        .bind(etab)
        .bind(CATEGORIE)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        for lot in lots {
            let cr = self.conservation_executer_lot(etab, lot, &ExecuteurDocuments(self)).await?;
            bilan.detruits += cr.detruits;
            bilan.refuses += cr.refuses;
        }
        Ok(bilan)
    }
}
