//! Socle 49 (paie), lot RH3c : les compteurs de congés vivent seuls.
//!
//! * **réglages par défaut** (un geste, réglables ensuite) : types de compteurs usuels et règle des congés payés ;
//! * **passage planifié** : mois échus acquis, congés validés au socle 15 décomptés, congés annulés recrédités.
//!   Tout est idempotent ; les mouvements portent le compte qui a décidé la règle.
//!
//! Limites : la nature « congés payés, RTT, récupération » du socle 15 se décompte sur le compteur `cp` (à corriger à la
//! main pour un RTT ou une récupération) ; une absence dont les dates changent après décompte n'est pas recalculée.

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

/// 25 jours ouvrés par an / 12, en millièmes : équivalent des 2,5 jours ouvrables par mois (C. trav. L3141-3). La conversion
/// et la convention collective sont **à confirmer** par l'établissement.
pub const CP_MENSUEL_OUVRES_MILLI: i64 = 2_083;
const SOURCE_CP: &str = "C. trav. L3141-3 : 2,5 jours ouvrables par mois, soit 25 jours ouvrés par an ; conversion et convention collective à confirmer";
/// Rattrapage maximal des mois échus.
const MOIS_RATTRAPES: u32 = 24;

fn premier(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}

/// Mois échus à acquérir : du premier mois couvert par la règle la plus ancienne au mois précédant `jour`, 24 au plus.
pub fn mois_echus(regle_du: NaiveDate, jour: NaiveDate) -> Vec<NaiveDate> {
    let courant = premier(jour);
    let plancher = courant
        .checked_sub_months(Months::new(MOIS_RATTRAPES))
        .unwrap_or(courant);
    let mut m = premier(regle_du);
    if m < regle_du {
        m = m.checked_add_months(Months::new(1)).unwrap_or(courant);
    }
    m = m.max(plancher);
    let mut r = Vec::new();
    while m < courant {
        r.push(m);
        match m.checked_add_months(Months::new(1)) {
            Some(s) => m = s,
            None => break,
        }
    }
    r
}

