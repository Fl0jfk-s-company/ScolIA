//! Paiements, lot P11 : pilotage agrégé (`25_PAIEMENTS.md` PAY-209 ; R-F20, seuil de diffusion du socle 47).
//!
//! Une seule lecture, `pilotage_paiements_for_actor` (droit `facturation.pilotage`) : prévisionnel d'encaissements par mois
//! (échéances non couvertes, plus « en retard » et « sans échéance »), rejets et retours des trois derniers mois par motif,
//! impayés par tranche d'ancienneté. **Aucune donnée nominative** (ni foyer, ni élève, ni IBAN). Sous `SEUIL_DIFFUSION`
//! pièces, le montant d'une tranche d'impayés n'est pas rendu. Lecture seule : aucun fait comptable, aucun journal d'écriture.
//! Les écritures de banque par moyen vers le 48 existent déjà (encaissement par moyen, remise de chèques, rejet de
//! prélèvement : `comptabilite_faits.rs`) ; ce lot ne les double pas.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
use ent_types::paiements_pilotage::*;
use uuid::Uuid;

use crate::finances::{aujourd_hui, db, FactureRow, SELECT_FACTURE};
use crate::{EntDbError, PgEnt};

const MOIS_PREVISION: usize = 6;

#[derive(sqlx::FromRow)]
pub(crate) struct EcheanceLigne {
    pub(crate) facture_id: Uuid,
    pub(crate) montant_centimes: i64,
    pub(crate) date_echeance: NaiveDate,
}

fn cle_mois(d: NaiveDate) -> String {
    format!("{:04}-{:02}", d.year(), d.month())
}

/// Répartit ce qui est déjà réglé sur les échéances, de la plus ancienne à la plus récente (même règle que
/// `echeances_couvertes` hors surendettement) et rend, pour chacune, ce qui reste dû.
pub(crate) fn restes_par_echeance(
    regle: i64,
    echeances: &[EcheanceLigne],
) -> Vec<(NaiveDate, i64)> {
    let mut pool = regle.max(0);
    echeances
        .iter()
        .map(|e| {
            let c = pool.min(e.montant_centimes);
            pool -= c;
            (e.date_echeance, e.montant_centimes - c)
        })
        .collect()
}

pub(crate) fn tranche(jours: i64) -> &'static str {
    match jours {
        ..=30 => "0-30",
        31..=60 => "31-60",
        61..=90 => "61-90",
        _ => "plus_de_90",
    }
}

