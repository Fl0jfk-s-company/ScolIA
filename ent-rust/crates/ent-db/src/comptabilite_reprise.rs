//! Socle 48 (comptabilité), lot CG18 : **reprise à la bascule** (`§12`). La balance d'ouverture de l'ancien outil entre comme une
//! seule écriture d'à-nouveaux validée, datée du premier jour de l'exercice, dans le journal des à-nouveaux.
//!
//! Garde-fous : seulement des comptes de bilan (classes 1 à 5) ; chaque ligne porte un débit ou un crédit ; les totaux calculés
//! égalent les totaux **déclarés** de la balance de clôture officielle (écart zéro) et s'équilibrent ; un compte collectif porte un
//! tiers connu, désigné par son numéro ; l'exercice est ouvert et vierge (aucune écriture) ; la reprise ne se fait qu'une fois.
//!
//! Hors de ce lot : reprise des immobilisations en plan d'amortissement (CG10), historique N-1 des comptes annuels, import de
//! fichier (le corps JSON est le format d'échange).

use crate::comptabilite::{compte_par_numero, entite_id, geste, valider_une};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use uuid::Uuid;

const MAX_LIGNES: usize = 30_000;

impl PgEnt {
    /// Reprend la balance d'ouverture d'un exercice (`comptabilite.parametrer`).
    pub async fn cg_reprendre_balance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &ReprendreBalanceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RepriseDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer).await?;
        let reference = b.reference.trim();
        if reference.is_empty() || reference.chars().count() > 120 {
            return Err(refus("référence de la balance de 1 à 120 caractères"));
        }
        if b.lignes.is_empty() || b.lignes.len() > MAX_LIGNES {
            return Err(refus("la balance d'ouverture porte de 1 à 30 000 lignes"));
        }
        for l in &b.lignes {
            if l.debit_centimes < 0 || l.credit_centimes < 0 || (l.debit_centimes == 0) == (l.credit_centimes == 0) {
                return Err(refus("chaque ligne porte un débit ou un crédit strictement positif, pas les deux"));
            }
            if !matches!(l.compte_numero.trim().as_bytes().first(), Some(b'1'..=b'5')) {
                return Err(refus("la balance d'ouverture ne porte que des comptes de bilan (classes 1 à 5)"));
            }
        }
        let d: i64 = b.lignes.iter().map(|l| l.debit_centimes).sum();
        let c: i64 = b.lignes.iter().map(|l| l.credit_centimes).sum();
        if d != c {
            return Err(refus("balance déséquilibrée : débits et crédits diffèrent"));
        }
        if d != b.total_debit_centimes || c != b.total_credit_centimes {
            return Err(refus("écart avec la balance de clôture officielle : les totaux déclarés ne correspondent pas"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ex: Option<(chrono::NaiveDate, String)> = sqlx::query_as(
            "SELECT du, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (du, etat) = ex.ok_or_else(|| refus("exercice inconnu"))?;
        if etat != "ouvert" {
            return Err(conflit("la reprise se fait sur un exercice ouvert"));
        }
        let existantes: i64 =
            sqlx::query_scalar("SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2")
                .bind(etab)
                .bind(exercice)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if existantes > 0 {
            return Err(conflit("exercice non vierge : la reprise se fait avant toute écriture (ou déjà faite)"));
        }
        let tenu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture e JOIN ent_cg_exercice x ON x.etablissement_id = e.etablissement_id AND x.id = e.exercice_id
                             WHERE e.etablissement_id = $1 AND x.entite_id = $2 AND x.du < $3 AND x.etat <> 'clos' AND e.etat = 'validee')",
        )
        .bind(etab)
        .bind(entite)
        .bind(du)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if tenu {
            return Err(conflit("un exercice antérieur est tenu ici : sa clôture reportera les soldes, pas de reprise de balance"));
        }
        let journal: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2 AND type = 'a_nouveaux' ORDER BY code LIMIT 1",
        )
        .bind(etab)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let journal = journal.ok_or_else(|| refus("journal des à-nouveaux absent"))?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_ecriture (id, etablissement_id, entite_id, exercice_id, journal_id, date_ecriture, libelle, \
                    saisie_manuelle, origine_type, origine_id, origine_version, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, false, 'cg_reprise', $8, 1, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(journal)
        .bind(du)
        .bind(format!("Reprise de la balance d'ouverture ({reference})"))
        .bind(exercice)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, l) in b.lignes.iter().enumerate() {
            let (compte, actif, nature) = compte_par_numero(&mut tx, etab, entite, l.compte_numero.trim()).await?;
            if !actif {
                return Err(refus("compte inactif dans la balance d'ouverture"));
            }
            let tiers: Option<Uuid> = match (l.tiers_numero.as_deref().map(str::trim), nature.as_str()) {
                (None | Some(""), "tiers_collectif") => return Err(refus("un compte collectif porte un tiers")),
                (None | Some(""), _) => None,
                (Some(n), _) => {
                    let t: Option<(Uuid, Uuid)> = sqlx::query_as(
                        "SELECT id, compte_collectif_id FROM ent_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3",
                    )
                    .bind(etab)
                    .bind(entite)
                    .bind(n)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    let (tid, collectif) = t.ok_or_else(|| refus("tiers inconnu de l'entité"))?;
                    if collectif != compte {
                        return Err(refus("le tiers ne relève pas de ce compte"));
                    }
                    Some(tid)
                }
            };
            sqlx::query(
                "INSERT INTO ent_cg_ecriture_ligne (id, etablissement_id, ecriture_id, ordre, compte_id, tiers_id, debit_centimes, \
                        credit_centimes) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
            .bind(compte)
            .bind(tiers)
            .bind(l.debit_centimes)
            .bind(l.credit_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        valider_une(&mut tx, etab, actor, id, maintenant).await?;
        geste(&mut tx, etab, actor, "a_nouveaux_generes", Some(id), Some("reprise"), maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(RepriseDto { ecriture_id: id, nb_lignes: b.lignes.len() as i64, total_centimes: d })
    }
}
