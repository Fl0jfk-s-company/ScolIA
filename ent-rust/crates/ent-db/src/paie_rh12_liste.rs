//! Lot RH12b du socle 49 (paie) : la **liste des calculs** de paie et les employeurs, pour l'écran du gestionnaire.
//!
//! Droit : `paie.bulletins.lire` ou `paie.calculer` (le gestionnaire qui lance voit ses calculs). Totaux seulement : aucun
//! bulletin nominatif ne sort d'ici.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_types::paie_rh16::{CalculPaieResumeDto, CalculsPaieDto, EmployeurPaieDto};
use uuid::Uuid;

type LigneCalcul = (Uuid, Uuid, String, i32, i32, String, Uuid, i64, i64, i64);

impl PgEnt {
    /// Les employeurs et les 36 derniers calculs, tous états confondus (l'historique fait foi).
    pub async fn paie_calculs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<CalculsPaieDto, EntDbError> {
        let lire = self
            .fin_exiger(etab, actor, role, Action::PaieBulletinsLire)
            .await
            .is_ok();
        if !lire {
            self.fin_exiger(etab, actor, role, Action::PaieCalculer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let employeurs: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, raison_sociale FROM ent_rh_employeur WHERE etablissement_id = $1 ORDER BY raison_sociale, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let l: Vec<LigneCalcul> = sqlx::query_as(
            "SELECT c.id, c.employeur_id, e.raison_sociale, c.annee, c.mois, c.etat, c.lance_par, \
                    COALESCE(count(b.id), 0)::bigint, COALESCE(sum(b.brut_centimes), 0)::bigint, \
                    COALESCE(sum(b.net_a_payer_centimes), 0)::bigint \
               FROM ent_paie_calcul c \
               JOIN ent_rh_employeur e ON e.etablissement_id = c.etablissement_id AND e.id = c.employeur_id \
               LEFT JOIN ent_paie_bulletin b ON b.etablissement_id = c.etablissement_id AND b.calcul_id = c.id \
              WHERE c.etablissement_id = $1 \
              GROUP BY c.id, c.employeur_id, e.raison_sociale, c.annee, c.mois, c.etat, c.lance_par \
              ORDER BY c.annee DESC, c.mois DESC, c.lance_le DESC LIMIT 36",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CalculsPaieDto {
            employeurs: employeurs
                .into_iter()
                .map(|(id, raison_sociale)| EmployeurPaieDto { id, raison_sociale })
                .collect(),
            calculs: l
                .into_iter()
                .map(
                    |(id, employeur_id, employeur, annee, mois, etat, lance, nb, brut, net)| {
                        CalculPaieResumeDto {
                            id,
                            employeur_id,
                            employeur,
                            annee,
                            mois,
                            etat,
                            nb_bulletins: nb as i32,
                            brut_total_centimes: brut,
                            net_a_payer_total_centimes: net,
                            lance_par_moi: lance == actor,
                        }
                    },
                )
                .collect(),
        })
    }
}
