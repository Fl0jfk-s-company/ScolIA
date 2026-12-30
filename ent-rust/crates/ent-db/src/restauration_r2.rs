//! Socle 40 (restauration), lot R2 (self), première tranche : badges de restauration et appareils du self.
//!
//! * un badge est un code **aléatoire** propre à la restauration ; il est rendu en clair **une seule fois**, à
//!   l'émission ; la base ne garde que son empreinte et ses 4 derniers caractères (R-RS13) ;
//! * un seul badge actif par élève ; perte ou remplacement : l'ancien est clos avec une cause codée, jamais supprimé ;
//! * un appareil est une tablette ou un lecteur du self (RES-108).

use chrono::{DateTime, Utc};
use domain_eleve::{
    code_badge_depuis_octets, empreinte_badge, fin_affichee_badge, normaliser_code_badge,
    CauseFinBadge, DomainError,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r2", e))
}

/// Badge émis : le code en clair n'existe que dans cette réponse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BadgeEmis {
    pub id: Uuid,
    pub code: String,
    pub fin_affichee: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BadgeVue {
    pub id: Uuid,
    pub fin_affichee: String,
    pub actif_du: DateTime<Utc>,
    pub actif_au: Option<DateTime<Utc>>,
    pub cause_fin: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppareilVue {
    pub id: Uuid,
    pub libelle: String,
    pub point_id: Option<Uuid>,
    pub actif: bool,
}

/// 10 octets aléatoires (CSPRNG du système, via un UUID v4) : on écarte les octets 6 à 8, qui portent la version
/// et la variante de l'UUID, pour ne garder que de l'aléa pur (80 bits).
fn octets_aleatoires() -> [u8; 10] {
    let a = *Uuid::new_v4().as_bytes();
    let mut o = [0u8; 10];
    o[..6].copy_from_slice(&a[..6]);
    o[6..].copy_from_slice(&a[9..13]);
    o
}

impl PgEnt {
    fn exiger_gestion_badges(role: &str) -> Result<(), EntDbError> {
        if Self::role_can_manage_repas(role) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Émet le badge d'un élève (RES-160). Refusé s'il en a déjà un actif : utiliser le remplacement.
    pub async fn badge_emettre_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<BadgeEmis, EntDbError> {
        Self::exiger_gestion_badges(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let emis = Self::inserer_badge(&mut tx, etablissement_id, actor_user_id, eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(emis)
    }

    async fn inserer_badge(
        tx: &mut TenantTx<'static>,
        etablissement_id: Uuid,
        actor_user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<BadgeEmis, EntDbError> {
        let code = code_badge_depuis_octets(octets_aleatoires());
        let id = Uuid::new_v4();
        let res = sqlx::query(
            "INSERT INTO ent_repas_badge (id, etablissement_id, eleve_id, empreinte, fin_affichee, emis_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(empreinte_badge(etablissement_id, &code))
        .bind(fin_affichee_badge(&code))
        .bind(actor_user_id)
        .execute(&mut **tx)
        .await;
        match res {
            Ok(_) => Ok(BadgeEmis {
                id,
                fin_affichee: fin_affichee_badge(&code),
                code,
            }),
            Err(sqlx::Error::Database(d)) if d.is_unique_violation() => Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cet élève a déjà un badge actif : le remplacer ou le désactiver",
            )),
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                Err(EntDbError::Domain(DomainError::NotFound))
            }
            Err(e) => Err(db(e)),
        }
    }

    async fn clore_badge_actif(
        tx: &mut TenantTx<'static>,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        cause: CauseFinBadge,
    ) -> Result<u64, EntDbError> {
        Ok(sqlx::query(
            "UPDATE ent_repas_badge SET actif_au = now(), cause_fin = $3
              WHERE etablissement_id = $1 AND eleve_id = $2 AND actif_au IS NULL",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(cause.as_str())
        .execute(&mut **tx)
        .await
        .map_err(db)?
        .rows_affected())
    }

    /// Perte ou remplacement (RES-161) : l'ancien badge est clos avec sa cause, le nouveau émis, dans une seule
    /// transaction (jamais d'élève sans badge valide entre les deux, jamais deux badges actifs).
    pub async fn badge_remplacer_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
        cause: CauseFinBadge,
    ) -> Result<BadgeEmis, EntDbError> {
        Self::exiger_gestion_badges(role)?;
        if matches!(cause, CauseFinBadge::Depart) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "un départ se traite par la désactivation, pas par un remplacement",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Self::clore_badge_actif(&mut tx, etablissement_id, eleve_id, cause).await?;
        let emis = Self::inserer_badge(&mut tx, etablissement_id, actor_user_id, eleve_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(emis)
    }

    /// Désactive le badge actif d'un élève (départ, autre) sans en émettre un autre. Idempotent : sans badge actif,
    /// renvoie `false`.
    pub async fn badge_desactiver_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        eleve_id: Uuid,
        cause: CauseFinBadge,
    ) -> Result<bool, EntDbError> {
        Self::exiger_gestion_badges(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = Self::clore_badge_actif(&mut tx, etablissement_id, eleve_id, cause).await?;
        tx.commit().await.map_err(db)?;
        Ok(n > 0)
    }

    /// Les badges d'un élève, du plus récent au plus ancien : seulement les 4 derniers caractères.
    pub async fn badges_eleve_lister_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<BadgeVue>, EntDbError> {
        Self::exiger_gestion_badges(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, fin_affichee, actif_du, actif_au, cause_fin FROM ent_repas_badge
              WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY actif_du DESC, id",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| BadgeVue {
                id: r.get("id"),
                fin_affichee: r.get("fin_affichee"),
                actif_du: r.get("actif_du"),
                actif_au: r.get("actif_au"),
                cause_fin: r.get("cause_fin"),
            })
            .collect())
    }

    /// L'élève dont le badge ACTIF porte ce code (lecture au self). `None` si le code est malformé, inconnu ou clos.
    pub async fn badge_resoudre(
        &self,
        etablissement_id: Uuid,
        saisi: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        let Some(code) = normaliser_code_badge(saisi) else {
            return Ok(None);
        };
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query_scalar(
            "SELECT eleve_id FROM ent_repas_badge
              WHERE etablissement_id = $1 AND empreinte = $2 AND actif_au IS NULL",
        )
        .bind(etablissement_id)
        .bind(empreinte_badge(etablissement_id, &code))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)
    }

    /// Enregistre un lecteur ou une tablette du self (RES-108).
    pub async fn appareil_enregistrer_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        libelle: &str,
        point_id: Option<Uuid>,
    ) -> Result<AppareilVue, EntDbError> {
        Self::exiger_gestion_badges(role)?;
        let libelle = libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "libellé de l'appareil : 1 à 120 caractères",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let res = sqlx::query(
            "INSERT INTO ent_repas_appareil (id, etablissement_id, point_id, libelle, enregistre_par)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(etablissement_id)
        .bind(point_id)
        .bind(libelle)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await;
        match res {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(EntDbError::Domain(DomainError::NotFound));
            }
            Err(e) => return Err(db(e)),
        }
        tx.commit().await.map_err(db)?;
        Ok(AppareilVue {
            id,
            libelle: libelle.to_string(),
            point_id,
            actif: true,
        })
    }

    /// Active ou désactive un appareil (un lecteur volé ou en panne).
    pub async fn appareil_activer_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        appareil_id: Uuid,
        actif: bool,
    ) -> Result<(), EntDbError> {
        Self::exiger_gestion_badges(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query("UPDATE ent_repas_appareil SET actif = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etablissement_id)
            .bind(appareil_id)
            .bind(actif)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn appareils_lister_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<AppareilVue>, EntDbError> {
        if !Self::role_can_manage_repas(role) && !Self::role_can_scan_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, libelle, point_id, actif FROM ent_repas_appareil WHERE etablissement_id = $1 ORDER BY libelle, id",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| AppareilVue {
                id: r.get("id"),
                libelle: r.get("libelle"),
                point_id: r.get("point_id"),
                actif: r.get("actif"),
            })
            .collect())
    }
}
