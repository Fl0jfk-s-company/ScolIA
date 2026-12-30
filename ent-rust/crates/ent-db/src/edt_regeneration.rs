//! Socle 10, lot T2 : les séances datées suivent le calendrier, les grilles et les services **sans geste humain**.
//!
//! Un consommateur d'événements note qu'un établissement doit être recalculé (une seule ligne par établissement :
//! dix fermetures d'affilée ne font qu'un recalcul), puis une tâche de fond régénère, à partir de maintenant, les
//! années qui ont déjà des séances. Ce qui a commencé ne bouge jamais, et une année jamais publiée n'est pas créée.

use chrono::{DateTime, Utc};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

pub const CONSOMMATEUR_REGENERATION: &str = "d4.regeneration_edt";

pub struct ConsommateurRegenerationEdt;

const TYPES: &[&str] = &[
    "referentiel.calendrier_adopte",
    "referentiel.calendrier_modifie",
    "referentiel.fermeture_exceptionnelle",
    "referentiel.fermeture_levee",
    "referentiel.jour_ferme",
    "referentiel.jour_rouvert",
    "referentiel.grille_horaire_definie",
    "referentiel.affectation_changee",
    "referentiel.affectation_corrigee",
    "referentiel.affectations_lot",
    "referentiel.cours_pourvu",
];

impl Consommateur for ConsommateurRegenerationEdt {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_REGENERATION
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move {
            sqlx::query(
                "INSERT INTO ent_edt_regeneration (etablissement_id) VALUES ($1)
                 ON CONFLICT (etablissement_id) DO UPDATE SET demande_le = clock_timestamp()",
            )
            .bind(evt.event().etablissement_id)
            .execute(tx)
            .await
            .map_err(|e| e.to_string())?;
            Ok(())
        })
    }
}

impl PgEnt {
    /// Passage périodique : traite les demandes en attente. Renvoie le nombre d'établissements recalculés.
    /// Un échec laisse la demande en place (réessayée au passage suivant) sans bloquer les autres.
    pub async fn edt_regenerer_en_attente(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        let mut premiere_erreur = None;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("edt_regeneration"),
        )
        .await
        .map_err(db)?
        {
            match self.edt_regenerer_etablissement(etab).await {
                Ok(true) => total += 1,
                Ok(false) => {}
                Err(e) => {
                    tracing::warn!(%etab, "régénération des séances : {e}");
                    premiere_erreur.get_or_insert(e);
                }
            }
        }
        match premiere_erreur {
            Some(e) => Err(e),
            None => Ok(total),
        }
    }

    async fn edt_regenerer_etablissement(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let demande: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT demande_le FROM ent_edt_regeneration WHERE etablissement_id = $1 FOR UPDATE SKIP LOCKED",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(demande) = demande else {
            return Ok(false);
        };
        let annees: Vec<Uuid> = sqlx::query_scalar(
            "SELECT y.id FROM ent_annee_scolaire y
              WHERE y.etablissement_id = $1 AND y.date_fin >= $2
                AND EXISTS (SELECT 1 FROM ent_edt_seance s
                             WHERE s.etablissement_id = y.etablissement_id AND s.annee_id = y.id
                               AND s.source = 'genere' AND s.jour >= $2)
              ORDER BY y.date_debut",
        )
        .bind(etab)
        .bind(domain_eleve::horloge::jour_paris())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let systeme = Acteur {
            etablissement_id: etab,
            user_id: Uuid::nil(),
            role: "systeme",
        };
        let maintenant = Utc::now();
        let mut evenements = Vec::new();
        for annee in annees {
            let (_, ev) = self
                .generer_seances_dans(&mut tx, &systeme, annee, None, None, Some(maintenant))
                .await?;
            evenements.push(ev);
        }
        sqlx::query(
            "DELETE FROM ent_edt_regeneration WHERE etablissement_id = $1 AND demande_le = $2",
        )
        .bind(etab)
        .bind(demande)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&evenements);
        Ok(true)
    }
}
