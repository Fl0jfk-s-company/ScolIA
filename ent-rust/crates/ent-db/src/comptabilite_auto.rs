//! Socle 48, CG1 : la comptabilisation **planifiée** (CGA-279). Chaque passage comptabilise en brouillard les factures, avoirs,
//! règlements et rejets depuis l'activation, puis signale à la comptabilité les pièces restées sans écriture depuis plus de
//! sept jours. Rien n'est validé : le comptable relit et valide comme pour une saisie.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::{ComptabiliserFinancesBody, RapportFaitsDto};
use uuid::Uuid;

use crate::internat_nuit::db;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    /// Passage d'un établissement ; `None` si la comptabilisation automatique n'y est pas active ou si personne ne la tient.
    pub async fn cg_comptabilisation_planifiee(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<RapportFaitsDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let depuis: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT comptabilisation_auto_depuis FROM ent_cg_entite WHERE etablissement_id = $1 AND comptabilisation_auto",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(depuis) = depuis else {
            return Ok(None);
        };
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        // Les écritures portent un auteur : la première personne qui a le droit de saisir.
        let mut teneurs = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::ComptabiliteSaisir)
            .await?;
        teneurs.sort();
        let Some(auteur) = teneurs.first().copied() else {
            return Ok(None);
        };
        let role: String = sqlx::query_scalar(
            "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 ORDER BY role LIMIT 1",
        )
        .bind(etab)
        .bind(auteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let du = depuis.max(jour - Duration::days(365));
        if du > jour {
            return Ok(None);
        }
        let rapport = self
            .cg_comptabiliser_finances_a(
                etab,
                auteur,
                &role,
                &ComptabiliserFinancesBody { du, au: jour },
                maintenant,
            )
            .await?;
        // Délai laissé à une pièce avant de la signaler comme manquante (réglable).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let toleres = crate::structure_etab::structure::entier(&mut tx, etab, "comptabilite.piece_manquante_jours").await?;
        tx.commit().await.map_err(db)?;
        let limite = jour - Duration::days(toleres);
        if limite >= du {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let manquantes =
                crate::comptabilite_faits::pieces_sans_ecriture(&mut tx, etab, du, limite).await?;
            if !manquantes.is_empty() {
                let semaine = jour.iso_week();
                notifier_comptes(
                    &mut tx,
                    &Avis {
                        etablissement_id: etab,
                        kind: "comptabilite.controle",
                        titre: "Comptabilité à vérifier",
                        corps: &format!(
                            "{} pièce(s) des finances sont sans écriture depuis plus de {toleres} jours : ouvrez « Comptabiliser la période ».",
                            manquantes.len()
                        ),
                        eleve_id: None,
                        objet_id: etab,
                        cle: format!("cg-controle:{etab}:{}-{}", semaine.year(), semaine.week()),
                    },
                    &teneurs,
                )
                .await?;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(Some(rapport))
    }

    /// Tâche de fond : le passage de chaque établissement. Un établissement en erreur n'arrête pas les autres.
    pub async fn cg_comptabilisation_planifiee_tous(&self) -> Result<i64, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("comptabilisation_planifiee"),
        )
        .await
        .map_err(db)?
        {
            match self.cg_comptabilisation_planifiee(etab, Utc::now()).await {
                Ok(Some(r)) => total += r.factures + r.avoirs + r.encaissements + r.rejets,
                Ok(None) => {}
                Err(e) => tracing::warn!(%etab, "comptabilisation planifiée : {e}"),
            }
        }
        Ok(total)
    }
}