impl PgEnt {
    /// PAY-209 : prévisionnel d'encaissements, rejets et impayés, agrégés.
    pub async fn pilotage_paiements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PilotagePaiementsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationPilotage)
            .await?;
        let jour = aujourd_hui();
        let mut tx = self.fin_tx(etab).await?;
        let factures: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture'"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ouvertes: Vec<&FactureRow> = factures.iter().filter(|f| f.reste() > 0).collect();
        let ids: Vec<Uuid> = ouvertes.iter().map(|f| f.id).collect();
        let echeances: Vec<EcheanceLigne> = sqlx::query_as(
            "SELECT facture_id, montant_centimes, date_echeance FROM ent_fac_echeance
              WHERE etablissement_id = $1 AND facture_id = ANY($2) ORDER BY facture_id, rang",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut par_facture: BTreeMap<Uuid, Vec<EcheanceLigne>> = BTreeMap::new();
        for e in echeances {
            par_facture.entry(e.facture_id).or_default().push(e);
        }

        let mut prevision: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        let mut impayes: BTreeMap<&'static str, (i64, i64)> = BTreeMap::new();
        for f in &ouvertes {
            let mut ajoute_impaye = None;
            match par_facture.get(&f.id) {
                Some(es) if !es.is_empty() => {
                    for (date, reste) in restes_par_echeance(f.regle(), es) {
                        if reste <= 0 {
                            continue;
                        }
                        let cle = if date < jour {
                            "en_retard".to_string()
                        } else {
                            cle_mois(date)
                        };
                        let p = prevision.entry(cle).or_default();
                        p.0 += reste;
                        p.1 += 1;
                        if date < jour && ajoute_impaye.is_none() {
                            ajoute_impaye = Some((jour - date).num_days());
                        }
                    }
                }
                _ => {
                    let p = prevision.entry("sans_echeance".to_string()).or_default();
                    p.0 += f.reste();
                    p.1 += 1;
                    if let Some(e) = f.emise_at {
                        let age = jour.signed_duration_since(e.date_naive()).num_days();
                        if age > 0 {
                            ajoute_impaye = Some(age);
                        }
                    }
                }
            }
            if let Some(age) = ajoute_impaye {
                let t = impayes.entry(tranche(age)).or_default();
                t.0 += 1;
                t.1 += f.reste();
            }
        }

        // Part déjà préparée en prélèvement, par mois d'exécution.
        let preleves: Vec<(NaiveDate, i64)> = sqlx::query_as(
            "SELECT date_execution, sum(montant_centimes)::BIGINT FROM ent_fac_sepa_prelevement
              WHERE etablissement_id = $1 AND statut IN ('prevu', 'exporte') AND date_execution >= $2 GROUP BY 1",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut preleve_mois: BTreeMap<String, i64> = BTreeMap::new();
        for (d, m) in preleves {
            *preleve_mois.entry(cle_mois(d)).or_default() += m;
        }

        // Les six prochains mois, y compris les mois sans échéance (une ligne vide vaut information).
        let mut previsionnel: Vec<PrevisionMoisDto> = Vec::new();
        for cle in ["en_retard", "sans_echeance"] {
            if let Some((m, n)) = prevision.get(cle) {
                previsionnel.push(PrevisionMoisDto {
                    mois: cle.into(),
                    attendu_centimes: *m,
                    nombre_pieces: *n,
                    dont_prelevement_centimes: 0,
                });
            }
        }
        let mut mois = NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1).unwrap_or(jour);
        for _ in 0..MOIS_PREVISION {
            let cle = cle_mois(mois);
            let (m, n) = prevision.get(&cle).copied().unwrap_or((0, 0));
            previsionnel.push(PrevisionMoisDto {
                mois: cle.clone(),
                attendu_centimes: m,
                nombre_pieces: n,
                dont_prelevement_centimes: preleve_mois.get(&cle).copied().unwrap_or(0).min(m),
            });
            mois = mois
                .checked_add_months(chrono::Months::new(1))
                .unwrap_or(mois);
        }

        // Rejets, retours et remboursements des trois derniers mois, par motif.
        let depuis = NaiveDate::from_ymd_opt(jour.year(), jour.month(), 1)
            .and_then(|d| d.checked_sub_months(chrono::Months::new(2)))
            .unwrap_or(jour);
        let rejets_bruts: Vec<(NaiveDate, String, String, i64)> = sqlx::query_as(
            "SELECT date_reglement, code_motif, libelle_motif, montant_centimes FROM ent_pay_rtransaction
              WHERE etablissement_id = $1 AND date_reglement >= $2",
        )
        .bind(etab)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut rejets: BTreeMap<String, (i64, i64, BTreeMap<String, (String, i64)>)> =
            BTreeMap::new();
        for (d, code, libelle, montant) in rejets_bruts {
            let r = rejets.entry(cle_mois(d)).or_default();
            r.0 += 1;
            r.1 += montant;
            r.2.entry(code).or_insert_with(|| (libelle, 0)).1 += 1;
        }
        let rejets: Vec<RejetsMoisDto> = rejets
            .into_iter()
            .rev()
            .map(|(mois, (nombre, montant, motifs))| RejetsMoisDto {
                mois,
                nombre,
                montant_centimes: montant,
                motifs: motifs
                    .into_iter()
                    .map(|(code, (libelle, nombre))| MotifRejetDto {
                        code,
                        libelle,
                        nombre,
                    })
                    .collect(),
            })
            .collect();

        let total_impaye_centimes: i64 = impayes.values().map(|t| t.1).sum();
        let impayes: Vec<ImpayesTrancheDto> = ["0-30", "31-60", "61-90", "plus_de_90"]
            .iter()
            .map(|t| {
                let (n, m) = impayes.get(t).copied().unwrap_or((0, 0));
                ImpayesTrancheDto {
                    tranche: (*t).into(),
                    nombre_pieces: n,
                    montant_centimes: if n >= SEUIL_DIFFUSION || n == 0 {
                        Some(m)
                    } else {
                        None
                    },
                }
            })
            .collect();
        Ok(PilotagePaiementsDto {
            jour,
            previsionnel,
            rejets,
            impayes,
            total_impaye_centimes,
            seuil_diffusion: SEUIL_DIFFUSION,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(montant: i64, jour: u32) -> EcheanceLigne {
        EcheanceLigne {
            facture_id: Uuid::nil(),
            montant_centimes: montant,
            date_echeance: NaiveDate::from_ymd_opt(2026, 10, jour).unwrap(),
        }
    }

    #[test]
    fn le_regle_couvre_les_plus_anciennes_echeances() {
        let r = restes_par_echeance(150, &[e(100, 5), e(100, 15), e(100, 25)]);
        assert_eq!(r.iter().map(|x| x.1).collect::<Vec<_>>(), vec![0, 50, 100]);
        assert_eq!(restes_par_echeance(-5, &[e(10, 1)])[0].1, 10);
    }

    #[test]
    fn tranches_d_anciennete() {
        assert_eq!(tranche(1), "0-30");
        assert_eq!(tranche(30), "0-30");
        assert_eq!(tranche(31), "31-60");
        assert_eq!(tranche(90), "61-90");
        assert_eq!(tranche(91), "plus_de_90");
    }
}
