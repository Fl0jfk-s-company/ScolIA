//! Socle 48 (comptabilité), lot CG16a : **sceaux** d'inaltérabilité d'un exercice (`§9.3`, migration 2979).
//!
//! Sceller un exercice fige la tête de chaque journal (dernier numéro validé et son empreinte chaînée) dans un sceau numéroté, dont
//! l'empreinte globale est signée (HMAC-SHA256 sous le secret serveur). Sceau et têtes sont en ajout seul. Le **contrôle** relit les
//! écritures validées : la tête de chaque journal au numéro scellé doit avoir la même empreinte (une écriture altérée ou retirée se
//! détecte), la signature doit se recalculer, et l'exhaustivité tient (aucun numéro scellé ne manque). Un sceau est refusé quand
//! l'intégrité de l'exercice n'est pas propre.
//!
//! Hors de ce lot : horodatage qualifié optionnel (Q-CG31), rôle de base propriétaire distinct du rôle applicatif (infrastructure),
//! outil de vérification autonome (CG16b).

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// Empreinte globale d'un sceau : SHA-256 des têtes (journal, numéro, empreinte), triées par journal.
pub(crate) fn empreinte_tetes(tetes: &[(String, i64, String)]) -> String {
    let mut t: Vec<&(String, i64, String)> = tetes.iter().collect();
    t.sort();
    let mut h = Sha256::new();
    h.update(b"scolia-cg-sceau-v1");
    for (j, n, e) in t {
        h.update(format!("|{j}:{n}:{e}").as_bytes());
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn signer(etab: Uuid, exercice: Uuid, numero: i32, nb: i64, empreinte: &str) -> Result<String, EntDbError> {
    let sb = ent_auth::SecretBox::from_env().map_err(|_| conflit("secret serveur indisponible : sceau impossible"))?;
    sb.hmac_hex("cg-sceau-v1", format!("{etab}|{exercice}|{numero}|{nb}|{empreinte}").as_bytes())
        .map_err(|_| conflit("signature du sceau impossible"))
}

/// Têtes courantes (journal, dernier numéro, empreinte) des écritures validées d'un exercice, et leur nombre. Une **seule**
/// requête : une validation concurrente ne peut pas rendre le nombre incohérent avec les têtes.
async fn tetes(conn: &mut sqlx::PgConnection, etab: Uuid, exercice: Uuid) -> Result<(Vec<(String, i64, String)>, i64), EntDbError> {
    let t: Vec<(String, i64, String, i64)> = sqlx::query_as(
        "SELECT j.code, e.numero, e.empreinte, e.nb FROM ( \
             SELECT DISTINCT ON (journal_id) etablissement_id, journal_id, numero, empreinte, \
                    count(*) OVER (PARTITION BY journal_id) AS nb \
               FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'validee' \
              ORDER BY journal_id, numero DESC) e \
           JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
          ORDER BY j.code",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let nb: i64 = t.iter().map(|x| x.3).sum();
    Ok((t.into_iter().map(|(j, n, e, _)| (j, n, e)).collect(), nb))
}

impl PgEnt {
    /// Archive d'un exercice (`comptabilite.exporter`, CG16b) : écritures validées avec leurs empreintes et sceaux, pour la vérification
    /// hors ligne par l'outil autonome `ent-verif`. Le geste est journalisé.
    pub async fn cg_archive_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<ArchiveExerciceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ex: Option<(chrono::NaiveDate, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT du, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (du, au) = ex.ok_or_else(|| refus("exercice inconnu"))?;
        type EcrBrute = (Uuid, String, i64, chrono::NaiveDate, Option<chrono::NaiveDate>, Option<String>, String, String, Option<String>);
        let ecr: Vec<EcrBrute> = sqlx::query_as(
            "SELECT e.id, j.code, e.numero, e.date_ecriture, e.date_piece, e.piece_ref, e.libelle, e.empreinte, e.empreinte_precedente \
               FROM ent_cg_ecriture e JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
              WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' ORDER BY j.code, e.numero",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<(Uuid, i16, String, Option<String>, i64, i64)> = sqlx::query_as(
            "SELECT l.ecriture_id, l.ordre, c.numero, t.numero, l.debit_centimes, l.credit_centimes \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
               LEFT JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
              WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' ORDER BY l.ecriture_id, l.ordre",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut par_ecriture: std::collections::BTreeMap<Uuid, Vec<ArchiveLigneDto>> = std::collections::BTreeMap::new();
        for (e, ordre, compte, tiers, d, c) in lignes {
            par_ecriture.entry(e).or_default().push(ArchiveLigneDto {
                ordre,
                compte_numero: compte,
                tiers_numero: tiers,
                debit_centimes: d,
                credit_centimes: c,
            });
        }
        let ecritures: Vec<ArchiveEcritureDto> = ecr
            .into_iter()
            .map(|(id, journal_code, numero, date_ecriture, date_piece, piece_ref, libelle, empreinte, empreinte_precedente)| {
                ArchiveEcritureDto {
                    journal_code,
                    numero,
                    date_ecriture,
                    date_piece,
                    piece_ref,
                    libelle,
                    empreinte,
                    empreinte_precedente,
                    lignes: par_ecriture.remove(&id).unwrap_or_default(),
                }
            })
            .collect();
        let sceaux_bruts: Vec<(Uuid, i32, i64, String, String)> = sqlx::query_as(
            "SELECT id, numero, nb_ecritures, empreinte, signature FROM ent_cg_sceau \
              WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY numero",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sceaux = Vec::with_capacity(sceaux_bruts.len());
        for (id, numero, nb, empreinte, signature) in sceaux_bruts {
            let tetes: Vec<(String, i64, String)> = sqlx::query_as(
                "SELECT journal_code, dernier_numero, empreinte FROM ent_cg_sceau_tete \
                  WHERE etablissement_id = $1 AND sceau_id = $2 ORDER BY journal_code",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            sceaux.push(ArchiveSceauDto {
                numero,
                nb_ecritures: nb,
                empreinte,
                signature,
                tetes: tetes
                    .into_iter()
                    .map(|(journal_code, dernier_numero, empreinte)| ArchiveTeteDto { journal_code, dernier_numero, empreinte })
                    .collect(),
            });
        }
        let detail = format!("archive_e{}", ecritures.len());
        geste(&mut tx, etab, actor, "fec_produit", Some(exercice), Some(&detail), maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(ArchiveExerciceDto { version: 1, etablissement_id: etab, exercice_id: exercice, du, au, ecritures, sceaux })
    }

    /// Pose un sceau sur un exercice (`comptabilite.parametrer`) : refusé si l'intégrité n'est pas propre ou si rien n'est validé.
    pub async fn cg_sceller_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SceauDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer).await?;
        self.sceller(etab, Some(actor), exercice, maintenant).await
    }

    /// Le sceau sans vérification de droit ; `actor` vide : passage automatique, qui ne nomme personne.
    async fn sceller(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<SceauDto, EntDbError> {
        let integrite = self.cg_controler_integrite(etab, actor, exercice, maintenant).await?;
        if !integrite.anomalies.is_empty() {
            return Err(conflit("sceau refusé : l'intégrité de l'exercice n'est pas propre"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ok: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        ok.ok_or_else(|| refus("exercice inconnu"))?;
        let (t, nb) = tetes(&mut tx, etab, exercice).await?;
        if t.is_empty() {
            return Err(refus("aucune écriture validée à sceller"));
        }
        let numero: i32 = sqlx::query_scalar(
            "SELECT COALESCE(max(numero), 0)::INT + 1 FROM ent_cg_sceau WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let empreinte = empreinte_tetes(&t);
        let signature = signer(etab, exercice, numero, nb, &empreinte)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_sceau (id, etablissement_id, entite_id, exercice_id, numero, nb_ecritures, empreinte, signature, \
                    scelle_par_user_id, scelle_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(numero)
        .bind(nb)
        .bind(&empreinte)
        .bind(&signature)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (journal, dernier, emp) in &t {
            sqlx::query(
                "INSERT INTO ent_cg_sceau_tete (id, etablissement_id, sceau_id, journal_code, dernier_numero, empreinte) \
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(journal)
            .bind(dernier)
            .bind(emp)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(&mut tx, etab, actor, "sceau_pose", Some(id), None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(SceauDto { id, exercice_id: exercice, numero, nb_ecritures: nb, empreinte, signature, scelle_le: maintenant, nb_journaux: t.len() as i32 })
    }

    /// Contrôle tous les sceaux d'un exercice (`comptabilite.lire`) : têtes, signature, exhaustivité.
    pub async fn cg_controler_sceaux_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<SceauControleDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sceaux: Vec<(Uuid, i32, i64, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, numero, nb_ecritures, empreinte, signature, scelle_le FROM ent_cg_sceau \
              WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY numero",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(sceaux.len());
        for (id, numero, nb, empreinte, signature, le) in sceaux {
            let mut anomalies = Vec::new();
            let stockees: Vec<(String, i64, String)> = sqlx::query_as(
                "SELECT journal_code, dernier_numero, empreinte FROM ent_cg_sceau_tete WHERE etablissement_id = $1 AND sceau_id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if empreinte_tetes(&stockees) != empreinte {
                anomalies.push("têtes du sceau altérées : l'empreinte globale ne correspond plus".to_string());
            }
            if signer(etab, exercice, numero, nb, &empreinte)? != signature {
                anomalies.push("signature invalide".to_string());
            }
            for (journal, dernier, emp) in &stockees {
                let actuelle: Option<String> = sqlx::query_scalar(
                    "SELECT e.empreinte FROM ent_cg_ecriture e JOIN ent_cg_journal j \
                        ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
                      WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND j.code = $3 AND e.numero = $4 AND e.etat = 'validee'",
                )
                .bind(etab)
                .bind(exercice)
                .bind(journal)
                .bind(dernier)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                match actuelle {
                    None => anomalies.push(format!("journal {journal} : l'écriture scellée n° {dernier} manque")),
                    Some(a) if a != *emp => anomalies.push(format!("journal {journal} : l'écriture n° {dernier} a changé depuis le sceau")),
                    _ => {}
                }
            }
            let presentes: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_cg_ecriture e JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
                  JOIN ent_cg_sceau_tete t ON t.etablissement_id = e.etablissement_id AND t.sceau_id = $3 AND t.journal_code = j.code \
                  WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND e.numero <= t.dernier_numero",
            )
            .bind(etab)
            .bind(exercice)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if presentes != nb {
                anomalies.push(format!("exhaustivité : {presentes} écritures présentes sur {nb} scellées"));
            }
            out.push(SceauControleDto { sceau_id: id, numero, scelle_le: le, conforme: anomalies.is_empty(), anomalies });
        }
        geste(&mut tx, etab, actor, "sceaux_controles", Some(exercice), None, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empreinte_des_tetes_independante_de_l_ordre_et_sensible_au_contenu() {
        let a = ("VT".to_string(), 3_i64, "a".repeat(64));
        let b = ("BQ".to_string(), 1_i64, "b".repeat(64));
        assert_eq!(empreinte_tetes(&[a.clone(), b.clone()]), empreinte_tetes(&[b.clone(), a.clone()]));
        let mut c = a.clone();
        c.1 = 4;
        assert_ne!(empreinte_tetes(&[a, b.clone()]), empreinte_tetes(&[c, b]));
    }
}

impl PgEnt {
    /// CGA-351 : scelle l'exercice si ses têtes ont changé depuis le dernier sceau ; `None` sinon.
    pub async fn cg_sceller_si_change_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<SceauDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer).await?;
        self.sceller_si_change(etab, Some(actor), exercice, maintenant).await
    }

    async fn sceller_si_change(
        &self,
        etab: Uuid,
        actor: Option<Uuid>,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<SceauDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (t, _) = tetes(&mut tx, etab, exercice).await?;
        let dernier: Option<String> = sqlx::query_scalar(
            "SELECT empreinte FROM ent_cg_sceau WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY numero DESC LIMIT 1",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if t.is_empty() || dernier.as_deref() == Some(empreinte_tetes(&t).as_str()) {
            return Ok(None);
        }
        self.sceller(etab, actor, exercice, maintenant).await.map(Some)
    }

    /// CGA-351 : le sceau quotidien d'un établissement, sans auteur. Un exercice clos reste repris tant que son sceau manque ;
    /// un exercice déjà scellé dans les 20 dernières heures attend le lendemain. Rend le nombre de sceaux posés.
    pub async fn cg_sceller_planifie(&self, etab: Uuid, maintenant: DateTime<Utc>) -> Result<i64, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let exercices: Vec<Uuid> = sqlx::query_scalar(
            "SELECT x.id FROM ent_cg_exercice x WHERE x.etablissement_id = $1 \
                AND EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = x.etablissement_id \
                             AND e.exercice_id = x.id AND e.etat = 'validee') \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_sceau s WHERE s.etablissement_id = x.etablissement_id \
                                 AND s.exercice_id = x.id AND s.scelle_le > $2)",
        )
        .bind(etab)
        .bind(maintenant - chrono::Duration::hours(20))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut poses = 0;
        for exercice in exercices {
            match self.sceller_si_change(etab, None, exercice, maintenant).await {
                Ok(Some(_)) => poses += 1,
                Ok(None) => {}
                Err(e) => tracing::warn!(%etab, %exercice, "sceau quotidien : {e}"),
            }
        }
        Ok(poses)
    }

    /// Tâche de fond : le sceau quotidien de chaque établissement.
    pub async fn cg_sceller_planifie_tous(&self) -> Result<i64, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("sceau_comptable"),
        )
        .await
        .map_err(db)?
        {
            match self.cg_sceller_planifie(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, "sceau quotidien : {e}"),
            }
        }
        Ok(total)
    }

    /// CGA-353 : journal des actes comptables, le plus récent d'abord (`comptabilite.lire`).
    pub async fn cg_journal_actes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        limite: i64,
    ) -> Result<Vec<ActeComptableDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire).await?;
        self.actes_comptables(etab, limite.clamp(1, 500)).await
    }

    /// CGA-353 : le journal complet pour un export (`comptabilite.exporter`).
    pub async fn cg_exporter_journal_actes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ActeComptableDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteExporter).await?;
        self.actes_comptables(etab, 100_000).await
    }

    async fn actes_comptables(&self, etab: Uuid, limite: i64) -> Result<Vec<ActeComptableDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(DateTime<Utc>, String, String, Option<String>)> = sqlx::query_as(
            "SELECT g.le, CASE WHEN g.acteur_user_id IS NULL THEN 'automatique' ELSE COALESCE(u.display_name, '') END, g.action, g.detail \
               FROM ent_cg_geste g LEFT JOIN ent_user u ON u.id = g.acteur_user_id \
              WHERE g.etablissement_id = $1 ORDER BY g.le DESC, g.id LIMIT $2",
        )
        .bind(etab)
        .bind(limite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(|(le, acteur, action, detail)| ActeComptableDto { le, acteur, action, detail }).collect())
    }
}
