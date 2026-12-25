//! Socle 48 (comptabilité), lot CG9 : les **états de contrôle** en lecture seule (`§21.7`, CGA-236 et CGA-237) : grand livre d'un compte,
//! récapitulatif des journaux, balance à une date, balance âgée des tiers. Tout se lit sur les écritures **validées** : le brouillard n'y
//! figure pas ; même requête, même résultat à la date donnée. Les tiers sortent par leur numéro, jamais par un nom (R-CG21).
//!
//! Hors de ce lot : lettrage manuel et automatique (CGA-229), rapprochement avec la balance du cabinet (CGA-235), dossier de révision.

use crate::comptabilite_cloture::DATE_COMPTABLE;
use crate::comptabilite::entite_id;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::comptabilite::*;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Un grand livre ne dépasse pas ce nombre de lignes : au-delà, on resserre la période.
const MAX_LIGNES_GRAND_LIVRE: i64 = 5_000;

/// Répartit les montants dus (du plus ancien au plus récent) en tranches d'ancienneté à la date `au`, après imputation des règlements
/// sur les plus anciens. Tranches : non échu, jusqu'à 30 jours, 31 à 60, 61 à 90, plus de 90. Rend aussi l'avance (règlements en trop).
pub(crate) fn ventiler(
    dus: &[(NaiveDate, i64)],
    reglements: i64,
    au: NaiveDate,
) -> ([i64; 5], i64) {
    let mut reste = reglements.max(0);
    let mut tranches = [0i64; 5];
    for (date, montant) in dus {
        let pris = reste.min(*montant);
        reste -= pris;
        let du = montant - pris;
        if du > 0 {
            let age = (au - *date).num_days();
            let t = match age {
                i64::MIN..=0 => 0,
                1..=30 => 1,
                31..=60 => 2,
                61..=90 => 3,
                _ => 4,
            };
            tranches[t] += du;
        }
    }
    (tranches, reste)
}

