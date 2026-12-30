//! Socle 48 (comptabilité), lot CG18 : **reprise à la bascule** (`§12`). La balance d'ouverture de l'ancien outil entre comme une
//! seule écriture d'à-nouveaux validée, datée du premier jour de l'exercice, dans le journal des à-nouveaux.
//!
//! Garde-fous : seulement des comptes de bilan (classes 1 à 5) ; chaque ligne porte un débit ou un crédit ; les totaux calculés
//! égalent les totaux **déclarés** de la balance de clôture officielle (écart zéro) et s'équilibrent ; un compte collectif porte un
//! tiers connu, désigné par son numéro ; l'exercice est ouvert et vierge (aucune écriture) ; la reprise ne se fait qu'une fois.
//!
//! Compléments (migration 8142) : les **immobilisations** reprises avec leurs amortissements antérieurs (aucune écriture, la
//! balance d'ouverture porte déjà les comptes 2 et 28 ; l'écart avec elle est signalé et refusé sauf accord), et la **balance N-1**
//! qui alimente la colonne comparative des premiers comptes annuels. Import par le corps JSON.

use crate::comptabilite::{compte_par_numero, compteur_suivant, entite_id, geste, valider_une};
use crate::comptabilite_immo::comptes_categorie;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use uuid::Uuid;

const MAX_LIGNES: usize = 30_000;

