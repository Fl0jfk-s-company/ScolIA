//! Visio (socle 33), lot VI3 : résumé de présence **proposé** au professeur (jamais écrit dans l'appel, R-VI20),
//! historique de ses propres entrées, et dispositif « suit à distance » daté et sans motif (R-VI38).

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::visio_classe_acces::{est_personnel, seance_visio};
use crate::visio_vi1::journaliser;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Role;
use ent_visio::regles::statut_presence;
use ent_visio::Contexte;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, FromRow)]
pub struct PresenceVisio {
    pub eleve_id: Uuid,
    /// Prénom et nom, pour que la proposition se lise sans autre requête.
    pub nom: String,
    /// `present`, `retard`, `sorti_tot` ou `jamais_connecte` : une proposition.
    pub statut: String,
    pub minutes: i32,
    pub deconnexions: i32,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq, FromRow)]
pub struct DistanceVisio {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub leve_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EntreeHistorique {
    pub session_id: Uuid,
    pub contexte: String,
    pub entree_le: DateTime<Utc>,
    pub sortie_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDistance {
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    #[serde(default)]
    pub cours_ids: Vec<Uuid>,
}

impl PgEnt {
    /// Calcule le résumé d'une session de séance (VIS-160) : un statut par élève du public, présent si connecté, même
    /// caméra éteinte (R-VI21). Recalculable ; un résumé déjà transmis n'est pas réécrit.
    pub async fn visio_presence_resumer_a(
        &self,
        etab: Uuid,
        session_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        let seuil = i64::from(self.visio_reglages(etab).await?.retard_seuil_min);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s: Option<(Uuid, Option<DateTime<Utc>>, DateTime<Utc>, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT sa.contexte_id, se.fermee_le, se.debut_prevu, se.fin_prevue, sa.contexte FROM ent_visio_session se \
               JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
              WHERE se.etablissement_id = $1 AND se.id = $2",
        )
        .bind(etab)
        .bind(session_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (seance, fermee, debut, fin, contexte) = s.ok_or_else(introuvable)?;
        if contexte != Contexte::Seance.code() {
            return Err(refus("la présence ne se résume que pour une séance"));
        }
        let fin_effective = fermee.map_or(maintenant.min(fin), |f| f.min(fin));
        let duree = (fin_effective - debut).num_minutes().max(0);
        let eleves: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
            "SELECT DISTINCT a.eleve_id, k.user_id FROM ent_edt_seance s JOIN LATERAL ( \
                 SELECT p.eleve_id FROM ent_public_cours_jour(s.etablissement_id, s.jour, s.cours_id) p WHERE s.cours_id IS NOT NULL \
                 UNION SELECT f.eleve_id FROM ent_affectation f WHERE s.cours_id IS NULL AND f.etablissement_id = s.etablissement_id \
                    AND f.classe_id = s.classe_id AND f.date_debut <= s.jour AND (f.date_fin IS NULL OR f.date_fin >= s.jour)) a ON true \
               LEFT JOIN ent_eleve_compte k ON k.etablissement_id = s.etablissement_id AND k.eleve_id = a.eleve_id \
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(seance)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut n = 0;
        for (eleve, compte) in eleves {
            let parts: Vec<(DateTime<Utc>, Option<DateTime<Utc>>, i32)> = match compte {
                Some(u) => sqlx::query_as(
                    "SELECT entree_le, sortie_le, deconnexions FROM ent_visio_participation \
                      WHERE etablissement_id = $1 AND session_id = $2 AND personne_id = $3 AND admis_par IS NOT NULL ORDER BY entree_le",
                )
                .bind(etab)
                .bind(session_id)
                .bind(u)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?,
                None => Vec::new(),
            };
            // Minutes connectées dans l'horaire, sans compter deux fois un recouvrement.
            let mut curseur = debut;
            let mut connecte = Duration::zero();
            let mut derniere_sortie = debut;
            for (e, so, _) in &parts {
                let e = (*e).max(curseur);
                let so = so.unwrap_or(fin_effective).min(fin_effective);
                if so > e {
                    connecte += so - e;
                    curseur = so;
                }
                derniere_sortie = derniere_sortie.max(so);
            }
            let minutes = connecte.num_minutes();
            let entree = parts.first().map(|p| (p.0 - debut).num_minutes().max(0));
            let avant_fin = (fin_effective - derniere_sortie).num_minutes().max(0);
            let statut = statut_presence(minutes, duree, entree, avant_fin, seuil);
            let deconnexions = parts.len().saturating_sub(1) as i32;
            n += sqlx::query(
                "INSERT INTO ent_visio_presence_resume (etablissement_id, session_id, eleve_id, statut, minutes, deconnexions, calcule_le) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id, session_id, eleve_id) DO UPDATE SET \
                   statut = EXCLUDED.statut, minutes = EXCLUDED.minutes, deconnexions = EXCLUDED.deconnexions, calcule_le = EXCLUDED.calcule_le \
                  WHERE ent_visio_presence_resume.transmis_le IS NULL",
            )
            .bind(etab)
            .bind(session_id)
            .bind(eleve)
            .bind(statut.code())
            .bind(minutes as i32)
            .bind(deconnexions)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        }
        journaliser(
            &mut tx,
            etab,
            None,
            Some(session_id),
            None,
            "presence",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// La proposition d'appel d'une séance (VIS-161, VIS-162), pour le professeur de la séance à la date ou la vie
    /// scolaire. **Rien n'est écrit dans l'appel** (R-VI20). Liste vide : pas de visio close pour cette séance.
    pub async fn visio_presence_seance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<Vec<PresenceVisio>, EntDbError> {
        if !est_personnel(role) || !self.visio_peut_animer(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, _, _, prof, _) = seance_visio(&mut tx, etab, seance_id).await?;
        if prof != actor && !suit_la_vie_scolaire(role) {
            return Err(introuvable());
        }
        let l = sqlx::query_as(
            "SELECT DISTINCT ON (r.eleve_id) r.eleve_id, btrim(concat_ws(' ', el.prenom, el.nom)) AS nom, r.statut, r.minutes, r.deconnexions \
               FROM ent_visio_presence_resume r \
               JOIN ent_eleve el ON el.etablissement_id = r.etablissement_id AND el.id = r.eleve_id \
               JOIN ent_visio_session se ON se.etablissement_id = r.etablissement_id AND se.id = r.session_id \
               JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
              WHERE r.etablissement_id = $1 AND sa.contexte = 'seance' AND sa.contexte_id = $2 ORDER BY r.eleve_id, se.ouverte_le DESC",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Ses propres entrées et sorties (VIS-163).
    pub async fn visio_historique(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<EntreeHistorique>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as(
            "SELECT p.session_id, sa.contexte, p.entree_le, p.sortie_le FROM ent_visio_participation p \
               JOIN ent_visio_session se ON se.etablissement_id = p.etablissement_id AND se.id = p.session_id \
               JOIN ent_visio_salle sa ON sa.etablissement_id = se.etablissement_id AND sa.id = se.salle_id \
              WHERE p.etablissement_id = $1 AND p.personne_id = $2 ORDER BY p.entree_le DESC LIMIT 100",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Poser un dispositif « suit à distance » daté (VIS-246) : vie scolaire et direction, tous cours ou certains ; un
    /// professeur, pour un seul de ses cours et un seul jour (VIS-164). **Aucun motif.**
    pub async fn visio_distance_poser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        n: NouvelleDistance,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        if !est_personnel(role) || !self.visio_peut_animer(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        if n.au < n.du
            || n.au > n.du + Duration::days(366)
            || n.du < domain_eleve::horloge::date_paris(maintenant) - Duration::days(1)
        {
            return Err(refus("période invalide"));
        }
        self.exiger_eleve_visible(etab, actor, role, n.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !suit_la_vie_scolaire(role) {
            let (sien,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_edt_seance s WHERE s.etablissement_id = $1 AND s.jour = $2 AND s.cours_id = $3 \
                   AND COALESCE(s.remplacant_user_id, s.prof_user_id) = $4 \
                   AND EXISTS (SELECT 1 FROM ent_public_cours_jour($1, s.jour, s.cours_id, NULL, $5) p))",
            )
            .bind(etab)
            .bind(n.du)
            .bind(n.cours_ids.first().copied().unwrap_or_default())
            .bind(actor)
            .bind(n.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n.du != n.au || n.cours_ids.len() != 1 || !sien {
                return Err(EntDbError::Forbidden);
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_visio_distance (id, etablissement_id, eleve_id, du, au, pose_par, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.eleve_id)
        .bind(n.du)
        .bind(n.au)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for cours in &n.cours_ids {
            sqlx::query(
                "INSERT INTO ent_visio_distance_cours (etablissement_id, distance_id, cours_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(cours)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(actor),
            "distance",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Lever ou prolonger (VIS-247) : `au` nouveau, ou `None` pour lever.
    pub async fn visio_distance_modifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        au: Option<NaiveDate>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !suit_la_vie_scolaire(role) || !self.visio_peut_animer(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_visio_distance SET au = COALESCE($3, au), leve_le = CASE WHEN $3 IS NULL THEN $4 END, \
               leve_par = CASE WHEN $3 IS NULL THEN $5 END \
              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL AND ($3 IS NULL OR ($3 >= du AND $3 <= du + 366))",
        )
        .bind(etab)
        .bind(id)
        .bind(au)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(actor),
            "distance",
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les élèves à distance entre deux dates (VIS-248) : la vie scolaire les voit tous, un professeur ceux de ses
    /// séances. Sans motif : il n'en existe pas.
    pub async fn visio_distances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<DistanceVisio>, EntDbError> {
        if !est_personnel(role) || !self.visio_peut_animer(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as(
            "SELECT d.id, d.eleve_id, d.du, d.au, d.leve_le FROM ent_visio_distance d \
              WHERE d.etablissement_id = $1 AND d.leve_le IS NULL AND d.du <= $3 AND d.au >= $2 AND ($4 OR EXISTS ( \
                SELECT 1 FROM ent_edt_seance s WHERE s.etablissement_id = d.etablissement_id AND s.jour BETWEEN GREATEST(d.du, $2) AND LEAST(d.au, $3) \
                  AND COALESCE(s.remplacant_user_id, s.prof_user_id) = $5 \
                  AND (NOT EXISTS (SELECT 1 FROM ent_visio_distance_cours c WHERE c.etablissement_id = d.etablissement_id AND c.distance_id = d.id) \
                       OR EXISTS (SELECT 1 FROM ent_visio_distance_cours c WHERE c.etablissement_id = d.etablissement_id AND c.distance_id = d.id AND c.cours_id = s.cours_id)) \
                  AND EXISTS (SELECT 1 FROM ent_public_cours_jour(s.etablissement_id, s.jour, s.cours_id, NULL, d.eleve_id) p))) \
              ORDER BY d.du, d.eleve_id",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(suit_la_vie_scolaire(role))
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}

fn suit_la_vie_scolaire(role: &str) -> bool {
    matches!(
        Role::parse(role),
        Some(Role::Admin | Role::Direction | Role::Cpe)
    )
}