impl PgEnt {
    /// Grand livre d'un compte (`comptabilite.lire`) : lignes validées de l'exercice, dans l'ordre des numéros, avec solde progressif.
    pub async fn cg_grand_livre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        compte: &str,
        (du, au): (Option<NaiveDate>, Option<NaiveDate>),
    ) -> Result<GrandLivreDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        if du.zip(au).is_some_and(|(d, a)| a < d) {
            return Err(refus("période : la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let c: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(compte.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (compte_id, libelle) = c.ok_or_else(|| refus("compte inconnu"))?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(refus("exercice inconnu"));
        }
        let report: i64 = match du {
            Some(du) => sqlx::query_scalar(
                &format!("SELECT COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT \
                   FROM ent_cg_ecriture_ligne l \
                   JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                        AND e.etat = 'validee' AND e.exercice_id = $2 AND {d} < $4 \
                  WHERE l.etablissement_id = $1 AND l.compte_id = $3", d = DATE_COMPTABLE),
            )
            .bind(etab)
            .bind(exercice)
            .bind(compte_id)
            .bind(du)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            None => 0,
        };
        let rows: Vec<(NaiveDate, String, Option<i64>, Option<String>, String, Option<String>, i64, i64)> = sqlx::query_as(
            &format!("SELECT {d}, j.code, e.numero, e.piece_ref, COALESCE(l.libelle, e.libelle), t.numero, \
                    l.debit_centimes, l.credit_centimes \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                    AND e.etat = 'validee' AND e.exercice_id = $2 \
               JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
               LEFT JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
              WHERE l.etablissement_id = $1 AND l.compte_id = $3 \
                AND ($4::DATE IS NULL OR {d} >= $4) AND ($5::DATE IS NULL OR {d} <= $5) \
              ORDER BY {d}, e.numero NULLS LAST, l.ordre LIMIT $6", d = DATE_COMPTABLE),
        )
        .bind(etab)
        .bind(exercice)
        .bind(compte_id)
        .bind(du)
        .bind(au)
        .bind(MAX_LIGNES_GRAND_LIVRE + 1)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if rows.len() as i64 > MAX_LIGNES_GRAND_LIVRE {
            return Err(conflit("plus de 5 000 lignes : resserrer la période"));
        }
        let mut solde = report;
        let (mut td, mut tc) = (0i64, 0i64);
        let lignes = rows
            .into_iter()
            .map(
                |(
                    date_ecriture,
                    journal_code,
                    numero,
                    piece_ref,
                    libelle,
                    tiers_numero,
                    debit,
                    credit,
                )| {
                    solde += debit - credit;
                    td += debit;
                    tc += credit;
                    GrandLivreLigneDto {
                        date_ecriture,
                        journal_code,
                        numero,
                        piece_ref,
                        libelle,
                        tiers_numero,
                        debit_centimes: debit,
                        credit_centimes: credit,
                        solde_centimes: solde,
                    }
                },
            )
            .collect();
        Ok(GrandLivreDto {
            compte_numero: compte.trim().to_string(),
            compte_libelle: libelle,
            report_centimes: report,
            lignes,
            total_debit_centimes: td,
            total_credit_centimes: tc,
            solde_centimes: solde,
        })
    }

    /// Récapitulatif des journaux d'un exercice sur une période : écritures validées, bornes de numérotation, totaux (`comptabilite.lire`).
    pub async fn cg_journaux_recap_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        du: Option<NaiveDate>,
        au: Option<NaiveDate>,
    ) -> Result<Vec<JournalRecapDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        if du.zip(au).is_some_and(|(d, a)| a < d) {
            return Err(refus("période : la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(String, String, i64, Option<i64>, Option<i64>, i64, i64)> = sqlx::query_as(
            &format!("SELECT j.code, j.libelle, count(DISTINCT e.id), min(e.numero), max(e.numero), \
                    COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT \
               FROM ent_cg_ecriture e \
               JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
               JOIN ent_cg_ecriture_ligne l ON l.etablissement_id = e.etablissement_id AND l.ecriture_id = e.id \
              WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' \
                AND ($3::DATE IS NULL OR {d} >= $3) AND ($4::DATE IS NULL OR {d} <= $4) \
              GROUP BY j.code, j.libelle ORDER BY j.code", d = DATE_COMPTABLE),
        )
        .bind(etab)
        .bind(exercice)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|(code, libelle, nb, p, d, debit, credit)| JournalRecapDto {
                journal_code: code,
                journal_libelle: libelle,
                nb_ecritures: nb,
                premier_numero: p,
                dernier_numero: d,
                debit_centimes: debit,
                credit_centimes: credit,
            })
            .collect())
    }

    /// Balance des écritures validées de l'exercice jusqu'à la date `au` incluse (toutes si absente), avec soldes par compte.
    pub async fn cg_balance_detaillee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        au: Option<NaiveDate>,
    ) -> Result<BalanceDetailleeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<(String, String, i64, i64)> = sqlx::query_as(
            &format!("SELECT c.numero, c.libelle, COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                    AND e.etat = 'validee' AND e.exercice_id = $2 AND ($3::DATE IS NULL OR {d} <= $3) \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1 \
              GROUP BY c.numero, c.libelle ORDER BY c.numero", d = DATE_COMPTABLE),
        )
        .bind(etab)
        .bind(exercice)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (mut td, mut tc) = (0i64, 0i64);
        let lignes = rows
            .into_iter()
            .map(|(numero, libelle, debit, credit)| {
                td += debit;
                tc += credit;
                BalanceDetailLigneDto {
                    compte_numero: numero,
                    compte_libelle: libelle,
                    debit_centimes: debit,
                    credit_centimes: credit,
                    solde_debiteur_centimes: (debit - credit).max(0),
                    solde_crediteur_centimes: (credit - debit).max(0),
                }
            })
            .collect();
        Ok(BalanceDetailleeDto {
            au,
            lignes,
            total_debit_centimes: td,
            total_credit_centimes: tc,
        })
    }

    /// Balance âgée des tiers à la date `au` (`comptabilite.lire`, CGA-237) : lignes validées non lettrées ; le plus ancien est réglé en premier.
    pub async fn cg_balance_agee_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        au: NaiveDate,
    ) -> Result<BalanceAgeeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // (numéro, type, date d'échéance ou d'écriture, débit, crédit)
        let rows: Vec<(String, String, NaiveDate, i64, i64)> = sqlx::query_as(
            &format!("SELECT t.numero, t.type, COALESCE(l.echeance, {d}), l.debit_centimes, l.credit_centimes \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                    AND e.etat = 'validee' AND e.exercice_id = $2 AND {d} <= $3 \
               JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
              WHERE l.etablissement_id = $1 AND l.lettrage_code IS NULL \
              ORDER BY t.numero, COALESCE(l.echeance, {d}), e.numero, l.ordre", d = DATE_COMPTABLE),
        )
        .bind(etab)
        .bind(exercice)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // numéro → (type, dus datés, règlements)
        let mut par_tiers: BTreeMap<String, (String, Vec<(NaiveDate, i64)>, i64)> = BTreeMap::new();
        for (numero, type_tiers, date, debit, credit) in rows {
            let dette = type_tiers == "fournisseur";
            let (du, reglement) = if dette {
                (credit, debit)
            } else {
                (debit, credit)
            };
            let e = par_tiers
                .entry(numero)
                .or_insert((type_tiers, Vec::new(), 0));
            if du > 0 {
                e.1.push((date, du));
            }
            e.2 += reglement;
        }
        let mut out = BalanceAgeeDto {
            au,
            creances: Vec::new(),
            dettes: Vec::new(),
            total_creances_centimes: 0,
            total_dettes_centimes: 0,
        };
        for (numero, (type_tiers, dus, reglements)) in par_tiers {
            let (t, avance) = ventiler(&dus, reglements, au);
            let total: i64 = t.iter().sum::<i64>() - avance;
            if total == 0 && avance == 0 {
                continue;
            }
            let dette = type_tiers == "fournisseur";
            let ligne = BalanceAgeeLigneDto {
                tiers_numero: numero,
                type_tiers,
                non_echu_centimes: t[0],
                jusqu_a_30_centimes: t[1],
                de_31_a_60_centimes: t[2],
                de_61_a_90_centimes: t[3],
                plus_de_90_centimes: t[4],
                avance_centimes: avance,
                total_centimes: total,
            };
            if dette {
                out.total_dettes_centimes += total;
                out.dettes.push(ligne);
            } else {
                out.total_creances_centimes += total;
                out.creances.push(ligne);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::ventiler;
    use chrono::NaiveDate;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn le_plus_ancien_est_regle_en_premier() {
        let au = d(2026, 12, 31);
        let dus = [
            (d(2026, 8, 1), 10_000),
            (d(2026, 11, 20), 5_000),
            (d(2027, 1, 15), 2_000),
        ];
        // 12 000 réglés : le premier dû (100 €) puis 20 € du deuxième ; reste 30 € (41 jours : 31-60) et 20 € non échus.
        let (t, avance) = ventiler(&dus, 12_000, au);
        assert_eq!(t, [2_000, 0, 3_000, 0, 0]);
        assert_eq!(avance, 0);
        // Sans règlement : > 90 jours, 31-60 jours, non échu.
        let (t, _) = ventiler(&dus, 0, au);
        assert_eq!(t, [2_000, 0, 5_000, 0, 10_000]);
    }

    #[test]
    fn bornes_des_tranches_et_avance() {
        let au = d(2026, 12, 31);
        assert_eq!(ventiler(&[(au, 100)], 0, au).0, [100, 0, 0, 0, 0]);
        assert_eq!(
            ventiler(&[(d(2026, 12, 1), 100)], 0, au).0,
            [0, 100, 0, 0, 0]
        );
        assert_eq!(
            ventiler(&[(d(2026, 11, 30), 100)], 0, au).0,
            [0, 0, 100, 0, 0]
        );
        assert_eq!(
            ventiler(&[(d(2026, 10, 2), 100)], 0, au).0,
            [0, 0, 0, 100, 0]
        );
        assert_eq!(
            ventiler(&[(d(2026, 10, 1), 100)], 0, au).0,
            [0, 0, 0, 0, 100]
        );
        // Règlement supérieur au dû : avance.
        assert_eq!(ventiler(&[(d(2026, 12, 1), 100)], 250, au), ([0; 5], 150));
        assert_eq!(ventiler(&[], 80, au), ([0; 5], 80));
    }
}
