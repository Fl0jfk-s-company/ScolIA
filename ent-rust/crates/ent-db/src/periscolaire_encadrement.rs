//! Capacité de sécurité d'une séance (fiche 43, R-PS34) : élèves par encadrant déclarés sur l'activité, et taux de
//! CASF R227-16 pour un accueil collectif de mineurs. Au-delà, l'appel ne s'ouvre pas : on ajoute un encadrant, ou la
//! direction accepte l'effectif par une décision motivée.

use chrono::{Months, NaiveDate};
use ent_types::periscolaire::{DerogationCapaciteBody, EncadrementDto, RenfortBody};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::periscolaire::{activite_tx, journal_tx};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;

struct Capacite {
    par_encadrant: Option<i16>,
    accueil_mineurs: Option<String>,
    renforts: Vec<Uuid>,
    derogation_effectif: Option<i32>,
    derogation_motif: Option<String>,
    jour: NaiveDate,
}

async fn capacite_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<Capacite, EntDbError> {
    let l: (Option<i16>, Option<String>, Vec<Uuid>, Option<i32>, Option<String>, NaiveDate) = sqlx::query_as(
        "SELECT a.eleves_par_encadrant, a.accueil_mineurs, s.renfort_agent_ids, s.derogation_effectif, s.derogation_motif, s.jour
           FROM ent_per_seance s JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab).bind(seance).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)?;
    Ok(Capacite {
        par_encadrant: l.0,
        accueil_mineurs: l.1,
        renforts: l.2,
        derogation_effectif: l.3,
        derogation_motif: l.4,
        jour: l.5,
    })
}

/// Encadrants requis : le plus exigeant de la capacité déclarée et, pour un accueil collectif de mineurs, du taux
/// R227-16 (accueil de 5 heures au plus : 10 ou 14 par encadrant avant six ans, 14 ou 18 ensuite avec un projet
/// éducatif territorial). Un âge inconnu compte comme un enfant de moins de six ans.
pub(crate) fn encadrants_requis(
    total: i64,
    moins_de_six_ans: i64,
    par_encadrant: Option<i16>,
    accueil_mineurs: Option<&str>,
) -> i64 {
    if total <= 0 {
        return 0;
    }
    let declare = par_encadrant.map_or(1, |n| (total + i64::from(n) - 1) / i64::from(n));
    let legal = accueil_mineurs.map_or(1, |mode| {
        let (petits, grands): (i64, i64) = if mode == "acm_pedt" {
            (14, 18)
        } else {
            (10, 14)
        };
        // Somme des fractions, arrondie au supérieur une seule fois.
        let num = moins_de_six_ans * grands + (total - moins_de_six_ans) * petits;
        (num + petits * grands - 1) / (petits * grands)
    });
    declare.max(legal).max(1)
}

async fn petits_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleves: &[Uuid],
    jour: NaiveDate,
) -> Result<i64, EntDbError> {
    let seuil = jour.checked_sub_months(Months::new(72)).unwrap_or(jour);
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)
            AND (date_naissance IS NULL OR date_naissance > $3)",
    )
    .bind(etab)
    .bind(eleves)
    .bind(seuil)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Refuse l'appel d'une séance dont l'effectif dépasse l'encadrement présent et non couvert par une dérogation.
pub(crate) async fn exiger_encadrement_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
    eleves: &[Uuid],
) -> Result<(), EntDbError> {
    let c = capacite_tx(&mut *conn, etab, seance).await?;
    if c.par_encadrant.is_none() && c.accueil_mineurs.is_none() {
        return Ok(());
    }
    let total = eleves.len() as i64;
    let petits = petits_tx(&mut *conn, etab, eleves, c.jour).await?;
    let requis = encadrants_requis(total, petits, c.par_encadrant, c.accueil_mineurs.as_deref());
    let presents = 1 + c.renforts.len() as i64;
    if requis <= presents || c.derogation_effectif.is_some_and(|n| total <= i64::from(n)) {
        return Ok(());
    }
    Err(conflit(
        "Encadrement insuffisant pour cette séance : ajoutez un encadrant, ou demandez une dérogation motivée à la direction.",
    ))
}

impl PgEnt {
    async fn encadrement_dto_tx(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        seance: Uuid,
    ) -> Result<EncadrementDto, EntDbError> {
        let c = capacite_tx(tx, etab, seance).await?;
        let eleves: Vec<Uuid> = crate::periscolaire_soir::attendus_tx(tx, etab, seance)
            .await?
            .into_iter()
            .map(|x| x.eleve_id)
            .collect();
        let petits = petits_tx(tx, etab, &eleves, c.jour).await?;
        let limite = c.par_encadrant.is_some() || c.accueil_mineurs.is_some();
        let attendus = eleves.len() as i64;
        let requis = encadrants_requis(
            attendus,
            petits,
            c.par_encadrant,
            c.accueil_mineurs.as_deref(),
        );
        let encadrants = 1 + c.renforts.len() as i64;
        Ok(EncadrementDto {
            limite,
            attendus,
            encadrants,
            requis: if limite { requis } else { 0 },
            suffisant: !limite
                || requis <= encadrants
                || c.derogation_effectif
                    .is_some_and(|n| attendus <= i64::from(n)),
            renfort_agent_ids: c.renforts,
            derogation_motif: c.derogation_motif,
        })
    }

