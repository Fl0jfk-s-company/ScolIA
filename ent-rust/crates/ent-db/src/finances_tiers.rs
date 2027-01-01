//! Socle 24, F9 (FAC-240) : sommes encaissées pour le compte d'un tiers (articles `pour_compte_tiers`) et leur
//! reversement. La part d'une pièce partiellement réglée est comptée au prorata, au centime inférieur.

use std::collections::{BTreeMap, HashMap};

use ent_auth::Action;
use ent_types::finances::{ReversementTiersBody, ReversementTiersDto, TiersArticleDto};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{db, invalide, FactureRow, SELECT_FACTURE};
use crate::service::{EntDbError, PgEnt};

/// Part des sommes reçues sur une pièce qui revient au tiers.
pub(crate) fn part_tiers(encaisse: i64, net: i64, tiers_net: i64) -> i64 {
    if net <= 0 || tiers_net <= 0 {
        return 0;
    }
    (i128::from(encaisse.clamp(0, net)) * i128::from(tiers_net.min(net)) / i128::from(net)) as i64
}

async fn encaisse_par_article(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
) -> Result<BTreeMap<Uuid, i64>, EntDbError> {
    // Lignes pour tiers de chaque facture émise, ses avoirs émis compris.
    let lignes: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
        "SELECT CASE WHEN f.type_piece = 'avoir' THEN f.facture_origine_id ELSE f.id END AS piece, l.article_id,
                SUM(l.montant_unitaire_centimes * l.quantite)::BIGINT
           FROM ent_fac_ligne l
           JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
           JOIN ent_fin_article a ON a.etablissement_id = l.etablissement_id AND a.id = l.article_id
          WHERE l.etablissement_id = $1 AND a.regime_tva = 'pour_compte_tiers' AND f.statut <> 'brouillon'
            AND (f.type_piece = 'facture' OR f.facture_origine_id IS NOT NULL)
          GROUP BY 1, 2",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
    let pieces: HashMap<Uuid, FactureRow> = sqlx::query_as::<_, FactureRow>(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.id = ANY($2) AND f.statut <> 'brouillon'"
    ))
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .map(|f| (f.id, f))
    .collect();
    let mut par_article = BTreeMap::new();
    for (piece, article, tiers_net) in lignes {
        let total = par_article.entry(article).or_insert(0);
        if let Some(f) = pieces.get(&piece) {
            *total += part_tiers(f.encaisse, f.total_centimes - f.avoirs, tiers_net);
        }
    }
    Ok(par_article)
}

async fn etat(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<Vec<TiersArticleDto>, EntDbError> {
    let encaisses = encaisse_par_article(conn, etab).await?;
    let verses: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT article_id, SUM(montant_centimes)::BIGINT FROM ent_fin_reversement_tiers
          WHERE etablissement_id = $1 GROUP BY article_id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let verses: HashMap<Uuid, i64> = verses.into_iter().collect();
    let articles: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, libelle FROM ent_fin_article
          WHERE etablissement_id = $1 AND regime_tva = 'pour_compte_tiers' ORDER BY libelle, id",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(articles
        .into_iter()
        .map(|(article_id, libelle)| {
            let encaisse_centimes = encaisses.get(&article_id).copied().unwrap_or(0);
            let reverse_centimes = verses.get(&article_id).copied().unwrap_or(0);
            TiersArticleDto {
                article_id,
                libelle,
                encaisse_centimes,
                reverse_centimes,
            }
        })
        .collect())
}

impl PgEnt {
    pub async fn reversements_tiers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReversementTiersDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let articles = etat(&mut tx, etab).await?;
        let historique: Vec<(String, i64, chrono::NaiveDate, String)> = sqlx::query_as(
            "SELECT a.libelle, r.montant_centimes, r.verse_le, r.reference
               FROM ent_fin_reversement_tiers r
               JOIN ent_fin_article a ON a.etablissement_id = r.etablissement_id AND a.id = r.article_id
              WHERE r.etablissement_id = $1 ORDER BY r.verse_le DESC, r.saisi_le DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ReversementTiersDto {
            articles,
            historique: historique
                .into_iter()
                .map(|h| ent_types::finances::ReversementFaitDto {
                    libelle: h.0,
                    montant_centimes: h.1,
                    verse_le: h.2,
                    reference: h.3,
                })
                .collect(),
        })
    }

    /// Note un reversement, au plus ce qui a été encaissé et pas encore reversé.
    pub async fn reverser_tiers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReversementTiersBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let reference = b.reference.trim();
        if !(1..=120).contains(&reference.chars().count()) {
            return Err(invalide("donnez la référence du virement ou du chèque"));
        }
        if b.verse_le > crate::finances::aujourd_hui() {
            return Err(invalide("la date du reversement ne peut pas être dans le futur"));
        }
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || $2::text, 0))")
            .bind(etab)
            .bind(b.article_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let Some(a) = etat(&mut tx, etab)
            .await?
            .into_iter()
            .find(|a| a.article_id == b.article_id)
        else {
            return Err(invalide("cet article n'est pas encaissé pour le compte d'un tiers"));
        };
        if b.montant_centimes <= 0 || b.montant_centimes > a.reste_centimes() {
            return Err(invalide("le montant dépasse ce qui reste à reverser, ou n'est pas positif"));
        }
        sqlx::query(
            "INSERT INTO ent_fin_reversement_tiers (id, etablissement_id, article_id, montant_centimes, verse_le, reference, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(b.article_id)
        .bind(b.montant_centimes)
        .bind(b.verse_le)
        .bind(reference)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "tiers.reverser", "reversement")
                .montant(b.montant_centimes)
                .detail(&a.libelle),
        )
        .await?;
        tx.commit().await.map_err(db)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_du_tiers_au_prorata() {
        assert_eq!(part_tiers(100, 1000, 200), 20);
        assert_eq!(part_tiers(1000, 1000, 200), 200);
        // Trop-perçu, avoir total, pièce sans part.
        assert_eq!(part_tiers(2000, 1000, 200), 200);
        assert_eq!(part_tiers(100, 0, 200), 0);
        assert_eq!(part_tiers(100, 1000, -5), 0);
    }
}
