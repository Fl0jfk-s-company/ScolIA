//! Socle 49 (paie), lot RH16 : les bulletins du salarié, en lecture (« mes bulletins »).
//!
//! Le salarié est retrouvé par sa session (agent → personne → utilisateur), **jamais par un identifiant du corps**. Aucun droit de
//! gestion n'est requis : on ne lit que **ses** bulletins, et seulement ceux d'un calcul **validé** (un calcul simplement
//! « calculé » ou annulé ne sort jamais). Chaque ouverture du détail laisse une ligne dans un journal en ajout seul. Un bulletin
//! d'un autre salarié répond « introuvable », sans indice. Les entrées du calcul et les versions de référentiel ne sortent pas.
//! Hors lot : PDF et dépôt au coffre de documents (socle 7) ; notification « un bulletin vous attend ».

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use domain_eleve::DomainError;
use ent_types::paie_rh16::*;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Toutes mes fiches de salarié (deux employeurs, réembauche), la plus ancienne d'abord ; jamais vide.
pub(crate) async fn mes_fiches(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    actor: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let l: Vec<Uuid> = sqlx::query_scalar(
        "SELECT s.id FROM ent_rh_salarie s \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE s.etablissement_id = $1 AND p.user_id = $2 ORDER BY s.cree_le, s.id",
    )
    .bind(etab)
    .bind(actor)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    if l.is_empty() {
        return Err(introuvable());
    }
    Ok(l)
}

type LigneResume = (Uuid, String, i32, i32, i64, i64);
type LigneDetail = (
    Uuid,
    String,
    i32,
    i32,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
    i64,
);

impl PgEnt {
    /// « Mes bulletins » : ceux des calculs validés, le mois le plus récent d'abord.
    pub async fn rh_mes_bulletins_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<MonBulletinResumeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiches = mes_fiches(&mut tx, etab, actor).await?;
        let l: Vec<LigneResume> = sqlx::query_as(
            "SELECT b.id, b.numero, c.annee, c.mois, b.brut_centimes, b.net_a_payer_centimes \
               FROM ent_paie_bulletin b \
               JOIN ent_paie_calcul c ON c.etablissement_id = b.etablissement_id AND c.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND b.salarie_id = ANY($2) AND c.etat = 'valide' \
              ORDER BY c.annee DESC, c.mois DESC, b.id",
        )
        .bind(etab)
        .bind(&fiches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(resume).collect())
    }

    /// « Mon bulletin » : le détail, et une ligne au journal de lecture.
    pub async fn rh_mon_bulletin_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<MonBulletinDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fiches = mes_fiches(&mut tx, etab, actor).await?;
        let salarie: Uuid = sqlx::query_scalar(
            "SELECT salarie_id FROM ent_paie_bulletin WHERE etablissement_id = $1 AND id = $2 AND salarie_id = ANY($3)",
        )
        .bind(etab)
        .bind(id)
        .bind(&fiches)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let b = lire_bulletin(&mut tx, etab, Some(salarie), id).await?;
        sqlx::query(
            "INSERT INTO ent_paie_bulletin_lecture (id, etablissement_id, bulletin_id, lu_par_user_id, lu_le) VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }
}

/// Le bulletin d'un calcul **validé** (`salarie` : restreint à ce salarié ; `None` : dépôt par la paie, droit contrôlé par l'appelant).
pub(crate) async fn lire_bulletin(
    tx: &mut TenantTx<'static>,
    etab: Uuid,
    salarie: Option<Uuid>,
    id: Uuid,
) -> Result<MonBulletinDto, EntDbError> {
    let r: Option<LigneDetail> = sqlx::query_as(
            "SELECT b.id, b.numero, c.annee, c.mois, b.brut_centimes, b.net_a_payer_centimes, \
                    b.total_cotisations_sal_centimes, b.net_social_centimes, b.net_imposable_centimes, \
                    b.pas_centimes, b.pas_taux_pm, b.net_avant_pas_centimes \
               FROM ent_paie_bulletin b \
               JOIN ent_paie_calcul c ON c.etablissement_id = b.etablissement_id AND c.id = b.calcul_id \
              WHERE b.etablissement_id = $1 AND ($2::uuid IS NULL OR b.salarie_id = $2) AND b.id = $3 AND c.etat = 'valide'",
        )
        .bind(etab)
        .bind(salarie)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
    let Some((
        id_b,
        numero,
        annee,
        mois,
        brut,
        net,
        cotis,
        social,
        imposable,
        pas,
        pas_taux,
        avant_pas,
    )) = r
    else {
        return Err(introuvable());
    };
    let lignes: Vec<(String, String, i64, Option<i64>, i64)> = sqlx::query_as(
            "SELECT rubrique, nature, base_centimes, taux_sal_pm, montant_sal_centimes FROM ent_paie_bulletin_ligne \
              WHERE etablissement_id = $1 AND bulletin_id = $2 ORDER BY ordre, rubrique",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
    Ok(MonBulletinDto {
        resume: resume((id_b, numero, annee, mois, brut, net)),
        total_cotisations_sal_centimes: cotis,
        net_social_centimes: social,
        net_imposable_centimes: imposable,
        pas_centimes: pas,
        pas_taux_pm: pas_taux,
        net_avant_pas_centimes: avant_pas,
        lignes: lignes
            .into_iter()
            .map(
                |(rubrique, nature, base_centimes, taux_sal_pm, montant_sal_centimes)| {
                    MaLigneBulletinDto {
                        rubrique,
                        nature,
                        base_centimes,
                        taux_sal_pm,
                        montant_sal_centimes,
                    }
                },
            )
            .collect(),
    })
}

fn resume(
    (id, numero, annee, mois, brut_centimes, net_a_payer_centimes): LigneResume,
) -> MonBulletinResumeDto {
    MonBulletinResumeDto {
        id,
        numero,
        annee,
        mois,
        brut_centimes,
        net_a_payer_centimes,
    }
}