impl PgEnt {
    /// Reprend le fichier des immobilisations (`immobilisations.gerer`), après la balance d'ouverture de l'exercice.
    pub async fn cg_reprendre_immobilisations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &ReprendreImmobilisationsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RepriseImmobilisationsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ImmobilisationsGerer)
            .await?;
        if b.lignes.is_empty() || b.lignes.len() > 5_000 {
            return Err(refus("de 1 à 5 000 biens par reprise"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('cg_reprise_immo:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let du: Option<chrono::NaiveDate> =
            sqlx::query_scalar("SELECT du FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3 AND etat = 'ouvert'")
                .bind(etab)
                .bind(entite)
                .bind(exercice)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let du = du.ok_or_else(|| conflit("la reprise se fait sur un exercice ouvert"))?;
        for l in &b.lignes {
            let libelle = l.libelle.trim();
            if libelle.is_empty() || libelle.chars().count() > 160 {
                return Err(refus("libellé de 1 à 160 caractères"));
            }
            let (compte_immo, compte_amort) =
                comptes_categorie(&l.categorie).ok_or_else(|| refus("catégorie inconnue"))?;
            if !(1..=100_000_000_000).contains(&l.cout_centimes)
                || !(0..=l.cout_centimes).contains(&l.cumul_centimes)
            {
                return Err(refus("coût positif, amortissements entre zéro et le coût"));
            }
            if l.duree_restante_mois
                .is_some_and(|d| !(1..=600).contains(&d))
                || l.mise_en_service >= du
            {
                return Err(refus(
                    "durée restante de 1 à 600 mois, mise en service avant l'exercice",
                ));
            }
            if l.duree_restante_mois.is_some() && l.cumul_centimes == l.cout_centimes {
                return Err(refus(
                    "un bien totalement amorti n'a plus de durée restante",
                ));
            }
            let facture = l
                .facture_ref
                .as_deref()
                .map(str::trim)
                .filter(|f| !f.is_empty());
            if facture.is_some_and(|f| f.chars().count() > 120) {
                return Err(refus("référence de facture de 120 caractères au plus"));
            }
            let mut ids = [Uuid::nil(); 2];
            for (k, numero) in [compte_immo, compte_amort].into_iter().enumerate() {
                ids[k] = sqlx::query_scalar("SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif")
                    .bind(etab)
                    .bind(entite)
                    .bind(numero)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
                    .ok_or_else(|| conflit("compte d'immobilisation ou d'amortissement absent ou inactif du plan"))?;
            }
            let numero = format!(
                "I{:06}",
                compteur_suivant(&mut tx, etab, entite, "immobilisation").await?
            );
            // Durée d'origine inconnue : mois écoulés plus mois restants, pour l'affichage du bien.
            let ecoules = ((du - l.mise_en_service).num_days() / 30).clamp(0, 600) as i32;
            let duree = l.duree_restante_mois.map(|r| (ecoules + r).clamp(1, 600));
            sqlx::query(
                "INSERT INTO ent_cg_immobilisation (id, etablissement_id, entite_id, numero, libelle, categorie, compte_immobilisation_id, \
                        compte_amortissement_id, mise_en_service, cout_centimes, mode, duree_mois, facture_ref, cree_par_user_id, cree_le, \
                        cumul_repris_centimes, reprise_le, duree_restante_mois) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(entite)
            .bind(&numero)
            .bind(libelle)
            .bind(&l.categorie)
            .bind(ids[0])
            .bind(ids[1])
            .bind(l.mise_en_service)
            .bind(l.cout_centimes)
            .bind(if duree.is_some() { "lineaire" } else { "non_amorti" })
            .bind(duree)
            .bind(facture)
            .bind(actor)
            .bind(maintenant)
            .bind(l.cumul_centimes)
            .bind(du)
            .bind(l.duree_restante_mois)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // Contrôle « total des biens = balance d'ouverture » (CGA-358), compte par compte, tous biens repris confondus.
        let ecarts: Vec<(String, i64, i64)> = sqlx::query_as(
            "WITH biens AS ( \
                SELECT compte_immobilisation_id AS id, sum(cout_centimes)::BIGINT AS v FROM ent_cg_immobilisation \
                 WHERE etablissement_id = $1 AND entite_id = $2 AND reprise_le = $4 GROUP BY 1 \
                UNION ALL \
                SELECT compte_amortissement_id, -sum(cumul_repris_centimes)::BIGINT FROM ent_cg_immobilisation \
                 WHERE etablissement_id = $1 AND entite_id = $2 AND reprise_le = $4 GROUP BY 1), \
             balance AS ( \
                SELECT l.compte_id AS id, sum(l.debit_centimes - l.credit_centimes)::BIGINT AS v FROM ent_cg_ecriture_ligne l \
                  JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
                  JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id AND j.type = 'a_nouveaux' \
                 WHERE l.etablissement_id = $1 AND e.exercice_id = $3 AND e.etat = 'validee' GROUP BY 1) \
             SELECT c.numero, sum(b.v)::BIGINT, COALESCE(max(a.v), 0)::BIGINT FROM biens b \
               JOIN ent_cg_compte c ON c.etablissement_id = $1 AND c.id = b.id \
               LEFT JOIN balance a ON a.id = b.id \
              GROUP BY c.numero HAVING sum(b.v) <> COALESCE(max(a.v), 0) ORDER BY c.numero",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(du)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ecarts: Vec<EcartRepriseDto> = ecarts
            .into_iter()
            .map(|(compte_numero, biens, balance)| EcartRepriseDto {
                compte_numero,
                biens_centimes: biens.abs(),
                balance_centimes: balance.abs(),
            })
            .collect();
        // Écart non accepté : rien n'est enregistré, le détail revient à l'écran (la transaction est abandonnée).
        if !ecarts.is_empty() && !b.accepter_ecart {
            return Ok(RepriseImmobilisationsDto {
                nb_biens: 0,
                ecarts,
            });
        }
        geste(
            &mut tx,
            etab,
            actor,
            "immobilisations_reprises",
            Some(exercice),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RepriseImmobilisationsDto {
            nb_biens: b.lignes.len() as i64,
            ecarts,
        })
    }

    /// Enregistre (ou remplace) la balance de clôture de l'exercice précédent, pour la colonne N-1 (`comptabilite.parametrer`).
    pub async fn cg_saisir_balance_n1_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        b: &BalanceN1Body,
        maintenant: DateTime<Utc>,
    ) -> Result<i64, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if b.lignes.is_empty() || b.lignes.len() > MAX_LIGNES {
            return Err(refus("la balance N-1 porte de 1 à 30 000 lignes"));
        }
        let mut soldes = std::collections::BTreeMap::new();
        for l in &b.lignes {
            let numero = l.compte_numero.trim();
            if !matches!(numero.as_bytes().first(), Some(b'1'..=b'7'))
                || !(2..=10).contains(&numero.len())
                || !numero.bytes().all(|c| c.is_ascii_digit())
                || l.debit_centimes < 0
                || l.credit_centimes < 0
            {
                return Err(refus(
                    "chaque ligne porte un compte des classes 1 à 7 et des montants positifs",
                ));
            }
            *soldes.entry(numero.to_string()).or_insert(0_i64) +=
                l.debit_centimes - l.credit_centimes;
        }
        if soldes.values().sum::<i64>() != 0 {
            return Err(refus(
                "balance N-1 déséquilibrée : débits et crédits diffèrent",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let fige: Option<bool> = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_etat_annuel a WHERE a.etablissement_id = x.etablissement_id AND a.exercice_id = x.id AND a.etat = 'fige') \
               FROM ent_cg_exercice x WHERE x.etablissement_id = $1 AND x.entite_id = $2 AND x.id = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if fige.ok_or_else(|| refus("exercice inconnu"))? {
            return Err(conflit(
                "comptes annuels figés : la colonne N-1 ne change plus",
            ));
        }
        sqlx::query(
            "DELETE FROM ent_cg_balance_n1 WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (numero, solde) in &soldes {
            sqlx::query(
                "INSERT INTO ent_cg_balance_n1 (etablissement_id, exercice_id, compte_numero, solde_centimes, saisi_par_user_id, saisi_le) VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(etab)
            .bind(exercice)
            .bind(numero)
            .bind(solde)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "balance_n1_reprise",
            Some(exercice),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(soldes.len() as i64)
    }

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
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let reference = b.reference.trim();
        if reference.is_empty() || reference.chars().count() > 120 {
            return Err(refus("référence de la balance de 1 à 120 caractères"));
        }
        if b.lignes.is_empty() || b.lignes.len() > MAX_LIGNES {
            return Err(refus("la balance d'ouverture porte de 1 à 30 000 lignes"));
        }
        for l in &b.lignes {
            if l.debit_centimes < 0
                || l.credit_centimes < 0
                || (l.debit_centimes == 0) == (l.credit_centimes == 0)
            {
                return Err(refus(
                    "chaque ligne porte un débit ou un crédit strictement positif, pas les deux",
                ));
            }
            if !matches!(l.compte_numero.trim().as_bytes().first(), Some(b'1'..=b'5')) {
                return Err(refus(
                    "la balance d'ouverture ne porte que des comptes de bilan (classes 1 à 5)",
                ));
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
        let existantes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existantes > 0 {
            return Err(conflit(
                "exercice non vierge : la reprise se fait avant toute écriture (ou déjà faite)",
            ));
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
            let (compte, actif, nature) =
                compte_par_numero(&mut tx, etab, entite, l.compte_numero.trim()).await?;
            if !actif {
                return Err(refus("compte inactif dans la balance d'ouverture"));
            }
            let tiers: Option<Uuid> = match (
                l.tiers_numero.as_deref().map(str::trim),
                nature.as_str(),
            ) {
                (None | Some(""), "tiers_collectif") => {
                    return Err(refus("un compte collectif porte un tiers"))
                }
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
        geste(
            &mut tx,
            etab,
            actor,
            "a_nouveaux_generes",
            Some(id),
            Some("reprise"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RepriseDto {
            ecriture_id: id,
            nb_lignes: b.lignes.len() as i64,
            total_centimes: d,
        })
    }
}
