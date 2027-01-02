//! Permission particulière datée d'un interne (fiche 41, INT-258) : accordée par le CPE, affichée sur la vue d'appel
//! de la nuit, sans toucher à l'attendu.

use std::collections::HashMap;

use chrono::NaiveDate;
use ent_types::internat_nuit::{PermissionDto, PermissionSaisieDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::personnels::{db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

fn texte(objet: &str, jusqu_a: chrono::NaiveTime) -> String {
    format!("{objet} jusqu'à {}", jusqu_a.format("%H:%M"))
}

/// Permissions en cours d'une nuit, en texte, par élève.
pub(crate) async fn permissions_nuit_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    nuit: NaiveDate,
) -> Result<HashMap<Uuid, String>, EntDbError> {
    let l: Vec<(Uuid, String, chrono::NaiveTime)> = sqlx::query_as(
        "SELECT eleve_id, objet, jusqu_a FROM ent_internat_permission
          WHERE etablissement_id = $1 AND nuit = $2 AND annulee_le IS NULL ORDER BY jusqu_a",
    )
    .bind(etab)
    .bind(nuit)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut out: HashMap<Uuid, String> = HashMap::new();
    for (e, objet, h) in l {
        let t = texte(&objet, h);
        out.entry(e)
            .and_modify(|x| {
                x.push_str(" ; ");
                x.push_str(&t);
            })
            .or_insert(t);
    }
    Ok(out)
}

type Ligne = (Uuid, Uuid, NaiveDate, chrono::NaiveTime, String);

fn dto((id, eleve_id, nuit, jusqu_a, objet): Ligne) -> PermissionDto {
    PermissionDto {
        id,
        eleve_id,
        nuit,
        jusqu_a,
        objet,
    }
}

impl PgEnt {
    /// Permissions d'une nuit, dans la portée du lecteur.
    pub async fn permissions_internat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nuit: NaiveDate,
    ) -> Result<Vec<PermissionDto>, EntDbError> {
        let portee = self
            .nuit_portee(
                etab,
                actor,
                role,
                &[Action::InternatSortiesDecider, Action::InternatLire],
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT id, eleve_id, nuit, jusqu_a, objet FROM ent_internat_permission
              WHERE etablissement_id = $1 AND nuit = $2 AND annulee_le IS NULL ORDER BY jusqu_a, id",
        )
        .bind(etab)
        .bind(nuit)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .filter(|x| portee.as_ref().is_none_or(|p| p.contains(&x.1)))
            .map(dto)
            .collect())
    }

    pub async fn accorder_permission_internat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PermissionSaisieDto,
    ) -> Result<PermissionDto, EntDbError> {
        self.personnel_exiger(
            etab,
            actor,
            role,
            &[Action::InternatSortiesDecider],
            b.eleve_id,
        )
        .await?;
        let objet = b.objet.trim();
        if !(3..=120).contains(&objet.chars().count()) {
            return Err(invalide("Décrivez la permission (3 à 120 caractères)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.nuit < crate::dossier_personnes::aujourdhui_tx(&mut tx, etab).await? {
            return Err(invalide(
                "Une permission ne s'accorde pas pour une nuit passée.",
            ));
        }
        let interne: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !interne {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_internat_permission (id, etablissement_id, eleve_id, nuit, jusqu_a, objet, accordee_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id).bind(etab).bind(b.eleve_id).bind(b.nuit).bind(b.jusqu_a).bind(objet).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(dto((id, b.eleve_id, b.nuit, b.jusqu_a, objet.to_string())))
    }

    pub async fn annuler_permission_internat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Uuid = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_internat_permission WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.personnel_exiger(etab, actor, role, &[Action::InternatSortiesDecider], eleve)
            .await?;
        sqlx::query("UPDATE ent_internat_permission SET annulee_le = now(), annulee_par_user_id = $3 WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL")
            .bind(etab).bind(id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
