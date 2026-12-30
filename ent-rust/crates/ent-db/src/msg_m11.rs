//! Messagerie, lot M11a (`docs/socles/16_MESSAGERIE.md` §15, R-M38, MSG-149) : conservation et droits des personnes.
//!
//! * **Départ de l'élève** (§15.7) : ses fils (et ceux de ses responsables) sont **clos** (jamais les fils gelés).
//! * **Lot d'élimination** (§15.3, §15.4) : la direction fige la liste des fils **clos** dont la durée est échue
//!   (3 mois pour les fils famille, élève, classe ; 12 mois pour les fils internes, d'équipe, système et le carnet).
//!   Jamais un fil gelé (§15.6, le gel est prioritaire), jamais C3 (règle de la profession, socles 34 et 36), jamais une boîte.
//!   Le lot doit recevoir le **visa** du service d'archives (référence saisie, R40) ; ce lot ne **détruit rien** : l'exécution
//!   physique (dépendances, pièces du stockage objet) reste à faire et ne partira que d'un lot visé.
//! * **Droit d'accès** (RGPD art. 15) : chacun exporte ses propres échanges, **dans les fils que l'écran lui montre** (même
//!   contrôle de lecture, R-M2) ; un message différé non remis n'y figure pas ; les auteurs tiers (autre parent, autre élève)
//!   sont remplacés par « autre participant », les personnels restent nommés par prénom et initiale.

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
pub struct LotElimination {
    pub lot_id: Option<Uuid>,
    pub nb_fils: i64,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct MessageExporte {
    pub auteur: String,
    pub corps: String,
    pub envoye_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilExporte {
    pub fil_id: Uuid,
    pub sujet: String,
    pub nature: String,
    pub messages: Vec<MessageExporte>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportMessagerie {
    pub fils: Vec<FilExporte>,
}

/// Fils échus, hors gel, hors C3, hors boîte, hors lot vivant.
const SQL_ECHUS: &str = "SELECT f.id AS fil_id, f.nature, f.clos_le
   FROM ent_msg_fil f
  WHERE f.etablissement_id = $1 AND f.etat = 'clos' AND f.sensibilite <> 'C3' AND f.nature <> 'boite'
    AND f.clos_le IS NOT NULL
    AND f.clos_le <= now() - make_interval(months => CASE WHEN f.nature IN ('interne', 'equipe', 'systeme', 'carnet') THEN 12 ELSE 3 END)
    AND NOT EXISTS (SELECT 1 FROM ent_msg_purge_lot_fil lf
                      JOIN ent_msg_purge_lot l ON l.etablissement_id = lf.etablissement_id AND l.id = lf.lot_id
                     WHERE lf.etablissement_id = f.etablissement_id AND lf.fil_id = f.id AND l.etat IN ('propose', 'vise'))
  ORDER BY f.clos_le, f.id";

impl PgEnt {
    /// §15.7 : clôt les fils ouverts de l'élève qui part. Retourne le nombre de fils clos.
    pub async fn clore_fils_eleve_sorti_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<u64, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_msg_fil SET etat = 'clos', clos_le = now()
              WHERE etablissement_id = $1 AND eleve_id = $2 AND etat = 'ouvert' AND nature IN ('famille', 'eleve', 'carnet')",
        )
        .bind(etab)
        .bind(eleve_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_FILS_CLOS_SORTIE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: Uuid::new_v4(),
                eleve_id: Some(eleve_id),
                payload: json!({ "clos": n }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(n)
    }

    /// §15.3 : fige un lot d'élimination (direction). Sans fil échu, aucun lot n'est créé.
    pub async fn proposer_lot_elimination_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<LotElimination, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fils: Vec<(Uuid, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(SQL_ECHUS)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        if fils.is_empty() {
            return Ok(LotElimination {
                lot_id: None,
                nb_fils: 0,
            });
        }
        let lot = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_msg_purge_lot (id, etablissement_id, cree_par_user_id) VALUES ($1, $2, $3)")
            .bind(lot)
            .bind(etab)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (fil, nature, clos) in &fils {
            sqlx::query(
                "INSERT INTO ent_msg_purge_lot_fil (etablissement_id, lot_id, fil_id, nature, clos_le) VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(etab)
            .bind(lot)
            .bind(fil)
            .bind(nature)
            .bind(clos)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(LotElimination {
            lot_id: Some(lot),
            nb_fils: fils.len() as i64,
        })
    }

    /// §15.4 : vise le lot. Les fils devenus gelés ou rouverts depuis la proposition sont **retirés** du lot (le gel prime).
    pub async fn viser_lot_elimination_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot_id: Uuid,
        visa_reference: &str,
    ) -> Result<LotElimination, EntDbError> {
        self.exiger_direction_msg(role).await?;
        let visa = visa_reference.trim();
        if !(3..=200).contains(&visa.chars().count()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_msg_purge_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if etat.map(|e| e.0).as_deref() != Some("propose") {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "DELETE FROM ent_msg_purge_lot_fil lf WHERE lf.etablissement_id = $1 AND lf.lot_id = $2
                AND NOT EXISTS (SELECT 1 FROM ent_msg_fil f WHERE f.etablissement_id = lf.etablissement_id
                                  AND f.id = lf.fil_id AND f.etat = 'clos' AND f.sensibilite <> 'C3')",
        )
        .bind(etab)
        .bind(lot_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (n,): (i64,) =
            sqlx::query_as("SELECT count(*) FROM ent_msg_purge_lot_fil WHERE etablissement_id = $1 AND lot_id = $2")
                .bind(etab)
                .bind(lot_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if n == 0 {
            sqlx::query("UPDATE ent_msg_purge_lot SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            return Ok(LotElimination {
                lot_id: Some(lot_id),
                nb_fils: 0,
            });
        }
        sqlx::query(
            "UPDATE ent_msg_purge_lot SET etat = 'vise', visa_reference = $3, vise_par_user_id = $4, vise_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot_id)
        .bind(visa)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.events
            .publish(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::MESSAGERIE_LOT_ELIMINATION_VISE.to_string(),
                aggregate: AggregateKind::MsgFil,
                aggregate_id: lot_id,
                eleve_id: None,
                payload: json!({ "fils": n }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
        Ok(LotElimination {
            lot_id: Some(lot_id),
            nb_fils: n,
        })
    }

    /// RGPD art. 15 : les échanges du compte, dans les fils où il a participé, pendant sa participation, et que le contrôle
    /// de lecture de l'écran (`actor_can_access_fils_lot`, donc `ent_msg_fil_lisible`) lui ouvre **aujourd'hui** : lien
    /// suspendu, interdiction de communication ou participation suspendue, rien n'est exporté.
    pub async fn exporter_mes_echanges_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ExportMessagerie, EntDbError> {
        let fils: Vec<(Uuid, String, String, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>)> =
            sqlx::query_as(
                "SELECT f.id, f.sujet, f.nature, min(p.du) AS du,
                        CASE WHEN bool_or(p.au IS NULL) THEN NULL ELSE max(p.au) END AS au
                   FROM ent_msg_fil f
                   JOIN ent_msg_participant p ON p.etablissement_id = f.etablissement_id AND p.fil_id = f.id
                   JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
                  WHERE f.etablissement_id = $1 AND pe.user_id = $2 AND f.sensibilite <> 'C3'
                  GROUP BY f.id, f.sujet, f.nature ORDER BY min(p.du), f.id",
            )
            .bind(etab)
            .bind(actor)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
            .await
            .map_err(db)?;
        let ids: Vec<Uuid> = fils.iter().map(|f| f.0).collect();
        let lisibles = self
            .actor_can_access_fils_lot(
                etab,
                actor,
                role,
                &self.messages.get_fils_lot(etab, &ids).await?,
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut out = Vec::with_capacity(fils.len());
        for (fil_id, sujet, nature, du, au) in fils.into_iter().filter(|f| lisibles.contains(&f.0))
        {
            let messages: Vec<MessageExporte> = sqlx::query_as(
                "SELECT CASE WHEN m.auteur_user_id = $3 THEN 'vous'
                             WHEN m.type = 'systeme' THEN 'système'
                             WHEN EXISTS (SELECT 1 FROM ent_membership mb WHERE mb.etablissement_id = m.etablissement_id
                                            AND mb.user_id = m.auteur_user_id AND mb.role NOT IN ('parent', 'eleve'))
                                  THEN coalesce((SELECT btrim(coalesce(left(pe.prenom, 40), '') || ' ' || upper(left(pe.nom, 1)) || '.')
                                                   FROM ent_personne pe WHERE pe.etablissement_id = m.etablissement_id
                                                    AND pe.user_id = m.auteur_user_id AND pe.fusionnee_dans IS NULL LIMIT 1), 'personnel')
                             ELSE 'autre participant' END AS auteur,
                        m.corps, m.created_at AS envoye_le
                   FROM ent_msg m
                  WHERE m.etablissement_id = $1 AND m.fil_id = $2 AND m.retire_le IS NULL
                    AND (m.remise_prevue_le IS NULL OR m.remise_prevue_le <= now())
                    AND m.created_at >= $4
                    AND ($5::timestamptz IS NULL OR coalesce(m.remise_prevue_le, m.created_at) <= $5)
                  ORDER BY m.created_at, m.id",
            )
            .bind(etab)
            .bind(fil_id)
            .bind(actor)
            .bind(du)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(FilExporte {
                fil_id,
                sujet,
                nature,
                messages,
            });
        }
        Ok(ExportMessagerie { fils: out })
    }
}
