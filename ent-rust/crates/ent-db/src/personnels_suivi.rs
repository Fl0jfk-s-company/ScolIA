//! Suivi des agents par qui gère les personnels : habilitations à renouveler, liste de contrôle d'arrivée.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::personnels_suivi::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::personnels::{db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Une arrivée reste affichée quatre mois après le début de l'engagement.
const SUIVI_JOURS: i64 = 120;

/// Proposés tant que l'établissement n'a rien réglé.
const POINTS_PAR_DEFAUT: &[&str] = &[
    "Contrat ou arrêté signé",
    "Mutuelle et prévoyance",
    "Règlement intérieur et charte informatique remis",
    "Compte informatique ouvert",
    "Badge et clés remis",
    "Consignes de sécurité et d'évacuation présentées",
    "Visite médicale demandée",
];

const AGENT_NOM: &str = "btrim(coalesce(p.prenom || ' ', '') || p.nom)";

async fn points_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<PointArriveeDto>, EntDbError> {
    // Deux premières ouvertures simultanées ne posent pas deux fois la liste proposée.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtext('ent_arrivee_point'), hashtext($1::text))")
        .bind(etab)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let deja: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_arrivee_point WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if deja == 0 {
        for (i, l) in POINTS_PAR_DEFAUT.iter().enumerate() {
            sqlx::query("INSERT INTO ent_arrivee_point (id, etablissement_id, libelle, ordre) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(l)
                .bind(i32::try_from(i).unwrap_or(i32::MAX))
                .execute(&mut *conn)
                .await
                .map_err(db)?;
        }
    }
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, libelle FROM ent_arrivee_point WHERE etablissement_id = $1 AND retire_le IS NULL ORDER BY ordre, libelle",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, libelle)| PointArriveeDto { id, libelle })
        .collect())
}

/// Une arrivée est le premier jour d'une présence continue : un contrat renouvelé sans interruption n'en est pas
/// une. Après un départ, la personne revient avec une liste vierge (les coches d'avant ne valent plus).
async fn arrivees_tx(conn: &mut PgConnection, etab: Uuid) -> Result<ArriveesDto, EntDbError> {
    let points = points_tx(conn, etab).await?;
    let auj: NaiveDate = sqlx::query_scalar("SELECT ent_jour_etablissement($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let lignes: Vec<(Uuid, String, NaiveDate, Vec<Uuid>)> = sqlx::query_as(&format!(
        "WITH eng AS (SELECT agent_id, du, au FROM ent_agent_engagement WHERE etablissement_id = $1 AND annule_le IS NULL),
              present AS (SELECT agent_id, min(du) AS du FROM eng WHERE au IS NULL OR au >= $3 GROUP BY agent_id),
              arrivee AS (
                  SELECT v.agent_id,
                         (SELECT max(s.du) FROM eng s
                           WHERE s.agent_id = v.agent_id AND s.du <= v.du
                             AND NOT EXISTS (SELECT 1 FROM eng x WHERE x.agent_id = s.agent_id AND x.du < s.du
                                                AND (x.au IS NULL OR x.au >= s.du - 1))) AS du
                    FROM present v)
         SELECT a.id, {AGENT_NOM}, v.du,
                coalesce((SELECT array_agg(f.point_id) FROM ent_arrivee_fait f
                           WHERE f.etablissement_id = a.etablissement_id AND f.agent_id = a.id
                             AND f.fait_le::date > coalesce((SELECT max(x.au) FROM eng x
                                                              WHERE x.agent_id = a.id AND x.au < v.du), '-infinity'::date)), '{{}}')
           FROM arrivee v
           JOIN ent_agent a ON a.etablissement_id = $1 AND a.id = v.agent_id
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE v.du >= $2
          ORDER BY 3, 2
          LIMIT 300"
    ))
    .bind(etab)
    .bind(auj - Duration::days(SUIVI_JOURS))
    .bind(auj)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let arrivants = lignes
        .into_iter()
        .map(|(agent_id, agent_nom, du, faits)| ArriveeDto {
            agent_id,
            agent_nom,
            du,
            faits,
        })
        .collect();
    Ok(ArriveesDto { points, arrivants })
}

impl PgEnt {
    pub async fn qualifications_suivies_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<HabilitationDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (
            Uuid,
            Uuid,
            String,
            String,
            Option<String>,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<i32>,
        );
        let l: Vec<L> = sqlx::query_as(&format!(
            "SELECT q.id, a.id, {AGENT_NOM}, q.code, q.precision, q.obtenue_le, q.valable_jusqu_au,
                    q.valable_jusqu_au - ent_jour_etablissement($1)
               FROM ent_agent_qualification q
               JOIN ent_agent a ON a.etablissement_id = q.etablissement_id AND a.id = q.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE q.etablissement_id = $1 AND q.annule_le IS NULL
                AND ent_agent_etat(a.etablissement_id, a.id, ent_jour_etablissement($1)) <> 'parti'
              ORDER BY q.valable_jusqu_au NULLS LAST, 3
              LIMIT 2000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    agent_id,
                    agent_nom,
                    code,
                    precision,
                    obtenue_le,
                    valable_jusqu_au,
                    jours,
                )| HabilitationDto {
                    id,
                    agent_id,
                    agent_nom,
                    code,
                    precision,
                    obtenue_le,
                    valable_jusqu_au,
                    jours_restants: jours.map(i64::from),
                },
            )
            .collect())
    }

    pub async fn arrivees_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ArriveesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = arrivees_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn ajouter_point_arrivee_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PointArriveeBody,
    ) -> Result<ArriveesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(invalide("Nommez le point (160 caractères au plus)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        points_tx(&mut tx, etab).await?;
        sqlx::query(
            "INSERT INTO ent_arrivee_point (id, etablissement_id, libelle, ordre)
             SELECT $1, $2, $3, coalesce(max(ordre), 0) + 1 FROM ent_arrivee_point WHERE etablissement_id = $2",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(libelle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = arrivees_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn retirer_point_arrivee_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ArriveesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_arrivee_point SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        let r = arrivees_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn cocher_arrivee_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Uuid,
        b: &CocherArriveeBody,
    ) -> Result<ArriveesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PersonnelsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)
                AND EXISTS (SELECT 1 FROM ent_arrivee_point WHERE etablissement_id = $1 AND id = $3)",
        )
        .bind(etab)
        .bind(agent)
        .bind(b.point_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let sql = if b.fait {
            "INSERT INTO ent_arrivee_fait (etablissement_id, agent_id, point_id, fait_par) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, agent_id, point_id)
             DO UPDATE SET fait_le = now(), fait_par = excluded.fait_par"
        } else {
            "DELETE FROM ent_arrivee_fait WHERE etablissement_id = $1 AND agent_id = $2 AND point_id = $3 AND $4::uuid IS NOT NULL"
        };
        sqlx::query(sql)
            .bind(etab)
            .bind(agent)
            .bind(b.point_id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = arrivees_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}
