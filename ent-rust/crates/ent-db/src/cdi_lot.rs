//! Socle 45, BIB5 : lots d'import du catalogue et leur annulation (CDI-252). Rien n'est supprimé : ce qui n'a jamais
//! servi sort de l'inventaire ; ce qui a été prêté ou réservé reste et se compte.

use ent_auth::Action;
use ent_types::cdi_stock::*;
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const MOTIF: &str = "import annulé";

impl PgEnt {
    pub(crate) async fn cdi_lot_ouvrir(&self, etab: Uuid, acteur: Uuid, format: &str) -> Result<Uuid, EntDbError> {
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_cdi_lot_import (id, etablissement_id, format, cree_par) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(etab)
            .bind(format)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub(crate) async fn cdi_lot_noter(
        &self,
        etab: Uuid,
        lot: Option<Uuid>,
        notice: Option<Uuid>,
        exemplaire: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let Some(lot) = lot else { return Ok(()) };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_lot_import_element (id, etablissement_id, lot_id, notice_id, exemplaire_id) VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lot)
        .bind(notice)
        .bind(exemplaire)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Remet en rayon, sur la nouvelle notice, un exemplaire retiré par l'annulation d'un import.
    pub(crate) async fn cdi_lot_reintegrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        code: &str,
        notice: Uuid,
        localisation: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_exemplaire SET statut = 'disponible', retire_le = NULL, retrait_motif = NULL, retrait_devenir = NULL,
                    notice_id = $3, localisation_id = $4, version = version + 1, modifie_le = now(), modifie_par = $5
              WHERE etablissement_id = $1 AND code_barres = $2 AND statut = 'retire' AND retrait_motif = $6 RETURNING id",
        )
        .bind(etab)
        .bind(code)
        .bind(notice)
        .bind(localisation)
        .bind(acteur)
        .bind(MOTIF)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(id) = id {
            journaliser_exemplaire(&mut tx, etab, id, "reintegration", Some("retire"), Some("disponible"), acteur, None).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn cdi_lots_import_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LotImportCdiDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>, i64, i64)> = sqlx::query_as(
            "SELECT l.id, l.format, l.cree_le, l.annule_le, count(e.notice_id), count(e.exemplaire_id)
               FROM ent_cdi_lot_import l
               JOIN ent_cdi_lot_import_element e ON e.etablissement_id = l.etablissement_id AND e.lot_id = l.id
              WHERE l.etablissement_id = $1 GROUP BY l.id, l.format, l.cree_le, l.annule_le
              ORDER BY l.cree_le DESC LIMIT 20",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, format, cree_le, annule_le, notices, exemplaires)| LotImportCdiDto {
                id,
                format,
                cree_le,
                annule_le,
                notices,
                exemplaires,
            })
            .collect())
    }

    pub async fn cdi_lot_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<AnnulationImportCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        self.pret_exiger(etab, acteur, role, Action::CdiExemplaires).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annule: Option<Option<chrono::DateTime<chrono::Utc>>> = sqlx::query_scalar(
            "SELECT annule_le FROM ent_cdi_lot_import WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match annule {
            None => return Err(introuvable()),
            Some(Some(_)) => return Err(refus(RefusMetier::Conflit, "cet import est déjà annulé")),
            Some(None) => {}
        }
        // Seulement ce qui est en rayon et n'a jamais été prêté.
        let retires: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_exemplaire x SET statut = 'retire', retire_le = now(), retrait_motif = $3,
                    retrait_devenir = 'archive', version = version + 1, modifie_le = now(), modifie_par = $4
              WHERE x.etablissement_id = $1 AND x.statut = 'disponible'
                AND x.id IN (SELECT exemplaire_id FROM ent_cdi_lot_import_element WHERE etablissement_id = $1 AND lot_id = $2)
                AND NOT EXISTS (SELECT 1 FROM ent_pret p WHERE p.etablissement_id = $1 AND p.exemplaire_id = x.id)
              RETURNING x.id",
        )
        .bind(etab)
        .bind(lot)
        .bind(MOTIF)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for id in &retires {
            journaliser_exemplaire(&mut tx, etab, *id, "retrait", Some("disponible"), Some("archive"), acteur, Some(MOTIF)).await?;
        }
        let conserves: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_exemplaire x
              WHERE x.etablissement_id = $1 AND x.statut <> 'retire'
                AND x.id IN (SELECT exemplaire_id FROM ent_cdi_lot_import_element WHERE etablissement_id = $1 AND lot_id = $2)",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let notices = sqlx::query(
            "UPDATE ent_cdi_notice n SET etat = 'retiree', retiree_le = now(), version = version + 1, modifie_le = now(), modifie_par = $3
              WHERE n.etablissement_id = $1 AND n.etat = 'active'
                AND n.id IN (SELECT notice_id FROM ent_cdi_lot_import_element WHERE etablissement_id = $1 AND lot_id = $2)
                AND NOT EXISTS (SELECT 1 FROM ent_exemplaire x WHERE x.etablissement_id = $1 AND x.notice_id = n.id AND x.statut <> 'retire')
                AND NOT EXISTS (SELECT 1 FROM ent_reservation r WHERE r.etablissement_id = $1 AND r.notice_id = n.id
                      AND r.etat IN ('en_attente', 'disponible'))",
        )
        .bind(etab)
        .bind(lot)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        sqlx::query("UPDATE ent_cdi_lot_import SET annule_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AnnulationImportCdiDto {
            exemplaires_retires: retires.len() as i64,
            notices_retirees: i64::try_from(notices).unwrap_or(i64::MAX),
            conserves,
        })
    }
}
