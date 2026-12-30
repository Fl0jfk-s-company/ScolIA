//! Socle 23, lot B4 (BUL-170, BUL-171 ; §7.1) : réouverture motivée d'un conseil tenu. La direction donne le motif, la
//! durée et les élèves concernés ; les examens de ces élèves se corrigent (nouvelle version avec motif), puis on
//! referme. Passé le délai, plus aucune correction n'est acceptée.

use chrono::{DateTime, Utc};
use domain_eleve::conseil_planif::duree_reouverture;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::conseils::ReouvertureDto;
use serde_json::json;
use uuid::Uuid;

use crate::finances::{introuvable, publier};
use crate::internat_nuit::{conflit, db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

impl PgEnt {
    /// Rouvre un conseil tenu : `tenu` → `reouvert`.
    pub async fn rouvrir_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        b: &ReouvertureDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsDeleguer)
            .await?;
        let motif = b.motif.trim();
        if motif.chars().count() < 5 || motif.chars().count() > 500 {
            return Err(refus("motif de la réouverture : 5 à 500 caractères"));
        }
        let duree = duree_reouverture(b.heures).map_err(refus)?;
        let mut eleves = b.eleve_ids.clone();
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() {
            return Err(refus("choisissez au moins un élève concerné"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat,): (String,) = sqlx::query_as(
            "SELECT etat FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "tenu" {
            return Err(conflit("seul un conseil tenu se rouvre"));
        }
        let examines: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM cns_examen WHERE etablissement_id = $1 AND conseil_id = $2 AND eleve_id = ANY($3)",
        )
        .bind(etab)
        .bind(conseil)
        .bind(&eleves)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if examines != eleves.len() as i64 {
            return Err(refus(
                "un des élèves choisis n'a pas été examiné à ce conseil",
            ));
        }
        sqlx::query(
            "UPDATE cns_conseil SET etat = 'reouvert', rouvert_jusqu_au = $3, rouvert_eleves = $4, motif_etat_texte = $5, \
                    version = version + 1, modifie_par = $6, modifie_le = $7 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .bind(maintenant + duree)
        .bind(&eleves)
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::CONSEILS_ROUVERT,
            AggregateKind::Conseil,
            conseil,
            None,
            json!({ "conseil_id": conseil, "eleves": eleves.len() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Referme : `reouvert` → `tenu`. Des bulletins déjà générés sont signalés à refaire (version 2).
    pub async fn refermer_conseil_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        conseil: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConseilsDeleguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, classe, periode): (String, Uuid, Uuid) = sqlx::query_as(
            "SELECT etat, classe_id, periode_id FROM cns_conseil WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "reouvert" {
            return Err(conflit("ce conseil n'est pas rouvert"));
        }
        sqlx::query(
            "UPDATE cns_conseil SET etat = 'tenu', rouvert_jusqu_au = NULL, rouvert_eleves = '{}', \
                    motif_etat_texte = NULL, version = version + 1, modifie_par = $3, modifie_le = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(conseil)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_bulletin b WHERE b.etablissement_id = $1 \
                AND ent_periode_de_note_pour_classe($1, b.periode_id, $3) = $2 AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = b.etablissement_id \
                      AND a.eleve_id = b.eleve_id AND a.classe_id = $3))",
        )
        .bind(etab)
        .bind(periode)
        .bind(classe)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            crate::evaluations_bulletin::signaler_bulletins_a_refaire_tx(
                &mut tx,
                etab,
                classe,
                periode,
                Some(actor),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)
    }
}
