//! Socle 19, lot AG2 : plages « occupé » déclarées par soi-même. Aucun motif n'est saisi ni stocké ; chacun ne lit et
//! ne retire que les siennes. Les familles n'y ont pas accès.

use chrono::{NaiveDate, NaiveTime};
use ent_types::agenda::PlageOccupee;
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const PLAFOND: i64 = 100;

fn personnel(a: &Acteur<'_>) -> Result<(), EntDbError> {
    if matches!(a.role, "parent" | "eleve") {
        return Err(EntDbError::Forbidden);
    }
    Ok(())
}

impl PgEnt {
    pub async fn agenda_occupe_miennes(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<PlageOccupee>, EntDbError> {
        personnel(a)?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<(Uuid, Option<i16>, Option<NaiveDate>, NaiveTime, NaiveTime)> = sqlx::query_as(
            "SELECT id, jour_semaine, jour, heure_debut, heure_fin FROM ent_agenda_occupe
              WHERE etablissement_id = $1 AND user_id = $2
                AND (jour IS NULL OR jour >= ent_aujourdhui_etab($1))
              ORDER BY jour_semaine NULLS LAST, jour, heure_debut",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, jour_semaine, jour, debut, fin)| PlageOccupee {
                id: Some(id),
                jour_semaine,
                jour,
                debut,
                fin,
            })
            .collect())
    }

    pub async fn agenda_occupe_ajouter(
        &self,
        a: &Acteur<'_>,
        p: &PlageOccupee,
    ) -> Result<(), EntDbError> {
        personnel(a)?;
        if p.fin <= p.debut {
            return Err(EntDbError::SaisieInvalide("La fin doit suivre le début."));
        }
        if p.jour_semaine.is_some() == p.jour.is_some()
            || p.jour_semaine.is_some_and(|j| !(1..=7).contains(&j))
        {
            return Err(EntDbError::SaisieInvalide(
                "Choisissez un jour de la semaine ou une date.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_agenda_occupe WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= PLAFOND {
            return Err(EntDbError::SaisieInvalide(
                "Cent plages au plus : retirez-en d'abord.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_agenda_occupe (id, etablissement_id, user_id, jour_semaine, jour, heure_debut, heure_fin)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(p.jour_semaine)
        .bind(p.jour)
        .bind(p.debut)
        .bind(p.fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn agenda_occupe_retirer(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        personnel(a)?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        // Un identifiant inconnu de l'établissement est « introuvable » ; celui d'un collègue reste sans effet.
        let connu: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_agenda_occupe WHERE etablissement_id = $1 AND id = $2)")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !connu {
            return Err(domain_eleve::DomainError::NotFound.into());
        }
        sqlx::query("DELETE FROM ent_agenda_occupe WHERE etablissement_id = $1 AND user_id = $2 AND id = $3")
            .bind(a.etablissement_id)
            .bind(a.user_id)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
