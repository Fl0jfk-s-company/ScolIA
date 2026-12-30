//! Socle 31, lot AU10 : bilans des règles sur douze mois, retours des destinataires et purge du journal nominatif.
//! Les comptes par mois sont calculés tant que le journal les permet, puis gardés ; aucun nom n'y figure.

use chrono::{Datelike, NaiveDate, Utc};
use ent_types::regles::{BilanMoisDto, BilanRegleDto, BilanReglesDto, RetourRegleBody};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::afaire::{fermer_tache, FermetureTache, MotifClotureAfaire};
use crate::personnels::{db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Journal nominatif : un peu plus d'un an, pour que les règles « une fois par an » voient encore leur dernier passage.
pub const JOURNAL_JOURS: i64 = 400;
/// Mois recalculés à partir du journal : tous leurs passages sont plus récents que [`JOURNAL_JOURS`].
const MOIS_RECALCULES: u32 = 12;

fn premier_du_mois(j: NaiveDate) -> NaiveDate {
    j.with_day(1).unwrap_or(j)
}

/// Les `n` mois finissant par celui de `jour`, du plus ancien au plus récent.
fn derniers_mois(jour: NaiveDate, n: u32) -> Vec<NaiveDate> {
    (0..n)
        .rev()
        .filter_map(|k| premier_du_mois(jour).checked_sub_months(chrono::Months::new(k)))
        .collect()
}

async fn calculer(
    conn: &mut PgConnection,
    etab: Uuid,
    depuis: NaiveDate,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_auto_regle_bilan (etablissement_id, regle_id, mois, effets, faites, non_pertinentes, revisions, calcule_le)
         SELECT x.etablissement_id, v.regle_id, date_trunc('month', ent_aujourdhui_etab(x.etablissement_id, x.cree_le))::date AS mois,
                count(*),
                count(*) FILTER (WHERE EXISTS (SELECT 1 FROM ent_afaire t WHERE t.etablissement_id = x.etablissement_id
                         AND t.nature_code = 'regles.tache' AND t.objet_id = x.id AND t.etat = 'faite')),
                count(*) FILTER (WHERE EXISTS (SELECT 1 FROM ent_auto_regle_retour r WHERE r.etablissement_id = x.etablissement_id
                         AND r.execution_id = x.id AND r.nature = 'non_pertinente')),
                count(*) FILTER (WHERE EXISTS (SELECT 1 FROM ent_auto_regle_retour r WHERE r.etablissement_id = x.etablissement_id
                         AND r.execution_id = x.id AND r.nature = 'revision')),
                now()
           FROM ent_auto_regle_execution x
           JOIN ent_auto_regle_version v ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
          WHERE x.etablissement_id = $1 AND x.resultat = 'effets_produits' AND x.cree_le >= $2::date - interval '2 days'
                AND ent_aujourdhui_etab(x.etablissement_id, x.cree_le) >= $2
          GROUP BY x.etablissement_id, v.regle_id, mois
         ON CONFLICT (etablissement_id, regle_id, mois) DO UPDATE
            SET effets = excluded.effets, faites = excluded.faites, non_pertinentes = excluded.non_pertinentes,
                revisions = excluded.revisions, calcule_le = excluded.calcule_le",
    )
    .bind(etab)
    .bind(depuis)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Douze mois de bilan par règle (AUT-109, AUT-159, AUT-243) : des comptes, sans nom.
    pub async fn regles_bilan(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<BilanReglesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, ent_auth::Action::AutomatismesLire)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mois = derniers_mois(jour, MOIS_RECALCULES);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        calculer(&mut tx, etab, mois[0]).await?;
        let lignes = sqlx::query(
            "SELECT r.id, r.titre, NOT EXISTS (SELECT 1 FROM ent_auto_regle_version v WHERE v.etablissement_id = r.etablissement_id
                        AND v.regle_id = r.id AND v.etat <> 'archivee') AS archivee,
                    b.mois, b.effets, b.faites, b.non_pertinentes, b.revisions
               FROM ent_auto_regle r
               LEFT JOIN ent_auto_regle_bilan b ON b.etablissement_id = r.etablissement_id AND b.regle_id = r.id AND b.mois >= $2
              WHERE r.etablissement_id = $1
              ORDER BY r.cree_le DESC, r.id, b.mois",
        )
        .bind(etab)
        .bind(mois[0])
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let vide: Vec<BilanMoisDto> = mois
            .iter()
            .map(|m| BilanMoisDto {
                mois: m.format("%Y-%m").to_string(),
                ..Default::default()
            })
            .collect();
        let mut regles: Vec<BilanRegleDto> = Vec::new();
        for l in lignes {
            let id: Uuid = l.get("id");
            if regles.last().is_none_or(|r| r.regle_id != id) {
                regles.push(BilanRegleDto {
                    regle_id: id,
                    titre: l.get("titre"),
                    archivee: l.get("archivee"),
                    mois: vide.clone(),
                    a_revoir: false,
                });
            }
            let Some(m) = l.get::<Option<NaiveDate>, _>("mois") else {
                continue;
            };
            let Some(i) = mois.iter().position(|x| *x == m) else {
                continue;
            };
            if let Some(r) = regles.last_mut() {
                let c = &mut r.mois[i];
                c.effets = i64::from(l.get::<i32, _>("effets"));
                c.faites = i64::from(l.get::<i32, _>("faites"));
                c.non_pertinentes = i64::from(l.get::<i32, _>("non_pertinentes"));
                c.revisions = i64::from(l.get::<i32, _>("revisions"));
            }
        }
        // Une règle archivée sans activité sur la période n'apprend rien.
        regles.retain(|r| !r.archivee || r.mois.iter().any(|m| m.effets > 0));
        for r in &mut regles {
            let effets: i64 = r.mois.iter().map(|m| m.effets).sum();
            let faites: i64 = r.mois.iter().map(|m| m.faites).sum();
            r.a_revoir = !r.archivee && effets >= 10 && faites * 10 < effets;
        }
        Ok(BilanReglesDto {
            regles,
            journal_jours: JOURNAL_JOURS,
        })
    }

    /// Retour du destinataire d'une tâche issue d'une règle (AUT-167, AUT-168). `non_pertinente` retire la tâche ;
    /// `revision` la laisse et prévient la personne propriétaire de la règle. Rejouable sans doublon.
    pub async fn regle_retour(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        afaire: Uuid,
        b: &RetourRegleBody,
    ) -> Result<(), EntDbError> {
        if !["non_pertinente", "revision"].contains(&b.nature.as_str()) {
            return Err(invalide("retour inconnu"));
        }
        if ![
            "deja_traite",
            "donnee_fausse",
            "pas_concerne",
            "trop_frequent",
            "autre",
        ]
        .contains(&b.motif.as_str())
        {
            return Err(invalide("motif inconnu"));
        }
        let files: Vec<String> = self
            .acces_files(etab, actor, role)
            .await?
            .iter()
            .map(|a| a.file.code.to_string())
            .collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // La tâche n'est trouvée que par un de ses destinataires (elle-même ou sa file) : sinon elle n'existe pas pour lui.
        let exec: Option<Uuid> = sqlx::query_scalar(
            "SELECT t.objet_id FROM ent_afaire t
              WHERE t.etablissement_id = $1 AND t.id = $2 AND t.nature_code = 'regles.tache'
                AND EXISTS (SELECT 1 FROM ent_afaire_destinataire d WHERE d.etablissement_id = t.etablissement_id AND d.afaire_id = t.id
                             AND d.retire_le IS NULL AND (d.compte_id = $3 OR d.file_code = ANY($4)))",
        )
        .bind(etab)
        .bind(afaire)
        .bind(actor)
        .bind(&files)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let exec = exec.ok_or_else(introuvable)?;
        let n = sqlx::query(
            "INSERT INTO ent_auto_regle_retour (id, etablissement_id, execution_id, nature, motif, par) VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, execution_id, par, nature) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(exec)
        .bind(&b.nature)
        .bind(&b.motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 1 && b.nature == "non_pertinente" {
            let maintenant = Utc::now();
            fermer_tache(
                &mut tx,
                &FermetureTache {
                    etablissement_id: etab,
                    nature: "regles.tache",
                    objet_id: exec,
                    destinataire: None,
                    motif: MotifClotureAfaire::SansObjet,
                    par_compte_id: Some(actor),
                    version_source: crate::afaire::version_de(maintenant),
                    maintenant,
                },
            )
            .await?;
        }
        if n == 1 && b.nature == "revision" {
            let proprietaire: Option<Uuid> = sqlx::query_scalar(
                "SELECT r.proprietaire_id FROM ent_auto_regle_execution x
                   JOIN ent_auto_regle_version v ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
                   JOIN ent_auto_regle r ON r.etablissement_id = v.etablissement_id AND r.id = v.regle_id
                  WHERE x.etablissement_id = $1 AND x.id = $2",
            )
            .bind(etab)
            .bind(exec)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(p) = proprietaire.filter(|p| *p != actor) {
                crate::notifications::notifier_personne(
                    &mut tx,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: p,
                        kind: "regle_revision",
                        titre: "Une règle est à revoir",
                        corps: "La révision d'une de vos règles automatiques est demandée.",
                        eleve_id: None,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: exec,
                        cle_dedup: format!("regle_revision:{exec}:{actor}"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["push"],
                    },
                    exec,
                    Utc::now(),
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Purge du journal nominatif arrivé à échéance (AUT-217) : les comptes du mois sont conservés.
    pub async fn regles_journal_purger_partout(&self) -> Result<u64, EntDbError> {
        let mut n = 0;
        for etab in
            etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("regles_balayage"))
                .await?
        {
            match self
                .regles_journal_purger(etab, self.aujourdhui_etablissement(etab).await?)
                .await
            {
                Ok(k) => n += k,
                Err(e) => tracing::warn!(error = %e, "règles : purge du journal non faite"),
            }
        }
        Ok(n)
    }

    pub(crate) async fn regles_journal_purger(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<u64, EntDbError> {
        let limite = jour - chrono::Duration::days(JOURNAL_JOURS);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        calculer(&mut tx, etab, derniers_mois(jour, MOIS_RECALCULES)[0]).await?;
        sqlx::query("SELECT set_config('ent.auto_journal_purge', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for sql in [
            "DELETE FROM ent_auto_regle_retour WHERE etablissement_id = $1 AND execution_id IN
                (SELECT id FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND cree_le < $2::date)",
            "DELETE FROM ent_auto_regle_execution_fait WHERE etablissement_id = $1 AND execution_id IN
                (SELECT id FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND cree_le < $2::date)",
            "DELETE FROM ent_auto_regle_execution_effet WHERE etablissement_id = $1 AND execution_id IN
                (SELECT id FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND cree_le < $2::date)",
        ] {
            sqlx::query(sql).bind(etab).bind(limite).execute(&mut *tx).await.map_err(db)?;
        }
        let n = sqlx::query("DELETE FROM ent_auto_regle_execution WHERE etablissement_id = $1 AND cree_le < $2::date")
            .bind(etab)
            .bind(limite)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
