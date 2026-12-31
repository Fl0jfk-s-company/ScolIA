//! Socle 6, PRS-104 : détection des accès massifs inhabituels. Quand un même compte ouvre en une heure les dossiers d'au
//! moins N personnes différentes, les personnes qui suivent les accès (`acces.revue`) sont prévenues, une fois par compte
//! et par jour. **Jamais de blocage.** Le message ne nomme personne : il renvoie au journal des accès.
//!
//! Seuil réglable par établissement : paramètre [`CLE_SEUIL`] (`ent_param_etab`), [`SEUIL_PAR_DEFAUT`] sinon, `0` pour
//! couper l'alerte.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use uuid::Uuid;

use crate::acces_controle::comptes_avec_action;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

pub const CLE_SEUIL: &str = "securite.acces_massif_seuil";
pub const SEUIL_PAR_DEFAUT: i64 = 60;
const FENETRE_MINUTES: i64 = 60;

impl PgEnt {
    /// Passe d'un établissement à l'instant `maintenant`. Rend le nombre de comptes signalés (déjà signalés compris).
    pub async fn acces_massifs_signaler_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglage: Option<String> = sqlx::query_scalar(
            "SELECT valeur FROM ent_param_etab WHERE etablissement_id = $1 AND cle = $2",
        )
        .bind(etab)
        .bind(CLE_SEUIL)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Une valeur illisible ne coupe pas l'alerte : le seuil par défaut s'applique.
        let seuil = reglage
            .and_then(|v| v.trim().parse::<i64>().ok())
            .filter(|s| *s >= 0)
            .unwrap_or(SEUIL_PAR_DEFAUT);
        if seuil == 0 {
            return Ok(0);
        }
        let comptes: Vec<(Uuid, i64, Uuid)> = sqlx::query_as(
            "SELECT acteur_compte_id, count(DISTINCT coalesce(sujet_eleve_id, sujet_personne_id)),
                    (array_agg(id ORDER BY le DESC))[1]
               FROM acc_trace
              WHERE etablissement_id = $1 AND le > $2 AND le <= $3
              GROUP BY acteur_compte_id
             HAVING count(DISTINCT coalesce(sujet_eleve_id, sujet_personne_id)) >= $4",
        )
        .bind(etab)
        .bind(maintenant - Duration::minutes(FENETRE_MINUTES))
        .bind(maintenant)
        .bind(seuil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if comptes.is_empty() {
            return Ok(0);
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let destinataires =
            comptes_avec_action(self, &mut tx, etab, jour, Action::AccesRevue).await?;
        for (acteur, nombre, trace) in &comptes {
            let corps = format!(
                "Un compte a ouvert {nombre} dossiers différents en une heure. Vérifiez dans le journal des accès que \
                 c'est bien attendu."
            );
            for u in destinataires.iter().filter(|u| *u != acteur) {
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: *u,
                        kind: "securite.alerte_acces",
                        titre: "Accès inhabituels à des dossiers",
                        corps: &corps,
                        eleve_id: None,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: *trace,
                        cle_dedup: format!("acces_massif:{acteur}:{jour}"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["email"],
                    },
                    *trace,
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(comptes.len())
    }

    /// Passe de fond sur tous les établissements. Un échec est signalé sans arrêter les autres.
    pub async fn acces_massifs_signaler_tous_etablissements(&self) -> Result<usize, EntDbError> {
        let etabs =
            etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("acces_massifs"))
                .await
                .map_err(db)?;
        let mut total = 0;
        for etab in etabs {
            match self.acces_massifs_signaler_a(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(%etab, erreur = %e, "accès massifs : passe en échec"),
            }
        }
        Ok(total)
    }
}