impl PgEnt {
    /// Réglages par défaut (`rh.temps.gerer`) : déclare les compteurs manquants et, s'il n'y en a aucune, la règle
    /// d'acquisition des congés payés à partir de `depuis` (mois courant à défaut). Rejouable sans effet.
    pub async fn rh_installer_reglages_conges_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        depuis: Option<NaiveDate>,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<RegleAcquisitionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        let types = self.rh_types_compteur_a(etab, actor, role).await?;
        for (code, libelle, unite) in [
            ("cp", "Congés payés", "jours"),
            ("repos", "Repos et récupération", "jours"),
            ("heures_annualisees", "Heures annualisées", "heures"),
        ] {
            if !types.iter().any(|t| t.code == code) {
                let b = DeclarerCompteurBody {
                    code: code.into(),
                    libelle: libelle.into(),
                    unite: unite.into(),
                };
                self.rh_declarer_compteur_a(etab, actor, role, &b, maintenant)
                    .await?;
            }
        }
        let regles = self.rh_regles_acquisition_a(etab, actor, role).await?;
        if !regles.iter().any(|r| r.code == "cp") {
            let jour = {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                crate::paie_rh3b::jour_etab(&mut tx, etab, maintenant).await?
            };
            let b = DefinirRegleAcquisitionBody {
                du: premier(depuis.unwrap_or(jour)),
                au: None,
                quantite_mensuelle_milli: CP_MENSUEL_OUVRES_MILLI,
                plafond_milli: None,
                assimile_absences: true,
                source_texte: SOURCE_CP.into(),
                // La valeur est écrite en jours ouvrés : convertie vers le décompte de l'employeur à l'acquisition.
                conges_mode: Some(domain_eleve::paie_rh::CONGES_OUVRES.to_string()),
            };
            self.rh_definir_regle_acquisition_a(etab, actor, role, "cp", &b, maintenant)
                .await?;
        }
        self.rh_regles_acquisition_a(etab, actor, role).await
    }

    /// Le passage des compteurs, à la demande (`rh.temps.gerer`).
    pub async fn rh_passer_compteurs_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PassageCompteursDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        self.rh_passer_compteurs_interne(etab, maintenant).await
    }

    /// Tâche planifiée : tous les établissements ; l'échec de l'un n'arrête pas les autres. Rend le nombre de mouvements.
    pub async fn rh_passage_compteurs(&self, maintenant: DateTime<Utc>) -> Result<u32, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("paie_rh_compteurs"),
        )
        .await
        .map_err(db)?
        {
            match self.rh_passer_compteurs_interne(etab, maintenant).await {
                Ok(r) => total += r.acquisitions + r.decomptes + r.recredits,
                Err(e) => tracing::warn!(etablissement = %etab, "compteurs de congés : {e}"),
            }
        }
        Ok(total)
    }

    async fn rh_passer_compteurs_interne(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PassageCompteursDto, EntDbError> {
        let mut bilan = PassageCompteursDto::default();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let premiere: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT min(du) FROM ent_rh_regle_acquisition WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let Some(premiere) = premiere else {
            return Ok(bilan);
        };
        let jour = crate::paie_rh3b::jour_etab(&mut tx, etab, maintenant).await?;
        tx.commit().await.map_err(db)?;
        for mois in mois_echus(premiere, jour) {
            bilan.acquisitions += self
                .rh_acquerir_mois_interne(etab, None, mois, maintenant)
                .await?
                .creees;
        }

        // Congés validés à partir du début de la règle `cp`, pas encore décomptés ; puis congés annulés à recréditer.
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let regle: Option<(Uuid, NaiveDate, Uuid)> = sqlx::query_as(
            "SELECT t.id, r.du, r.decide_par_user_id FROM ent_rh_regle_acquisition r \
               JOIN ent_rh_compteur_type t ON t.etablissement_id = r.etablissement_id AND t.id = r.type_id \
              WHERE r.etablissement_id = $1 AND t.code = 'cp' AND t.unite = 'jours' ORDER BY r.du LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((type_cp, depuis, auteur)) = regle else {
            return Ok(bilan);
        };
        let a_decompter: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT ON (a.id) a.id, s.id FROM ent_absp_absence a \
               JOIN ent_rh_salarie s ON s.etablissement_id = a.etablissement_id AND s.agent_id = a.agent_id \
               LEFT JOIN ent_absp_nature n ON n.id = a.nature_id \
              WHERE a.etablissement_id = $1 AND a.cause = 'rh' AND NOT a.fin_provisoire \
                AND a.etat IN ('validee', 'prise_en_compte', 'traitee', 'close', 'passee') \
                AND (n.code = 'conge_paye' OR a.traitement = 'conge_paye') \
                AND ent_aujourdhui_etab($1, a.debut) >= $2 \
                AND NOT EXISTS (SELECT 1 FROM ent_rh_compteur_mvt m WHERE m.etablissement_id = $1 AND m.type_id = $3 \
                                   AND m.origine = 'prise' AND m.source_id = a.id) \
                AND NOT EXISTS (SELECT 1 FROM ent_rh_compteur_mvt r WHERE r.etablissement_id = $1 AND r.salarie_id = s.id \
                                   AND r.type_id = $3 AND r.origine = 'reprise' AND r.date_mvt > ent_aujourdhui_etab($1, a.debut)) \
              ORDER BY a.id, EXISTS (SELECT 1 FROM ent_rh_contrat k WHERE k.etablissement_id = s.etablissement_id \
                        AND k.salarie_id = s.id AND k.etat IN ('signe', 'en_cours', 'rompu', 'termine') \
                        AND k.du <= ent_aujourdhui_etab($1, a.debut) \
                        AND (COALESCE(k.fin_le, k.au) IS NULL OR COALESCE(k.fin_le, k.au) >= ent_aujourdhui_etab($1, a.debut))) DESC, \
                    s.cree_le",
        )
        .bind(etab)
        .bind(depuis)
        .bind(type_cp)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let a_recrediter: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT a.id, m.salarie_id FROM ent_rh_compteur_mvt m \
               JOIN ent_absp_absence a ON a.etablissement_id = m.etablissement_id AND a.id = m.source_id \
              WHERE m.etablissement_id = $1 AND m.type_id = $2 AND m.origine = 'prise' AND a.etat = 'annulee' \
                AND NOT EXISTS (SELECT 1 FROM ent_rh_compteur_mvt c WHERE c.etablissement_id = $1 AND c.type_id = $2 \
                                   AND c.origine = 'correction' AND c.source_id = m.source_id)",
        )
        .bind(etab)
        .bind(type_cp)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for (absence, salarie) in a_decompter {
            match self
                .rh_decompter_interne(etab, auteur, false, salarie, "cp", absence, maintenant)
                .await
            {
                Ok(_) => bilan.decomptes += 1,
                // Aucun jour ouvré, ou décompte fait entre-temps : rien à faire.
                Err(EntDbError::Refus(_, _)) => {}
                Err(e) => return Err(e),
            }
        }
        for (absence, salarie) in a_recrediter {
            match self
                .rh_recrediter_interne(etab, auteur, false, salarie, "cp", absence, maintenant)
                .await
            {
                Ok(_) => bilan.recredits += 1,
                Err(EntDbError::Refus(_, _)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(bilan)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn seuls_les_mois_echus_sont_acquis() {
        assert_eq!(
            mois_echus(d(2026, 9, 1), d(2026, 12, 26)),
            vec![d(2026, 9, 1), d(2026, 10, 1), d(2026, 11, 1)]
        );
        // Règle commencée en cours de mois : à partir du mois suivant.
        assert_eq!(
            mois_echus(d(2026, 10, 2), d(2026, 12, 1)),
            vec![d(2026, 11, 1)]
        );
        assert!(mois_echus(d(2026, 12, 1), d(2026, 12, 26)).is_empty());
        assert_eq!(mois_echus(d(2020, 1, 1), d(2026, 12, 26)).len(), 24);
    }
}
