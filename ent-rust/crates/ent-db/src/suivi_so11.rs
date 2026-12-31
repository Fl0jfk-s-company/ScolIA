//! Socle 36, lot SO11 : **conservation** (N-0). Conception : `docs/socles/36_SUIVI_SOCIAL.md` §18, SOC-242, SOC-243 ; R-SOC23.
//!
//! * Les durées sont des **propositions à valider par le DPO et un juriste** : l'établissement peut les fixer (mois, par catégorie),
//!   sinon la valeur proposée s'applique. Catégories couvertes : préoccupation sans suite (12 mois après l'orientation), demande
//!   d'élève close (12 mois après la clôture), rendez-vous soldé (12 mois), journal des accès (36 mois).
//! * **Rien ne se détruit seul** : le serveur calcule les échéances, un humain (`suivi.conservation.gerer`) détruit, objet par objet
//!   (ou le journal des accès par période). L'objet doit être échu au moment de l'appel.
//! * Chaque destruction est inscrite au **journal des destructions**, sans contenu, en ajout seul, hors rétention.
//! * Après une restauration de sauvegarde, `conservation_rejouer` rejoue le journal : un objet détruit puis restauré est détruit de
//!   nouveau avant toute réouverture (CSOC-24).
//! * Hors du lot : copies d'IP et de signalement (majorité + 1 an, sauf procédure judiciaire connue : décision en attente), dossiers
//!   de niveaux 1 et 2 (lots SO5 à SO8).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use uuid::Uuid;

pub const CATEGORIES: [&str; 4] = [
    "preoccupation_sans_suite",
    "demande",
    "rdv",
    "journal_acces",
];

