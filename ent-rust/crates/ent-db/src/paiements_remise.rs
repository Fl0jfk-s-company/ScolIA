//! Paiements, lot P1c : bordereaux de remise de chèques (`25_PAIEMENTS.md` §8, §15.5 ; PAY-160 ; migration 5502).
//!
//! | Commande / lecture              | Effet                                                                              |
//! |---------------------------------|------------------------------------------------------------------------------------|
//! | `creer_remise_for_actor`        | bordereau numéroté (nombre, total) de règlements en chèque jamais remis            |
//! | `remises_for_actor`, `remise_for_actor` | lecture avec le détail                                                    |
//!
//! Droits : `facturation.gerer` (écriture), `facturation.lire` (lecture). Garanties : seuls des règlements **en chèque**
//! de l'établissement, jamais remis, sans doublon dans la demande, 500 au plus ; le total est recalculé en base (jamais
//! reçu du client) ; un chèque n'est remis qu'une fois (contrainte) ; une remise ne se modifie ni ne se supprime ;
//! l'événement ne porte aucun montant. Le rapprochement au relevé (crédit global) est le lot P5.

use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::paiements_caisse::*;
use serde_json::json;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{conflit, db, introuvable, invalide, prochain_numero, publier_finance};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

impl PgEnt {
    /// PAY-160 — génère le bordereau de remise de ces chèques.
    pub async fn creer_remise_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerRemiseBody,
    ) -> Result<RemiseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        if b.reglement_ids.is_empty() || b.reglement_ids.len() > 500 {
            return Err(invalide("Une remise compte de 1 à 500 chèques."));
        }
        let mut ids = b.reglement_ids.clone();
        ids.sort();
        ids.dedup();
        if ids.len() != b.reglement_ids.len() {
            return Err(invalide("Un chèque figure deux fois dans la demande."));
        }
        let mut tx = self.fin_tx(etab).await?;
        // Les règlements, verrouillés dans un ordre fixe : deux remises simultanées ne s'interbloquent pas.
        let regs: Vec<(Uuid, String, i64)> = sqlx::query_as(
            "SELECT id, moyen, montant_centimes FROM ent_fin_reglement
              WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY id FOR UPDATE",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if regs.len() != ids.len() {
            return Err(introuvable());
        }
        if regs.iter().any(|(_, m, _)| m != "cheque") {
            return Err(invalide("Seuls des règlements en chèque se remettent par bordereau."));
        }
        let (annules,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fin_reglement_annulation WHERE etablissement_id = $1 AND reglement_id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if annules > 0 {
            return Err(conflit("Un de ces règlements est annulé : il ne se remet pas en banque."));
        }
        let (deja,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fin_remise_ligne WHERE etablissement_id = $1 AND reglement_id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 {
            return Err(conflit("Un de ces chèques a déjà été remis."));
        }
        let total: i64 = regs.iter().map(|(_, _, m)| m).sum();
        let numero = prochain_numero(&mut tx, etab, "remise_cheques").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_remise (id, etablissement_id, numero, nombre, total_centimes, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero as i32)
        .bind(regs.len() as i32)
        .bind(total)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (rid, _, m) in &regs {
            sqlx::query(
                "INSERT INTO ent_fin_remise_ligne (id, etablissement_id, remise_id, reglement_id, montant_centimes)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(rid)
            .bind(m)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_REMISE_CHEQUES,
            AggregateKind::Bank,
            id,
            None,
            json!({ "remise_id": id, "nombre": regs.len() }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "remise.creer", "remise").objet(id).montant(total),
        )
        .await?;
        let dto = RemiseDto {
            id,
            numero: numero as i32,
            nombre: regs.len() as i32,
            total_centimes: total,
            cree_le: chrono::Utc::now(),
            reglement_ids: ids,
            lignes: Vec::new(),
            etablissement: String::new(),
        };
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn remises_for_actor(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<Vec<RemiseDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<(Uuid, i32, i32, i64, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
            "SELECT id, numero, nombre, total_centimes, cree_le FROM ent_fin_remise
              WHERE etablissement_id = $1 ORDER BY numero DESC LIMIT 200",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, numero, nombre, total_centimes, cree_le)| RemiseDto {
                id,
                numero,
                nombre,
                total_centimes,
                cree_le,
                reglement_ids: Vec::new(),
                lignes: Vec::new(),
                etablissement: String::new(),
            })
            .collect())
    }

    pub async fn remise_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<RemiseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (numero, nombre, total, cree_le): (i32, i32, i64, chrono::DateTime<chrono::Utc>) = sqlx::query_as(
            "SELECT numero, nombre, total_centimes, cree_le FROM ent_fin_remise WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let lignes: Vec<(Uuid, Option<String>, Option<String>, i64, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT l.reglement_id, fo.libelle, r.reference, l.montant_centimes, r.recu_le
               FROM ent_fin_remise_ligne l
               JOIN ent_fin_reglement r ON r.etablissement_id = l.etablissement_id AND r.id = l.reglement_id
               LEFT JOIN ent_foyer fo ON fo.etablissement_id = r.etablissement_id AND fo.id = r.foyer_id
              WHERE l.etablissement_id = $1 AND l.remise_id = $2
              ORDER BY fo.libelle, r.recu_le, l.reglement_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (etablissement,): (String,) = sqlx::query_as(
            "SELECT coalesce((SELECT nom FROM ent_etablissement WHERE id = $1), 'Établissement')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(RemiseDto {
            id,
            numero,
            nombre,
            total_centimes: total,
            cree_le,
            reglement_ids: lignes.iter().map(|l| l.0).collect(),
            lignes: lignes
                .into_iter()
                .map(|(_, famille, reference, montant_centimes, recu_le)| RemiseLigneDto {
                    famille: famille.unwrap_or_else(|| "Famille sans nom".into()),
                    reference,
                    montant_centimes,
                    recu_le,
                })
                .collect(),
            etablissement,
        })
    }
}
