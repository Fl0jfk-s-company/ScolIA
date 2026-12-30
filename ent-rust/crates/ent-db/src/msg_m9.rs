//! Messagerie, lot M9a (`docs/socles/16_MESSAGERIE.md` §11.2, MSG-182, CM-39 à CM-53) : parcours de départ d'un personnel,
//! redistribution de ses fils.
//!
//! * **Proposition** (lecture, sans effet) : les fils individuels (famille, élève, carnet) où le partant est participant
//!   actif, et les fils internes qui seraient clos. Jamais les fils de boîte (la boîte survit au départ de ses membres, M3),
//!   jamais les fils gelés ni C3.
//! * **Exécution** (direction seulement, MSG-182 « validation par la direction ») : le successeur devient participant
//!   (`successeur`), le partant sort (`depart`), un message **neutre** signé de la direction est ajouté (« Paul D. a quitté
//!   l'établissement ; Marie L. reprend la conversation » : prénom et initiale, jamais le motif), les fils internes du partant
//!   sont clos. Les messages écrits restent signés de leur auteur. Aucun avis n'est émis ; les familles voient le message à
//!   leur prochaine lecture. L'exécution est **reprenable** : un fil déjà traité n'est pas retraité.
//! * Ce lot ne lit pas le départ du socle 6 (`ent_agent_depart`) : la direction l'appelle après ou avant le départ, sur des
//!   comptes. Le branchement automatique à l'exécution du départ reste à faire.

use ent_auth::Role;
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::Serialize;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

#[derive(Debug, Clone, Serialize, FromRow, PartialEq, Eq)]
pub struct FilARedistribuer {
    pub fil_id: Uuid,
    pub nature: String,
    /// `redistribuer` (famille, élève, carnet) ou `clore` (interne).
    pub action: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct BilanRedistribution {
    pub redistribues: usize,
    pub clos: usize,
}

pub(crate) const SQL_FILS: &str = "SELECT f.id AS fil_id, f.nature,
        CASE WHEN f.nature = 'interne' THEN 'clore' ELSE 'redistribuer' END AS action
   FROM ent_msg_fil f
  WHERE f.etablissement_id = $1 AND f.etat = 'ouvert' AND f.sensibilite <> 'C3'
    AND f.nature IN ('famille', 'eleve', 'carnet', 'interne')
    AND EXISTS (SELECT 1 FROM ent_msg_participant p
                  JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
                 WHERE p.etablissement_id = f.etablissement_id AND p.fil_id = f.id AND p.au IS NULL
                   AND p.cote = 'etablissement' AND p.boite_id IS NULL AND pe.user_id = $2)
    AND NOT EXISTS (SELECT 1 FROM ent_msg_participant px WHERE px.etablissement_id = f.etablissement_id
                      AND px.fil_id = f.id AND px.boite_id IS NOT NULL)
  ORDER BY f.created_at, f.id";

/// La personne `pe` est en absence confirmée, en ce moment.
const ABSENCE_EN_COURS: &str = "EXISTS (SELECT 1 FROM ent_absp_absence ab
        JOIN ent_agent ag ON ag.etablissement_id = ab.etablissement_id AND ag.id = ab.agent_id
       WHERE ab.etablissement_id = pe.etablissement_id AND ag.personne_id = pe.id
         AND ab.etat NOT IN ('signalee', 'refusee', 'annulee') AND ab.debut <= now() AND ab.fin > now())";

impl PgEnt {
    pub(crate) async fn exiger_direction_msg(&self, role: &str) -> Result<(), EntDbError> {
        if matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// §11.2 (R-M17) : pendant l'absence confirmée de `absent`, le suppléant rejoint ses conversations avec les
    /// familles et les élèves (le titulaire les garde). Direction seule ; rejouable ; aucun message ni avis, le
    /// motif de l'absence n'apparaît nulle part.
    pub async fn confier_au_suppleant_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absent: Uuid,
        suppleant: Uuid,
    ) -> Result<usize, EntDbError> {
        self.exiger_direction_msg(role).await?;
        if absent == suppleant {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                              AND role NOT IN ('parent', 'eleve') AND etat = 'ouvert')
                AND ent_msg_personne_du_compte($1, $2) IS NOT NULL",
        )
        .bind(etab)
        .bind(suppleant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(EntDbError::Forbidden);
        }
        let absente: bool = sqlx::query_scalar(&format!(
            "SELECT EXISTS (SELECT 1 FROM ent_personne pe WHERE pe.etablissement_id = $1 AND pe.user_id = $2 AND {ABSENCE_EN_COURS})"
        ))
        .bind(etab)
        .bind(absent)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !absente {
            return Err(EntDbError::ConflitDossier(
                "les conversations se partagent pendant une absence enregistrée et en cours",
            ));
        }
        let fils: Vec<FilARedistribuer> = sqlx::query_as(SQL_FILS)
            .bind(etab)
            .bind(absent)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut ajoutes = 0;
        for f in fils.iter().filter(|f| f.action == "redistribuer") {
            let n = sqlx::query(
                "INSERT INTO ent_msg_participant (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
                 SELECT gen_random_uuid(), $1, $2, ent_msg_personne_du_compte($1, $3), 'etablissement', 'suppleant', 'mission'
                  WHERE NOT EXISTS (SELECT 1 FROM ent_msg_participant p WHERE p.etablissement_id = $1 AND p.fil_id = $2
                                      AND p.personne_id = ent_msg_personne_du_compte($1, $3) AND p.au IS NULL)",
            )
            .bind(etab)
            .bind(f.fil_id)
            .bind(suppleant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            ajoutes += n.rows_affected() as usize;
        }
        tx.commit().await.map_err(db)?;
        self.tracer_suppleance(etab, Some(actor), "confiee", ajoutes)
            .await?;
        Ok(ajoutes)
    }

