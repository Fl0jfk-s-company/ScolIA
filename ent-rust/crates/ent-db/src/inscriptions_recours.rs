//! INS-66 : recours enregistrés et instruits par la direction (`inscriptions.decider`). La réponse
//! ne change pas l'état du dossier : une nouvelle décision se prend par la décision (INS-33).

use chrono::Duration;
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::inscriptions_recours::{RecoursBody, RecoursDto, ReponseRecoursBody};
use serde_json::json;
use uuid::Uuid;

use crate::inscriptions::{commit, db, dossier_tx, invalide, publier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

type Ligne = (
    Uuid,
    chrono::NaiveDate,
    String,
    String,
    chrono::NaiveDate,
    Option<String>,
    Option<chrono::DateTime<chrono::Utc>>,
);

impl PgEnt {
    pub async fn recours_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<RecoursDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, dossier).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        dossier_tx(&mut tx, etab, dossier).await?;
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT id, recu_le, auteur, objet, reponse_avant, reponse, repondu_le
               FROM ent_inscription_recours
              WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY recu_le, enregistre_le",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| RecoursDto {
                id: l.0,
                recu_le: l.1,
                auteur: l.2,
                objet: l.3,
                reponse_avant: l.4,
                reponse: l.5,
                repondu_le: l.6,
            })
            .collect())
    }

    pub async fn enregistrer_recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
        b: &RecoursBody,
    ) -> Result<Vec<RecoursDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, dossier).await?;
        let (auteur, objet) = (b.auteur.trim(), b.objet.trim());
        if auteur.is_empty() || auteur.chars().count() > 160 {
            return Err(invalide(
                "indiquez qui forme le recours (160 caractères au plus)",
            ));
        }
        if !(3..=2000).contains(&objet.chars().count()) {
            return Err(invalide("objet du recours : 3 à 2000 caractères"));
        }
        if b.recu_le > domain_eleve::today_utc() {
            return Err(invalide(
                "la date de réception ne peut pas être dans le futur",
            ));
        }
        let avant = b.reponse_avant.unwrap_or(b.recu_le + Duration::days(30));
        if avant < b.recu_le {
            return Err(invalide("l'échéance précède la réception"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, dossier).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_inscription_recours
                (id, etablissement_id, dossier_id, recu_le, auteur, objet, reponse_avant, enregistre_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(b.recu_le)
        .bind(auteur)
        .bind(objet)
        .bind(avant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::INSCRIPTION_RECOURS_RECU,
            AggregateKind::Admission,
            dossier,
            d.eleve_id,
            json!({ "dossier_id": dossier, "recours_id": id }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        self.recours_dossier_for_actor(etab, actor, role, dossier)
            .await
    }

    pub async fn repondre_recours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        recours: Uuid,
        b: &ReponseRecoursBody,
    ) -> Result<Vec<RecoursDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        let reponse = b.reponse.trim();
        if !(3..=2000).contains(&reponse.chars().count()) {
            return Err(invalide("réponse motivée : 3 à 2000 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dossier: Uuid = sqlx::query_scalar(
            "SELECT dossier_id FROM ent_inscription_recours WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(recours)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        self.refuser_si_ecarte(etab, actor, role, dossier).await?;
        let n = sqlx::query(
            "UPDATE ent_inscription_recours SET reponse = $3, repondu_le = now(), repondu_par = $4
              WHERE etablissement_id = $1 AND id = $2 AND reponse IS NULL",
        )
        .bind(etab)
        .bind(recours)
        .bind(reponse)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(invalide("ce recours a déjà reçu une réponse"));
        }
        let d = dossier_tx(&mut tx, etab, dossier).await?;
        publier(
            &mut tx,
            etab,
            types::INSCRIPTION_RECOURS_REPONDU,
            AggregateKind::Admission,
            dossier,
            d.eleve_id,
            json!({ "dossier_id": dossier, "recours_id": recours }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        self.recours_dossier_for_actor(etab, actor, role, dossier)
            .await
    }
}