/// Durée proposée par la conception (mois), tant que l'établissement n'en a pas fixé.
pub fn duree_proposee(categorie: &str) -> i32 {
    match categorie {
        "journal_acces" => 36,
        _ => 12,
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct DureeConservation {
    pub categorie: String,
    pub mois: i32,
    /// Vrai si c'est la valeur proposée par la conception, pas un choix de l'établissement.
    pub proposee: bool,
}

/// Une échéance à revoir : un objet échu, ou le journal des accès (objet vide, `nombre` lignes à détruire).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Echeance {
    pub categorie: String,
    pub objet_id: Option<Uuid>,
    pub echeance: DateTime<Utc>,
    pub nombre: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Destruction {
    pub id: Uuid,
    pub categorie: String,
    pub objet_id: Option<Uuid>,
    pub echeance: DateTime<Utc>,
    pub le: DateTime<Utc>,
}

impl PgEnt {
    async fn cons_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::SuiviConservationGerer)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn cons_durees(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
    ) -> Result<Vec<DureeConservation>, EntDbError> {
        let fixees: Vec<(String, i32)> = sqlx::query_as(
            "SELECT categorie, mois FROM ent_sui_conservation_duree WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(CATEGORIES
            .iter()
            .map(|c| {
                let f = fixees.iter().find(|(k, _)| k == c).map(|(_, m)| *m);
                DureeConservation {
                    categorie: (*c).to_string(),
                    mois: f.unwrap_or_else(|| duree_proposee(c)),
                    proposee: f.is_none(),
                }
            })
            .collect())
    }

    fn cons_mois(durees: &[DureeConservation], categorie: &str) -> i32 {
        durees
            .iter()
            .find(|d| d.categorie == categorie)
            .map_or_else(|| duree_proposee(categorie), |d| d.mois)
    }

    pub async fn conservation_durees_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DureeConservation>, EntDbError> {
        self.cons_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = Self::cons_durees(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Fixe la durée d'une catégorie (1 à 240 mois).
    pub async fn conservation_duree_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie: &str,
        mois: i32,
    ) -> Result<(), EntDbError> {
        self.cons_exiger(etab, acteur, role).await?;
        if !CATEGORIES.contains(&categorie) || !(1..=240).contains(&mois) {
            return Err(refus("catégorie inconnue ou durée hors de 1 à 240 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sui_conservation_duree (etablissement_id, categorie, mois, modifie_par_user_id) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id, categorie) DO UPDATE SET mois = EXCLUDED.mois, modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = now()",
        )
        .bind(etab)
        .bind(categorie)
        .bind(mois)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "conservation_duree",
            None,
            Some(categorie),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Échéances à revoir (SOC-242) : objets échus selon les durées en vigueur, puis le journal des accès.
    pub async fn conservation_echeances(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Echeance>, EntDbError> {
        self.cons_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = Self::cons_durees(&mut tx, etab).await?;
        let v = Self::cons_echues(&mut tx, etab, &d).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    async fn cons_echues(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        d: &[DureeConservation],
    ) -> Result<Vec<Echeance>, EntDbError> {
        let lignes: Vec<(String, Option<Uuid>, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT 'preoccupation_sans_suite', o.preoccupation_id, o.oriente_le + make_interval(months => $2), 1::bigint \
               FROM ent_sui_preoccupation_orientation o \
              WHERE o.etablissement_id = $1 AND o.orientation_code = 'sans_suite' \
                AND o.oriente_le + make_interval(months => $2) < now() \
                AND NOT EXISTS (SELECT 1 FROM ent_ip_dossier_preoccupation l WHERE l.etablissement_id = o.etablissement_id AND l.preoccupation_id = o.preoccupation_id) \
                AND NOT EXISTS (SELECT 1 FROM ent_sui_preoccupation_ajout a WHERE a.etablissement_id = o.etablissement_id \
                                  AND a.liee_a_preoccupation_id = o.preoccupation_id AND a.preoccupation_id <> o.preoccupation_id) \
             UNION ALL \
             SELECT 'demande', s.demande_id, s.le + make_interval(months => $3), 1::bigint \
               FROM ent_sui_demande_suite s \
              WHERE s.etablissement_id = $1 AND s.nature = 'cloture' AND s.le + make_interval(months => $3) < now() \
             UNION ALL \
             SELECT 'rdv', r.id, r.etat_le + make_interval(months => $4), 1::bigint \
               FROM ent_sui_rdv r \
              WHERE r.etablissement_id = $1 AND r.etat IN ('annule', 'absent', 'tenu') AND r.etat_le + make_interval(months => $4) < now() \
             UNION ALL \
             SELECT 'journal_acces', NULL::uuid, now() - make_interval(months => $5), count(*) \
               FROM ent_sui_acces j WHERE j.etablissement_id = $1 AND j.le < now() - make_interval(months => $5) HAVING count(*) > 0 \
             ORDER BY 3, 2",
        )
        .bind(etab)
        .bind(Self::cons_mois(d, "preoccupation_sans_suite"))
        .bind(Self::cons_mois(d, "demande"))
        .bind(Self::cons_mois(d, "rdv"))
        .bind(Self::cons_mois(d, "journal_acces"))
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(categorie, objet_id, echeance, nombre)| Echeance {
                categorie,
                objet_id,
                echeance,
                nombre,
            })
            .collect())
    }

    /// Supprime l'objet (et ses dépendances) ; renvoie le nombre d'objets principaux supprimés. Suppose `ent.sui_destruction = 'on'`.
    async fn cons_supprimer(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        categorie: &str,
        objet: Option<Uuid>,
        avant: Option<DateTime<Utc>>,
    ) -> Result<u64, EntDbError> {
        let sup = |sql: &'static str, id: Uuid| sqlx::query(sql).bind(etab).bind(id);
        match (categorie, objet, avant) {
            ("preoccupation_sans_suite", Some(id), _) => {
                sup("DELETE FROM ent_sui_preoccupation_ajout WHERE etablissement_id = $1 AND (preoccupation_id = $2 OR liee_a_preoccupation_id = $2)", id)
                    .execute(&mut *conn).await.map_err(db)?;
                for t in [
                    "DELETE FROM ent_sui_preoccupation_escalade WHERE etablissement_id = $1 AND preoccupation_id = $2",
                    "DELETE FROM ent_sui_preoccupation_prise WHERE etablissement_id = $1 AND preoccupation_id = $2",
                    "DELETE FROM ent_sui_preoccupation_orientation WHERE etablissement_id = $1 AND preoccupation_id = $2",
                    // Captures jointes : la clé part avec la préoccupation, l'objet est marqué supprimé au registre.
                    "WITH p AS (DELETE FROM ent_sui_preoccupation_piece WHERE etablissement_id = $1 AND preoccupation_id = $2 RETURNING objet_id) \
                     UPDATE ent_objet o SET supprime_le = now() FROM p WHERE o.etablissement_id = $1 AND o.id = p.objet_id AND o.supprime_le IS NULL",
                ] {
                    sup(t, id).execute(&mut *conn).await.map_err(db)?;
                }
                let r = sup(
                    "DELETE FROM ent_sui_preoccupation WHERE etablissement_id = $1 AND id = $2",
                    id,
                )
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                Ok(r.rows_affected())
            }
            ("demande", Some(id), _) => {
                sup(
                    "DELETE FROM ent_sui_rdv WHERE etablissement_id = $1 AND demande_id = $2",
                    id,
                )
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                sup("DELETE FROM ent_sui_demande_suite WHERE etablissement_id = $1 AND demande_id = $2", id)
                    .execute(&mut *conn).await.map_err(db)?;
                let r = sup(
                    "DELETE FROM ent_sui_demande WHERE etablissement_id = $1 AND id = $2",
                    id,
                )
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                Ok(r.rows_affected())
            }
            ("rdv", Some(id), _) => {
                let r = sup(
                    "DELETE FROM ent_sui_rdv WHERE etablissement_id = $1 AND id = $2",
                    id,
                )
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                Ok(r.rows_affected())
            }
            ("journal_acces", None, Some(avant)) => {
                let r = sqlx::query(
                    "DELETE FROM ent_sui_acces WHERE etablissement_id = $1 AND le < $2",
                )
                .bind(etab)
                .bind(avant)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                Ok(r.rows_affected())
            }
            _ => Err(refus("destruction inconnue")),
        }
    }

    async fn cons_autoriser_suppression(conn: &mut sqlx::PgConnection) -> Result<(), EntDbError> {
        sqlx::query("SELECT set_config('ent.sui_destruction', 'on', true)")
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        Ok(())
    }

    /// Détruit un objet échu (SOC-242) : décision humaine, journalisée sans contenu. Pour le journal des accès, `objet` est vide et
    /// la destruction porte sur tout ce qui est antérieur à l'échéance en vigueur.
    pub async fn conservation_detruire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        categorie: &str,
        objet: Option<Uuid>,
    ) -> Result<u64, EntDbError> {
        self.cons_exiger(etab, acteur, role).await?;
        if !CATEGORIES.contains(&categorie) || (categorie == "journal_acces") != objet.is_none() {
            return Err(refus("catégorie ou objet incohérent"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = Self::cons_durees(&mut tx, etab).await?;
        let echues = Self::cons_echues(&mut tx, etab, &d).await?;
        let Some(e) = echues
            .into_iter()
            .find(|e| e.categorie == categorie && e.objet_id == objet)
        else {
            // Rien d'échu : l'objet n'existe pas, ou n'a pas atteint son échéance.
            return Err(conflit(
                "rien à détruire : objet inconnu ou échéance non atteinte",
            ));
        };
        let avant = (categorie == "journal_acces").then_some(e.echeance);
        Self::cons_autoriser_suppression(&mut tx).await?;
        sqlx::query(
            "INSERT INTO ent_sui_destruction (id, etablissement_id, categorie, objet_id, avant, echeance, par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(categorie)
        .bind(objet)
        .bind(avant)
        .bind(e.echeance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let n = Self::cons_supprimer(&mut tx, etab, categorie, objet, avant).await?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "protection",
            "conservation_detruit",
            objet,
            Some(categorie),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Copie hors de la base (SOC-243) ; la tâche de fond rattrape un échec.
        if let Err(e) = self.conservation_copier_registre(etab).await {
            tracing::error!(etablissement = %etab, erreur = %e, "registre des destructions non copié");
        }
        Ok(n)
    }

    /// Journal des destructions (sans contenu), le plus récent d'abord.
    pub async fn conservation_journal(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Destruction>, EntDbError> {
        self.cons_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, Option<Uuid>, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, categorie, objet_id, echeance, le FROM ent_sui_destruction WHERE etablissement_id = $1 ORDER BY le DESC, id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, categorie, objet_id, echeance, le)| Destruction {
                id,
                categorie,
                objet_id,
                echeance,
                le,
            })
            .collect())
    }

    /// Rejoue le journal des destructions après une restauration (SOC-243, CSOC-24) : tout objet détruit puis revenu est détruit de
    /// nouveau. Appelée par le worker avant la réouverture du service, jamais par un utilisateur. Renvoie le nombre de lignes retirées.
    pub async fn conservation_rejouer(&self, etab: Uuid) -> Result<u64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, Option<Uuid>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT categorie, objet_id, avant FROM ent_sui_destruction WHERE etablissement_id = $1 ORDER BY le, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::cons_autoriser_suppression(&mut tx).await?;
        let mut total = 0;
        for (categorie, objet, avant) in l {
            total += Self::cons_supprimer(&mut tx, etab, &categorie, objet, avant).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(total)
    }
}