    pub async fn encadrement_seance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance: Uuid,
    ) -> Result<EncadrementDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_seance_tx(&mut tx, etab, actor, role, seance)
            .await?;
        self.encadrement_dto_tx(&mut tx, etab, seance).await
    }

    async fn exiger_seance_tx(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance: Uuid,
    ) -> Result<(), EntDbError> {
        let activite: Uuid = sqlx::query_scalar(
            "SELECT activite_id FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab).bind(seance).fetch_optional(&mut **tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let a = activite_tx(tx, etab, activite, false).await?;
        self.exiger_responsable_ou_gestion(tx, etab, actor, role, &a, Some(seance))
            .await
    }

    /// Ajoute ou retire un second encadrant sur une séance (responsable, suppléant ou gestion).
    pub async fn poser_renfort_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance: Uuid,
        b: &RenfortBody,
    ) -> Result<EncadrementDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_seance_tx(&mut tx, etab, actor, role, seance)
            .await?;
        if b.retirer {
            sqlx::query("UPDATE ent_per_seance SET renfort_agent_ids = array_remove(renfort_agent_ids, $3) WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(seance).bind(b.agent_id).execute(&mut *tx).await.map_err(ecriture)?;
        } else {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(b.agent_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
            let deja: bool = sqlx::query_scalar(
                "SELECT coalesce($3 = a.responsable_agent_id, false) OR coalesce($3 = s.suppleant_agent_id, false)
                   FROM ent_per_seance s JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
                  WHERE s.etablissement_id = $1 AND s.id = $2",
            )
            .bind(etab).bind(seance).bind(b.agent_id).fetch_one(&mut *tx).await.map_err(db)?;
            if deja {
                return Err(invalide("Cette personne encadre déjà la séance."));
            }
            sqlx::query("UPDATE ent_per_seance SET renfort_agent_ids = array_append(array_remove(renfort_agent_ids, $3), $3) WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(seance).bind(b.agent_id).execute(&mut *tx).await.map_err(ecriture)?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "seance_renfort",
            "Encadrement d'une séance modifié",
            serde_json::json!({ "seance_id": seance, "agent_id": b.agent_id, "retire": b.retirer }),
            actor,
        )
        .await?;
        let dto = self.encadrement_dto_tx(&mut tx, etab, seance).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Décision motivée de la direction : l'effectif attendu est accepté avec l'encadrement présent.
    pub async fn deroger_capacite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance: Uuid,
        b: &DerogationCapaciteBody,
    ) -> Result<EncadrementDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let motif = b.motif.trim();
        if motif.chars().count() < 5 || motif.chars().count() > 500 {
            return Err(invalide("Motivez la dérogation (5 à 500 caractères)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_seance_tx(&mut tx, etab, actor, role, seance)
            .await?;
        let actuel = self.encadrement_dto_tx(&mut tx, etab, seance).await?;
        sqlx::query("UPDATE ent_per_seance SET derogation_effectif = $3, derogation_motif = $4, derogation_par_user_id = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(seance).bind(actuel.attendus as i32).bind(motif).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "seance_capacite_derogation",
            "Dérogation à la capacité d'encadrement",
            serde_json::json!({ "seance_id": seance, "effectif": actuel.attendus, "encadrants": actuel.encadrants, "requis": actuel.requis }),
            actor,
        )
        .await?;
        let dto = self.encadrement_dto_tx(&mut tx, etab, seance).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::encadrants_requis;

    #[test]
    fn capacite_declaree_et_taux_legal() {
        // CPS-50 : 45 enfants de 3 à 6 ans avec deux animatrices.
        assert_eq!(encadrants_requis(45, 45, None, Some("acm")), 5);
        assert_eq!(encadrants_requis(45, 45, None, Some("acm_pedt")), 4);
        assert_eq!(encadrants_requis(28, 0, None, Some("acm")), 2);
        // Mixte : 10 petits (1) et 14 grands (1).
        assert_eq!(encadrants_requis(24, 10, None, Some("acm")), 2);
        assert_eq!(encadrants_requis(31, 0, Some(15), None), 3);
        assert_eq!(encadrants_requis(30, 0, Some(15), None), 2);
        assert_eq!(encadrants_requis(0, 0, Some(15), Some("acm")), 0);
    }
}
