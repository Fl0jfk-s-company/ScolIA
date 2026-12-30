//! Socle 38, suite du lot EX4 : reprise d'une surveillance entre collègues (EXA-152), bilan des heures (EXA-158) et rappel
//! de la veille (EXA-222).

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::examens_ex4::{erreur_garde, personnel, types};
use crate::notif_modules::{comptes_convoques, notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Une surveillance qu'un collègue propose de céder : jamais de liste de candidats.
#[derive(Debug, Clone, Serialize)]
pub struct EchangeOuvert {
    pub surveillance_id: Uuid,
    pub demandeur: String,
    pub libelle_epreuve: String,
    pub salle: String,
    pub role: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HeuresSurveillant {
    pub user_id: Uuid,
    pub surveillances: i64,
    pub minutes: i64,
}

impl PgEnt {
    /// Propose (ou retire) sa propre surveillance à la reprise par un collègue.
    pub async fn examens_echange_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        surveillance: Uuid,
        demander: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a_moi: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_surveillance x JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
                JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue' AND e.debut > now()
              WHERE x.etablissement_id = $1 AND x.id = $2 AND x.user_id = $3)")
            .bind(etab).bind(surveillance).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
        if !a_moi {
            return Err(introuvable());
        }
        if demander {
            sqlx::query("INSERT INTO ent_exa_echange (id, etablissement_id, surveillance_id, demandeur) VALUES ($1, $2, $3, $4) ON CONFLICT (etablissement_id, surveillance_id) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(surveillance).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        } else {
            sqlx::query(
                "DELETE FROM ent_exa_echange WHERE etablissement_id = $1 AND surveillance_id = $2",
            )
            .bind(etab)
            .bind(surveillance)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les surveillances à reprendre, hors les siennes ; réservé au personnel.
    pub async fn examens_echanges_ouverts_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Result<Vec<EchangeOuvert>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        personnel(&mut tx, etab, acteur).await?;
        let l: Vec<(Uuid, String, String, String, String, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT x.id, COALESCE((SELECT NULLIF(btrim(concat_ws(' ', p.prenom, p.nom)), '') FROM ent_personne p WHERE p.etablissement_id = x.etablissement_id AND p.user_id = c.demandeur LIMIT 1), 'Un collègue'),
                    e.libelle, r.libelle, x.role, e.debut, s.fin_prevue
               FROM ent_exa_echange c
               JOIN ent_exa_surveillance x ON x.etablissement_id = c.etablissement_id AND x.id = c.surveillance_id
               JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue' AND e.debut > now()
               JOIN ent_salle r ON r.etablissement_id = s.etablissement_id AND r.id = s.salle_id
              WHERE c.etablissement_id = $1 AND c.demandeur <> $2 ORDER BY e.debut, x.id LIMIT 200")
            .bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(surveillance_id, demandeur, libelle_epreuve, salle, role, debut, fin)| {
                    EchangeOuvert {
                        surveillance_id,
                        demandeur,
                        libelle_epreuve,
                        salle,
                        role,
                        debut,
                        fin,
                    }
                },
            )
            .collect())
    }

    /// Reprend la surveillance d'un collègue ; le conflit de créneau est refusé par la garde, sans rien changer.
    pub async fn examens_echange_reprendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        surveillance: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        personnel(&mut tx, etab, acteur).await?;
        let (demandeur, salle, role, epreuve): (Uuid, Uuid, String, Uuid) = sqlx::query_as(
            "SELECT c.demandeur, x.salle_epreuve_id, x.role, s.epreuve_id FROM ent_exa_echange c
               JOIN ent_exa_surveillance x ON x.etablissement_id = c.etablissement_id AND x.id = c.surveillance_id
               JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue' AND e.debut > now()
              WHERE c.etablissement_id = $1 AND c.surveillance_id = $2 AND c.demandeur <> $3 FOR UPDATE OF c, x")
            .bind(etab).bind(surveillance).bind(acteur).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        sqlx::query("DELETE FROM ent_exa_surveillance WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(surveillance)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_exa_surveillance (id, etablissement_id, salle_epreuve_id, user_id, role, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(salle).bind(acteur).bind(&role).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        let avis = Avis {
            etablissement_id: etab,
            kind: "examens.surveillance_reprise",
            titre: "Surveillance reprise",
            corps: "Une surveillance que vous proposiez a été reprise par un collègue.",
            eleve_id: None,
            objet_id: surveillance,
            cle: format!("exa:reprise:{surveillance}"),
        };
        notifier_comptes(&mut tx, &avis, &[demandeur]).await?;
        exa_evenement(&mut tx, etab, types::SURVEILLANCE_MAJ, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EXA-158 : heures de surveillance par personne sur toute la session de cette épreuve.
    pub async fn examens_surveillances_bilan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<HeuresSurveillant>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let session: Uuid = sqlx::query_scalar(
            "SELECT session_id FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let l: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT x.user_id, count(*), COALESCE(sum(extract(epoch FROM (s.fin_prevue - e.debut)) / 60), 0)::bigint
               FROM ent_exa_surveillance x JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id
               JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.session_id = $2 AND e.etat = 'prevue'
              WHERE x.etablissement_id = $1 GROUP BY x.user_id ORDER BY 3 DESC, x.user_id")
            .bind(etab).bind(session).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(user_id, surveillances, minutes)| HeuresSurveillant {
                user_id,
                surveillances,
                minutes,
            })
            .collect())
    }

    /// EXA-222 : la veille (à partir de midi, heure de l'établissement), rappel aux candidats convoqués et aux surveillants.
    pub async fn examens_rappels_veille(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = rappels_veille(&mut tx, etab, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn examens_rappels_tache(&self) -> Result<u64, EntDbError> {
        let etabs: Vec<(Uuid,)> = crate::tenant_tx::lire_par_etablissement(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("examens_rappels"),
            "SELECT DISTINCT etablissement_id FROM ent_exa_epreuve WHERE etat = 'prevue' AND debut BETWEEN now() AND now() + interval '2 days'",
        )
        .await
        .map_err(db)?;
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for (etab,) in etabs {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            // Un établissement en erreur n'empêche pas les autres.
            match self.examens_rappels_veille(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, erreur = %e, "rappel de la veille d'une épreuve"),
            }
        }
        Ok(total)
    }
}

/// Épreuves de demain, seulement l'après-midi.
const DEMAIN: &str = "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris') AS z),
 ep AS (SELECT e.id, e.debut, e.convocations_envoyees_le FROM ent_exa_epreuve e, f
         WHERE e.etablissement_id = $1 AND e.etat = 'prevue' AND extract(hour FROM $2::timestamptz AT TIME ZONE f.z) >= 12
           AND (e.debut AT TIME ZONE f.z)::date = ($2::timestamptz AT TIME ZONE f.z)::date + 1)";

async fn rappels_veille(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<u64, EntDbError> {
    let candidats: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(&format!(
        "{DEMAIN} SELECT c.id, c.eleve_id, ep.debut FROM ent_exa_candidat c JOIN ep ON ep.id = c.epreuve_id
          WHERE c.etablissement_id = $1 AND c.retire_le IS NULL AND c.statut = 'inscrit' AND ep.convocations_envoyees_le IS NOT NULL"
    ))
    .bind(etab)
    .bind(maintenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut n = 0;
    for (cand, eleve, debut) in candidats {
        let comptes = comptes_convoques(conn, etab, eleve).await?;
        let avis = Avis {
            etablissement_id: etab,
            kind: "examens.rappel",
            titre: "Épreuve demain",
            corps: "Une épreuve a lieu demain : heure, salle et table se lisent dans ScolIA.",
            eleve_id: Some(eleve),
            objet_id: cand,
            cle: format!("exa:rappel:{cand}:{}", debut.timestamp()),
        };
        n += notifier_comptes(conn, &avis, &comptes).await? as u64;
    }
    let surveillants: Vec<(Uuid, Uuid, DateTime<Utc>)> = sqlx::query_as(&format!(
        "{DEMAIN} SELECT x.id, x.user_id, ep.debut FROM ent_exa_surveillance x
           JOIN ent_exa_salle s ON s.etablissement_id = x.etablissement_id AND s.id = x.salle_epreuve_id JOIN ep ON ep.id = s.epreuve_id
          WHERE x.etablissement_id = $1"
    ))
    .bind(etab)
    .bind(maintenant)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, user, debut) in surveillants {
        let avis = Avis {
            etablissement_id: etab,
            kind: "examens.rappel_surveillance",
            titre: "Surveillance demain",
            corps: "Vous surveillez une épreuve demain : le détail se lit dans ScolIA.",
            eleve_id: None,
            objet_id: id,
            cle: format!("exa:rappel-surv:{id}:{}", debut.timestamp()),
        };
        n += notifier_comptes(conn, &avis, &[user]).await? as u64;
    }
    Ok(n)
}
