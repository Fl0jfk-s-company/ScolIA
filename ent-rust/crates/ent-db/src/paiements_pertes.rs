//! Créances passées en perte (socle 25, P6, PAY-199) : une décision de la direction, pièce par pièce. La dette reste
//! due (ce n'est pas une remise), mais la pièce n'est plus relancée ni prélevée (voir `EcheanceRow::perdue`).

use ent_auth::Action;
use ent_types::finances::{CreancePerteBody, CreancePerteDto};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{db, facture_row, introuvable, invalide};
use crate::finances_sepa::retard_total;
use crate::service::{EntDbError, PgEnt};

impl PgEnt {
    pub async fn creances_perte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CreancePerteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<(Uuid, String, i64, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT p.facture_id, COALESCE(f.numero, ''), p.montant_centimes, p.motif, p.decide_le
               FROM ent_pay_creance_perte p
               LEFT JOIN ent_fac_facture f ON f.etablissement_id = p.etablissement_id AND f.id = p.facture_id
              WHERE p.etablissement_id = $1 ORDER BY p.decide_le DESC LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus
            .into_iter()
            .map(|l| CreancePerteDto {
                facture_id: l.0,
                numero: l.1,
                montant_centimes: l.2,
                motif: l.3,
                decide_le: l.4,
            })
            .collect())
    }

    pub async fn passer_en_perte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreancePerteBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationVoter)
            .await?;
        let motif = b.motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(invalide("dites pourquoi (3 à 300 caractères)"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let id: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_fac_facture
              WHERE etablissement_id = $1 AND numero = $2 AND type_piece = 'facture' AND statut = 'emise' FOR UPDATE",
        )
        .bind(etab)
        .bind(b.numero.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = id.ok_or_else(introuvable)?;
        let facture = facture_row(&mut tx, etab, id).await?;
        let du = retard_total(&mut tx, etab, &facture).await?;
        if du <= 0 {
            return Err(invalide("rien ne reste dû en retard sur cette facture"));
        }
        let pose = sqlx::query(
            "INSERT INTO ent_pay_creance_perte (id, etablissement_id, facture_id, montant_centimes, motif, decide_par)
             VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT (etablissement_id, facture_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(du)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if pose == 0 {
            return Err(invalide("cette facture est déjà passée en perte"));
        }
        sqlx::query(
            "UPDATE ent_fin_relance SET statut = 'annulee', decide_par = $3, decide_le = now(), annulation_motif = NULL
              WHERE etablissement_id = $1 AND facture_id = $2 AND statut = 'proposee'",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "creance.perte",
                "facture",
            )
            .montant(du)
            .detail(motif),
        )
        .await?;
        tx.commit().await.map_err(db)
    }
}
