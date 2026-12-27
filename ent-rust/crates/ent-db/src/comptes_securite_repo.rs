//! Codes de secours et appareils connus d'un compte (socle 1, lots A8 et A9).
//!
//! Tables de compte sans établissement ni RLS, comme les passkeys (D-013) : une personne a les mêmes codes dans tous
//! ses établissements. Seule l'empreinte d'un code est enregistrée.

use chrono::{DateTime, Utc};
use sqlx::PgPool;
use uuid::Uuid;

/// Un compte garde au plus ce nombre d'appareils connus ; les plus anciens sont oubliés.
const APPAREILS_MAX: i64 = 20;

/// Un appareil est-il nouveau pour ce compte ?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reconnaissance {
    /// Premier appareil enregistré : rien à comparer, donc rien à signaler.
    Premier,
    Connu,
    Nouveau,
}

pub struct PgComptesSecuriteRepo {
    pool: PgPool,
}

impl PgComptesSecuriteRepo {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Remplace tous les codes du compte (les anciens cessent aussitôt de fonctionner).
    pub async fn remplacer_codes(&self, user_id: Uuid, hashes: &[String]) -> Result<(), sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT id FROM ent_user WHERE id = $1 FOR UPDATE").bind(user_id).execute(&mut *tx).await?;
        sqlx::query("DELETE FROM ent_code_secours WHERE user_id = $1").bind(user_id).execute(&mut *tx).await?;
        sqlx::query(
            "INSERT INTO ent_code_secours (id, user_id, code_hash)
             SELECT gen_random_uuid(), $1, h FROM unnest($2::text[]) AS h",
        )
        .bind(user_id)
        .bind(hashes)
        .execute(&mut *tx)
        .await?;
        tx.commit().await
    }

    /// Codes encore utilisables et date de création du jeu.
    pub async fn etat_codes(&self, user_id: Uuid) -> Result<(i64, Option<DateTime<Utc>>), sqlx::Error> {
        sqlx::query_as(
            "SELECT count(*) FILTER (WHERE utilise_le IS NULL), max(created_at) FROM ent_code_secours WHERE user_id = $1",
        )
        .bind(user_id)
        .fetch_one(&self.pool)
        .await
    }

    /// Consomme un code (usage unique, en une requête : deux envois simultanés n'en font passer qu'un).
    pub async fn consommer_code(&self, user_id: Uuid, hash: &str) -> Result<bool, sqlx::Error> {
        let r = sqlx::query(
            "UPDATE ent_code_secours SET utilise_le = now() WHERE user_id = $1 AND code_hash = $2 AND utilise_le IS NULL",
        )
        .bind(user_id)
        .bind(hash)
        .execute(&self.pool)
        .await?;
        Ok(r.rows_affected() == 1)
    }

    /// Supprime les codes (retrait de toutes les passkeys : ils n'ont plus d'objet).
    pub async fn supprimer_codes(&self, user_id: Uuid) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM ent_code_secours WHERE user_id = $1").bind(user_id).execute(&self.pool).await?;
        Ok(())
    }

    /// Note l'appareil et dit s'il était déjà connu.
    pub async fn reconnaitre(&self, user_id: Uuid, famille: &str) -> Result<Reconnaissance, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT id FROM ent_user WHERE id = $1 FOR UPDATE").bind(user_id).execute(&mut *tx).await?;
        let (tous, celui_ci): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE famille = $2) FROM ent_appareil_connu WHERE user_id = $1",
        )
        .bind(user_id)
        .bind(famille)
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "INSERT INTO ent_appareil_connu (user_id, famille) VALUES ($1, $2)
             ON CONFLICT (user_id, famille) DO UPDATE SET vu_le = now()",
        )
        .bind(user_id)
        .bind(famille)
        .execute(&mut *tx)
        .await?;
        if tous >= APPAREILS_MAX {
            sqlx::query(
                "DELETE FROM ent_appareil_connu WHERE user_id = $1 AND famille IN
                   (SELECT famille FROM ent_appareil_connu WHERE user_id = $1 ORDER BY vu_le DESC, famille OFFSET $2)",
            )
            .bind(user_id)
            .bind(APPAREILS_MAX)
            .execute(&mut *tx)
            .await?;
        }
        tx.commit().await?;
        Ok(match (tous, celui_ci) {
            (0, _) => Reconnaissance::Premier,
            (_, 0) => Reconnaissance::Nouveau,
            _ => Reconnaissance::Connu,
        })
    }

    /// Lot A8 : remplace une empreinte calculée avec d'anciens paramètres. Sans effet si le mot de passe a changé entre
    /// la lecture et l'écriture.
    pub async fn remplacer_empreinte(&self, user_id: Uuid, ancienne: &str, nouvelle: &str) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE ent_user SET password_hash = $3 WHERE id = $1 AND password_hash = $2")
            .bind(user_id)
            .bind(ancienne)
            .bind(nouvelle)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    // ───────────── Accès de secours (socle 6, PRS-120) : table de compte, bornée par la récupération ─────────────

    /// Récupération en attente de la personne, pour laquelle aucun accès de secours n'a encore été ouvert.
    pub async fn recuperation_sans_secours(&self, user_id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT r.id FROM ent_recuperation_passkey r
              WHERE r.user_id = $1 AND r.statut = 'en_attente' AND r.final_expires_at > now()
                AND NOT EXISTS (SELECT 1 FROM ent_acces_secours s WHERE s.recuperation_id = r.id)",
        )
        .bind(user_id)
        .fetch_optional(&self.pool)
        .await
    }

    /// Ouvre l'accès, une fois par récupération (deux demandes simultanées n'en ouvrent qu'un). `None` : pas possible.
    pub async fn ouvrir_secours(
        &self,
        user_id: Uuid,
        etab: Uuid,
        hash: &str,
        par: Uuid,
        heures: i64,
    ) -> Result<Option<(Uuid, DateTime<Utc>)>, sqlx::Error> {
        sqlx::query_as(
            "INSERT INTO ent_acces_secours (id, recuperation_id, user_id, etablissement_id, code_hash, ouvert_par_user_id, expire_le)
             SELECT gen_random_uuid(), r.id, r.user_id, $2, $3, $4, now() + make_interval(hours => $5::int)
               FROM ent_recuperation_passkey r
              WHERE r.user_id = $1 AND r.statut = 'en_attente' AND r.final_expires_at > now()
                FOR SHARE OF r
             ON CONFLICT (recuperation_id) DO NOTHING
             RETURNING id, expire_le",
        )
        .bind(user_id)
        .bind(etab)
        .bind(hash)
        .bind(par)
        .bind(i32::try_from(heures).unwrap_or(1))
        .fetch_optional(&self.pool)
        .await
    }

    /// Accès ouvert à qui ce code appartient, dans cet établissement.
    pub async fn secours_par_code(&self, user_id: Uuid, etab: Uuid, hash: &str) -> Result<Option<Uuid>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT id FROM ent_acces_secours
              WHERE user_id = $1 AND etablissement_id = $2 AND code_hash = $3 AND clos_le IS NULL AND expire_le > now()",
        )
        .bind(user_id)
        .bind(etab)
        .bind(hash)
        .fetch_optional(&self.pool)
        .await
    }

    /// Fin de l'accès encore ouvert, s'il y en a un.
    pub async fn secours_ouvert(&self, user_id: Uuid, etab: Uuid) -> Result<Option<DateTime<Utc>>, sqlx::Error> {
        sqlx::query_scalar(
            "SELECT max(expire_le) FROM ent_acces_secours
              WHERE user_id = $1 AND etablissement_id = $2 AND clos_le IS NULL AND expire_le > now()",
        )
        .bind(user_id)
        .bind(etab)
        .fetch_one(&self.pool)
        .await
    }

    pub async fn secours_ouverts(&self, etab: Uuid) -> Result<Vec<(Uuid, DateTime<Utc>)>, sqlx::Error> {
        sqlx::query_as(
            "SELECT user_id, expire_le FROM ent_acces_secours
              WHERE etablissement_id = $1 AND clos_le IS NULL AND expire_le > now() ORDER BY expire_le",
        )
        .bind(etab)
        .fetch_all(&self.pool)
        .await
    }

    /// La session finit au plus tard avec l'accès, et se ferme avec lui. S'il vient d'être clos, elle est déjà finie.
    pub async fn lier_session_secours(&self, session: Uuid, etab: Uuid, acces: Uuid) -> Result<DateTime<Utc>, sqlx::Error> {
        sqlx::query_scalar(
            "WITH a AS (SELECT id, expire_le, clos_le FROM ent_acces_secours WHERE id = $2 AND etablissement_id = $3 FOR UPDATE)
             UPDATE ent_session s SET acces_secours_id = a.id, expires_at = LEAST(s.expires_at, a.expire_le),
                    revoked_at = CASE WHEN a.clos_le IS NULL THEN s.revoked_at ELSE now() END
               FROM a WHERE s.id = $1 AND s.etablissement_id = $3 RETURNING s.expires_at",
        )
        .bind(session)
        .bind(acces)
        .bind(etab)
        .fetch_one(&self.pool)
        .await
    }

    pub async fn clore_secours(&self, user_id: Uuid, etab: Uuid) -> Result<bool, sqlx::Error> {
        let mut tx = self.pool.begin().await?;
        let clos: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_acces_secours SET clos_le = now()
              WHERE user_id = $1 AND etablissement_id = $2 AND clos_le IS NULL AND expire_le > now() RETURNING id",
        )
        .bind(user_id)
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        // Une session garde l'établissement où elle s'est ouverte : celui de l'accès.
        sqlx::query(
            "UPDATE ent_session SET revoked_at = now()
              WHERE etablissement_id = $2 AND acces_secours_id = ANY($1) AND revoked_at IS NULL",
        )
        .bind(&clos)
        .bind(etab)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(!clos.is_empty())
    }
}
