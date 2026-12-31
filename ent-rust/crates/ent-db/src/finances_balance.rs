//! Socle 24, F9 (FAC-237) : balance âgée des comptes débiteurs, nominative, pour la comptabilité.

use std::collections::{BTreeMap, BTreeSet};

use ent_auth::Action;
use ent_types::finances::{BalanceAgeeDto, BalanceCompteDto};
use uuid::Uuid;

use crate::finances::{db, echeances_couvertes, FactureRow, SELECT_FACTURE};
use crate::paiements_creancier::nom_foyer;
use crate::paiements_plans::tranche_anciennete;
use crate::service::{EntDbError, PgEnt};

const PIECES_MAX: usize = 5000;

impl PgEnt {
    pub async fn balance_agee_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<BalanceAgeeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let jour = crate::finances::aujourd_hui();
        let factures: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'
              ORDER BY f.emise_at LIMIT {}",
            PIECES_MAX + 1
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let tronquee = factures.len() > PIECES_MAX;
        let attendus: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT facture_id, SUM(montant_centimes)::BIGINT FROM ent_pay_organisme_attente
              WHERE etablissement_id = $1 AND recu_le IS NULL AND facture_id IS NOT NULL GROUP BY facture_id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let attendus: BTreeMap<Uuid, i64> = attendus.into_iter().collect();
        let mut comptes: BTreeMap<Uuid, BalanceCompteDto> = BTreeMap::new();
        for f in factures.into_iter().take(PIECES_MAX) {
            let mut reste = 0;
            let c = comptes.entry(f.foyer_id).or_insert_with(|| BalanceCompteDto {
                foyer_id: f.foyer_id,
                foyer: nom_foyer(&f.foyer, f.foyer_id),
                a_echoir_centimes: 0,
                retards_centimes: [0; 4],
                gele_centimes: 0,
                perte_centimes: 0,
                attendu_organisme_centimes: 0,
                situations: Vec::new(),
            });
            for (e, couvert) in echeances_couvertes(&mut tx, etab, &f).await? {
                let du = e.montant_centimes - couvert;
                if du <= 0 {
                    continue;
                }
                if e.perdue {
                    c.perte_centimes += du;
                    continue;
                }
                reste += du;
                if e.gelee {
                    c.gele_centimes += du;
                } else if e.date_echeance < jour {
                    c.retards_centimes[tranche_anciennete((jour - e.date_echeance).num_days())] += du;
                } else {
                    c.a_echoir_centimes += du;
                }
            }
            if let Some(a) = attendus.get(&f.id) {
                c.attendu_organisme_centimes += (*a).min(reste);
            }
        }
        let situations: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT foyer_id, 'échéancier en cours' FROM ent_pay_plan WHERE etablissement_id = $1 AND statut = 'actif'
             UNION SELECT foyer_id, 'question en attente' FROM ent_fin_contestation
                    WHERE etablissement_id = $1 AND statut = 'ouverte'
             UNION SELECT foyer_id, 'report demandé ou accepté' FROM ent_pay_demande
                    WHERE etablissement_id = $1 AND (statut = 'en_attente'
                          OR (statut = 'acceptee' AND COALESCE(date_retenue, date_souhaitee) >= $2))",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut vues: BTreeSet<(Uuid, String)> = BTreeSet::new();
        for (foyer, s) in situations {
            if let Some(c) = comptes.get_mut(&foyer) {
                if vues.insert((foyer, s.clone())) {
                    c.situations.push(s);
                }
            }
        }
        let mut comptes: Vec<BalanceCompteDto> = comptes
            .into_values()
            .filter(|c| c.total_centimes() > 0 || c.perte_centimes > 0)
            .collect();
        comptes.sort_by(|a, b| {
            (b.retard_centimes(), b.total_centimes(), &a.foyer).cmp(&(a.retard_centimes(), a.total_centimes(), &b.foyer))
        });
        Ok(BalanceAgeeDto {
            date: jour,
            comptes,
            tronquee,
        })
    }
}
