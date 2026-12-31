//! Socle 45 : deux veilles du CDI, sans jamais bloquer. CDI-287 : plus de 30 emprunteurs consultés en une heure sans
//! prêt, la direction est prévenue. CDI-280 : un exemplaire de série resté chez un élève sorti du cours, le professeur
//! et le comptoir sont prévenus. Aucun message ne nomme une personne.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::acces_controle::comptes_avec_action;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Au-delà, la consultation n'est plus le travail du comptoir.
pub const SEUIL_CONSULTATIONS: i64 = 30;

#[allow(clippy::too_many_arguments)]
async fn avertir(
    conn: &mut PgConnection,
    etab: Uuid,
    comptes: &[Uuid],
    kind: &str,
    titre: &str,
    corps: &str,
    source: Uuid,
    cle: String,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    // L'avis de l'ENT se dédoublonne sur cette identité : une par clé, sinon le second exemplaire d'une série, ou
    // l'alerte du lendemain sur le même compte, n'apparaîtrait jamais.
    let evenement = crate::notif_modules::uuid_stable(&cle);
    for u in comptes {
        notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: *u,
                kind,
                titre,
                corps,
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: source,
                cle_dedup: cle.clone(),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email"],
            },
            evenement,
            maintenant,
        )
        .await?;
    }
    Ok(())
}

impl PgEnt {
    /// Note la consultation d'un emprunteur et prévient la direction si le seuil horaire est dépassé. Rien n'est gardé
    /// au-delà de 24 heures.
    pub(crate) async fn cdi_consultation_noter(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        personne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        sqlx::query("DELETE FROM ent_cdi_consultation WHERE etablissement_id = $1 AND le < $2")
            .bind(etab)
            .bind(maintenant - Duration::hours(24))
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cdi_consultation (id, etablissement_id, acteur_user_id, personne_id, le)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(acteur)
        .bind(personne)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        // Un élève servi (prêt ouvert dans l'heure par le même compte) n'est pas une consultation hors prêt.
        let nombre: i64 = sqlx::query_scalar(
            "SELECT count(DISTINCT c.personne_id) FROM ent_cdi_consultation c
              WHERE c.etablissement_id = $1 AND c.acteur_user_id = $2 AND c.le > $3
                AND NOT EXISTS (SELECT 1 FROM ent_pret p WHERE p.etablissement_id = c.etablissement_id
                      AND p.emprunteur_personne_id = c.personne_id AND p.ouvert_par = c.acteur_user_id AND p.ouvert_le > $3)",
        )
        .bind(etab)
        .bind(acteur)
        .bind(maintenant - Duration::hours(1))
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if nombre <= SEUIL_CONSULTATIONS {
            return Ok(());
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let comptes: Vec<Uuid> = comptes_avec_action(self, conn, etab, jour, Action::AccesRevue)
            .await?
            .into_iter()
            .filter(|u| *u != acteur)
            .collect();
        avertir(
            conn,
            etab,
            &comptes,
            "securite.alerte_acces",
            "Consultations inhabituelles au CDI",
            "Un compte a consulté plus de 30 emprunteurs en une heure sans leur prêter de document.",
            acteur,
            format!("cdi_consultations:{acteur}:{jour}"),
            maintenant,
        )
        .await
    }

    /// Élèves de la liste que le professeur de la série ne suit plus. Professeur sans compte : on ne sait pas, rien.
    pub(crate) async fn cdi_sortis_du_cours(
        &self,
        etab: Uuid,
        serie: Uuid,
        eleves: &[Uuid],
    ) -> Result<(Vec<Uuid>, Option<Uuid>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let compte: Option<Uuid> = sqlx::query_scalar(
            "SELECT pe.user_id FROM ent_pret_serie s JOIN ent_personne pe ON pe.id = s.professeur_personne_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(serie)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let Some(prof) = compte else {
            return Ok((Vec::new(), None));
        };
        let sortis = match self
            .eleves_autorises(etab, prof, "prof", Action::SuiviEleve)
            .await?
        {
            Some(suivis) => eleves
                .iter()
                .filter(|e| !suivis.contains(e))
                .copied()
                .collect(),
            None => Vec::new(),
        };
        Ok((sortis, Some(prof)))
    }

    /// Passe d'un établissement : une alerte par exemplaire et par élève, une seule fois.
    pub async fn cdi_series_hors_cours_signaler_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT a.serie_id, a.exemplaire_id, a.eleve_id FROM ent_pret_serie_attribution a
               JOIN ent_pret_serie s ON s.etablissement_id = a.etablissement_id AND s.id = a.serie_id
              WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.eleve_id IS NOT NULL AND s.close_le IS NULL
              ORDER BY a.serie_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut total = 0;
        for serie in lignes.chunk_by(|a, b| a.0 == b.0) {
            let id = serie[0].0;
            let eleves: Vec<Uuid> = serie.iter().map(|l| l.2).collect();
            let (sortis, prof) = self.cdi_sortis_du_cours(etab, id, &eleves).await?;
            let Some(prof) = prof.filter(|_| !sortis.is_empty()) else {
                continue;
            };
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
                .bind(etab)
                .bind(maintenant)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            let mut comptes =
                comptes_avec_action(self, &mut tx, etab, jour, Action::CdiPreter).await?;
            if !comptes.contains(&prof) {
                comptes.push(prof);
            }
            for (_, exemplaire, eleve) in serie.iter().filter(|l| sortis.contains(&l.2)) {
                avertir(
                    &mut tx,
                    etab,
                    &comptes,
                    "cdi.serie_hors_cours",
                    "Exemplaire d'une série à récupérer",
                    "Un exemplaire d'une série de classe est resté chez un élève qui n'est plus dans le cours.",
                    id,
                    format!("cdi_hors_cours:{exemplaire}:{eleve}"),
                    maintenant,
                )
                .await?;
                total += 1;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(total)
    }

    /// Passe de fond sur tous les établissements. Un échec est signalé sans arrêter les autres.
    pub async fn cdi_series_hors_cours_tous_etablissements(&self) -> Result<usize, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("cdi_veille"))
            .await
            .map_err(db)?;
        let mut total = 0;
        for etab in etabs {
            match self
                .cdi_series_hors_cours_signaler_a(etab, Utc::now())
                .await
            {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, erreur = %e, "CDI : veille des séries en échec"),
            }
        }
        Ok(total)
    }
}