    /// Qui a ouvert ou fermé une suppléance, et combien de conversations : ni noms, ni sujets.
    async fn tracer_suppleance(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        geste: &str,
        n: usize,
    ) -> Result<(), EntDbError> {
        if n == 0 {
            return Ok(());
        }
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_FILS_REDISTRIBUES.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: Uuid::new_v4(),
                eleve_id: None,
                payload: json!({ "suppleance": geste, "conversations": n }),
                actor_user_id: actor.map(|a| a.to_string()),
            })
            .await?;
        Ok(())
    }

    /// Fin de la suppléance : le suppléant sort des conversations de `absent` qu'il avait rejointes à ce titre.
    pub async fn terminer_suppleance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        absent: Uuid,
        suppleant: Uuid,
    ) -> Result<usize, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_msg_participant s SET au = now(), motif_sortie = 'autre'
              WHERE s.etablissement_id = $1 AND s.qualite = 'suppleant' AND s.au IS NULL
                AND s.personne_id = ent_msg_personne_du_compte($1, $3)
                AND EXISTS (SELECT 1 FROM ent_msg_participant t
                             WHERE t.etablissement_id = s.etablissement_id AND t.fil_id = s.fil_id AND t.au IS NULL
                               AND t.personne_id = ent_msg_personne_du_compte($1, $2))",
        )
        .bind(etab)
        .bind(absent)
        .bind(suppleant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let n = n.rows_affected() as usize;
        self.tracer_suppleance(etab, Some(actor), "terminee", n)
            .await?;
        Ok(n)
    }

    /// « Le titulaire redevient seul à son retour » (§11.2) : quand plus aucun titulaire du fil n'est absent, le suppléant
    /// en sort de lui-même. Personne n'a à y penser, et l'accès aux échanges des familles ne survit pas à l'absence.
    pub async fn suppleances_echues_terminer(&self, etab: Uuid) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(&format!(
            "UPDATE ent_msg_participant s SET au = now(), motif_sortie = 'autre'
              WHERE s.etablissement_id = $1 AND s.qualite = 'suppleant' AND s.raison = 'mission' AND s.au IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_msg_participant t
                                  JOIN ent_personne pe ON pe.etablissement_id = t.etablissement_id AND pe.id = t.personne_id
                                 WHERE t.etablissement_id = s.etablissement_id AND t.fil_id = s.fil_id AND t.au IS NULL
                                   AND t.cote = 'etablissement' AND t.id <> s.id AND {ABSENCE_EN_COURS})"
        ))
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let n = n.rows_affected() as usize;
        self.tracer_suppleance(etab, None, "echue", n).await?;
        Ok(n)
    }

    /// La même chose pour tous les établissements (tâche planifiée) ; un échec n'arrête pas les autres.
    pub async fn suppleances_echues_tache(&self) -> Result<usize, EntDbError> {
        let etabs = crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("messagerie_suppleances"),
        )
        .await
        .map_err(db)?;
        let mut n = 0;
        for etab in etabs {
            match self.suppleances_echues_terminer(etab).await {
                Ok(x) => n += x,
                Err(e) => tracing::warn!(%etab, erreur = %e, "messagerie : fin des suppléances"),
            }
        }
        Ok(n)
    }

    /// MSG-182 : ce que le départ de `partant` touche dans la messagerie (aucune écriture).
    pub async fn proposer_redistribution_depart_for_actor(
        &self,
        etab: Uuid,
        _actor: Uuid,
        role: &str,
        partant: Uuid,
    ) -> Result<Vec<FilARedistribuer>, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, FilARedistribuer>(SQL_FILS)
            .bind(etab)
            .bind(partant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(v)
    }

    /// MSG-182 : exécute la redistribution validée par la direction.
    pub async fn redistribuer_fils_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        partant: Uuid,
        successeur: Uuid,
    ) -> Result<BilanRedistribution, EntDbError> {
        self.exiger_direction_msg(role).await?;
        if partant == successeur {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le successeur est un personnel de l'établissement, jamais une famille ni un élève.
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2
                              AND role NOT IN ('parent', 'eleve') AND etat = 'ouvert')
                AND ent_msg_personne_du_compte($1, $2) IS NOT NULL",
        )
        .bind(etab)
        .bind(successeur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(EntDbError::Forbidden);
        }
        // Le message dit aux familles que la personne a quitté l'établissement : il faut que ce soit vrai.
        let parti: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent_depart d
                              JOIN ent_agent a ON a.etablissement_id = d.etablissement_id AND a.id = d.agent_id
                              JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
                             WHERE d.etablissement_id = $1 AND p.user_id = $2 AND d.statut <> 'annule'
                               AND d.date_depart <= ent_jour_etablissement($1)
                               -- Réembauchée depuis : elle n'a pas quitté l'établissement.
                               AND NOT EXISTS (SELECT 1 FROM ent_agent_engagement e
                                                WHERE e.etablissement_id = d.etablissement_id AND e.agent_id = d.agent_id
                                                  AND e.id <> d.engagement_id AND e.du <= ent_jour_etablissement($1)
                                                  AND (e.au IS NULL OR e.au >= ent_jour_etablissement($1))))",
        )
        .bind(etab)
        .bind(partant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !parti {
            return Err(EntDbError::ConflitDossier(
                "les conversations se confient à partir du jour du départ enregistré",
            ));
        }
        let fils: Vec<FilARedistribuer> = sqlx::query_as(SQL_FILS)
            .bind(etab)
            .bind(partant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let texte: (String,) = sqlx::query_as(
            "SELECT (SELECT btrim(coalesce(left(pe.prenom, 40), '') || ' ' || upper(left(pe.nom, 1)) || '.')
                       FROM ent_personne pe WHERE pe.etablissement_id = $1 AND pe.user_id = $2 AND pe.fusionnee_dans IS NULL)
                    || ' a quitté l''établissement ; '
                    || (SELECT btrim(coalesce(left(pe.prenom, 40), '') || ' ' || upper(left(pe.nom, 1)) || '.')
                          FROM ent_personne pe WHERE pe.etablissement_id = $1 AND pe.user_id = $3 AND pe.fusionnee_dans IS NULL)
                    || ' reprend la conversation.'",
        )
        .bind(etab)
        .bind(partant)
        .bind(successeur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut bilan = BilanRedistribution::default();
        for f in &fils {
            if f.action == "clore" {
                sqlx::query(
                    "UPDATE ent_msg_fil SET etat = 'clos', clos_le = now() WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(f.fil_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                bilan.clos += 1;
                continue;
            }
            // Le suppléant qui succède au partant reste : il ne sort plus à la fin de l'absence.
            sqlx::query(
                "UPDATE ent_msg_participant SET qualite = 'successeur' WHERE etablissement_id = $1 AND fil_id = $2
                    AND personne_id = ent_msg_personne_du_compte($1, $3) AND qualite = 'suppleant' AND au IS NULL",
            )
            .bind(etab)
            .bind(f.fil_id)
            .bind(successeur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_msg_participant (id, etablissement_id, fil_id, personne_id, cote, qualite, raison)
                 VALUES (gen_random_uuid(), $1, $2, ent_msg_personne_du_compte($1, $3), 'etablissement', 'successeur', 'mission')
                 ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(f.fil_id)
            .bind(successeur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_msg_participant SET au = now(), motif_sortie = 'depart'
                  WHERE etablissement_id = $1 AND fil_id = $2 AND au IS NULL AND cote = 'etablissement'
                    AND boite_id IS NULL AND personne_id IN (SELECT id FROM ent_personne
                         WHERE etablissement_id = $1 AND user_id = $3)",
            )
            .bind(etab)
            .bind(f.fil_id)
            .bind(partant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_msg (id, etablissement_id, fil_id, auteur_user_id, corps, created_at, type)
                 VALUES ($1, $2, $3, $4, $5, clock_timestamp(), 'systeme')",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(f.fil_id)
            .bind(actor)
            .bind(&texte.0)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ent_msg_fil SET last_message_at = clock_timestamp() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(f.fil_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            bilan.redistribues += 1;
        }
        tx.commit().await.map_err(db)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_FILS_REDISTRIBUES.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: Uuid::new_v4(),
                eleve_id: None,
                // Des comptes et des nombres : ni noms, ni sujets.
                payload: json!({ "redistribues": bilan.redistribues, "clos": bilan.clos }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(bilan)
    }
}
