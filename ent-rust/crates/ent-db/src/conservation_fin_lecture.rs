//! **Lecture** de la fin de contrat (page « Fin de contrat ») et vue des établissements de la personne (socle 27, G10).
//! Les gestes sont dans `conservation_fin.rs`. Ici : des dates, des états et des nombres, jamais de nom de personne.

use crate::gouvernance_rgpd::Gravite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_types::conservation::{ConformiteEtablissementDto, FinContratDto, FinContratPageDto};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Ce qui empêcherait aujourd'hui la suppression (mêmes contrôles que le moteur), en clair et en nombres.
pub(crate) async fn blocages_fin_contrat(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<String>, EntDbError> {
    let r = sqlx::query(
        "SELECT (SELECT count(*) FROM cons_gel WHERE etablissement_id = $1 AND leve_le IS NULL) AS gels,
                (SELECT count(*) FROM ent_dis_gel WHERE etablissement_id = $1 AND leve_le IS NULL) AS dis,
                (SELECT count(*) FROM cons_requisition WHERE etablissement_id = $1 AND etat = 'recue') AS req,
                (SELECT count(*) FROM rgp_demande WHERE etablissement_id = $1 AND etat NOT IN ('close', 'refusee')) AS dem",
    )
    .bind(etab)
    .fetch_one(c)
    .await
    .map_err(db)?;
    let (gels, dis, req, dem): (i64, i64, i64, i64) = (
        r.try_get("gels").map_err(db)?,
        r.try_get("dis").map_err(db)?,
        r.try_get("req").map_err(db)?,
        r.try_get("dem").map_err(db)?,
    );
    let mut v = Vec::new();
    if gels > 0 {
        v.push(format!("{gels} gel(s) de conservation encore ouvert(s)."));
    }
    if dis > 0 {
        v.push(format!("{dis} gel(s) disciplinaire(s) encore ouvert(s)."));
    }
    if req > 0 {
        v.push(format!("{req} réquisition(s) d'autorité non close(s)."));
    }
    if dem > 0 {
        v.push(format!("{dem} demande(s) de droit encore ouverte(s)."));
    }
    Ok(v)
}

impl PgEnt {
    /// Page « Fin de contrat » : lisible par qui prépare **ou** approuve.
    pub async fn conservation_fin_page(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<FinContratPageDto, EntDbError> {
        let prepare = self
            .a_action_etablissement(etab, acteur, role, Action::ConservationFinContratPreparer)
            .await?;
        let approuve = self
            .a_action_etablissement(etab, acteur, role, Action::ConservationFinContratApprouver)
            .await?;
        if !prepare && !approuve {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ligne = sqlx::query(
            "SELECT f.contrat_termine_le, f.suppression_prevue_le, f.etat,
                    f.export_verifie_le IS NOT NULL AS ev, f.archives_remises_le IS NOT NULL AS ar,
                    (SELECT count(*) FROM cons_fin_contrat_approbation a
                      WHERE a.etablissement_id = f.etablissement_id AND a.fin_contrat_id = f.id) AS appr,
                    EXISTS (SELECT 1 FROM cons_fin_contrat_approbation a
                             WHERE a.etablissement_id = f.etablissement_id AND a.fin_contrat_id = f.id
                               AND a.par_compte_id = $2) AS moi
               FROM cons_fin_contrat f
              WHERE f.etablissement_id = $1 AND f.etat NOT IN ('supprimee', 'annulee')",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let en_cours = match ligne {
            None => None,
            Some(r) => Some(FinContratDto {
                contrat_termine_le: r.try_get("contrat_termine_le").map_err(db)?,
                suppression_prevue_le: r.try_get("suppression_prevue_le").map_err(db)?,
                etat: r.try_get("etat").map_err(db)?,
                export_verifie: r.try_get("ev").map_err(db)?,
                archives_remises: r.try_get("ar").map_err(db)?,
                approbations: r.try_get("appr").map_err(db)?,
                approuve_par_moi: r.try_get("moi").map_err(db)?,
            }),
        };
        let blocages = blocages_fin_contrat(&mut tx, etab).await?;
        tx.commit().await?;
        Ok(FinContratPageDto { en_cours, blocages })
    }

    /// Établissements où la personne a un accès ouvert **et** le droit `conformite.lire` dans cet établissement
    /// (vérifié par le moteur, établissement par établissement). Des nombres seulement.
    pub async fn conformite_mes_etablissements(
        &self,
        courant: Uuid,
        user: Uuid,
        role_courant: &str,
    ) -> Result<Vec<ConformiteEtablissementDto>, EntDbError> {
        // `ent_membership` et `ent_etablissement` sont sans RLS (lus avant tout choix d'établissement, D-013).
        let rattachements: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT m.etablissement_id, m.role, e.nom
               FROM ent_membership m
               LEFT JOIN ent_etablissement e ON e.id = m.etablissement_id
              WHERE m.user_id = $1
              ORDER BY e.nom NULLS LAST, m.etablissement_id",
        )
        .bind(user)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for (etab, role_etab, nom) in rattachements {
            // La suspension se lit dans des tables sous RLS : hors contexte, un agent suspendu passerait pour ouvert.
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let ouvert: bool = sqlx::query_scalar("SELECT ent_acces_ouvert($1, $2)")
                .bind(user)
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await?;
            if !ouvert {
                continue;
            }
            let est_courant = etab == courant;
            let role = if est_courant {
                role_courant
            } else {
                role_etab.as_str()
            };
            if !self
                .a_action_etablissement(etab, user, role, Action::ConformiteLire)
                .await?
            {
                continue;
            }
            let points = self.points_ouverts(etab, user, role).await?;
            let jour = self.aujourdhui_etablissement(etab).await?;
            let tableau = self.conservation_tableau(etab, user, role, jour).await?;
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let r = sqlx::query(
                "SELECT (SELECT count(*) FROM rgp_demande
                          WHERE etablissement_id = $1 AND etat NOT IN ('close', 'refusee')) AS ouvertes,
                        (SELECT count(*) FROM rgp_demande
                          WHERE etablissement_id = $1 AND etat NOT IN ('close', 'refusee')
                            AND COALESCE(prolongee_jusqu_au, echeance_le) < $2) AS retard,
                        (SELECT count(*) FROM rgp_violation WHERE etablissement_id = $1 AND etat <> 'close') AS violations",
            )
            .bind(etab)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
            sortie.push(ConformiteEtablissementDto {
                etablissement_id: etab,
                nom: nom.unwrap_or_else(|| "Établissement".to_string()),
                courant: est_courant,
                points_bloquants: i64::try_from(
                    points
                        .points
                        .iter()
                        .filter(|p| p.gravite == Gravite::Bloquant)
                        .count(),
                )
                .unwrap_or(i64::MAX),
                demandes_ouvertes: r.try_get("ouvertes").map_err(db)?,
                demandes_en_retard: r.try_get("retard").map_err(db)?,
                violations_ouvertes: r.try_get("violations").map_err(db)?,
                durees_non_validees: tableau.categories_non_validees,
            });
        }
        Ok(sortie)
    }
}
