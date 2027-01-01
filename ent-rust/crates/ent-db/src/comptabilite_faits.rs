//! Socle 48 (comptabilité), lot CG1c : branchement des **faits des socles 24 et 25** sur le port `comptabiliser` (§7.2, §7.4, R-CG1).
//!
//! Le domaine des finances garde sa propre vérité (factures, règlements, rejets) ; le 48 ne la recalcule jamais (24 §6.5). Ce lot lit
//! les faits **émis** et crée leur écriture en brouillard, **idempotente** par (type, identifiant du fait, version 1) : rejouer ne
//! change rien. Le branchement se fait par ce **rattrapage**, appelable à la demande (`POST /comptabilite/faits/finances`) et par un
//! contrôle planifié, plutôt que dans la transaction du fait : une indisponibilité de la comptabilité (entité non créée, exercice
//! absent, schéma refusé) ne bloque ainsi jamais une facturation ou un encaissement. Un fait qui ne passe pas est listé avec son motif,
//! sans rien écrire (point de sauvegarde par fait).
//!
//! Faits couverts : facture et avoir aux familles (`facture_famille`, `avoir_famille`), règlement (`encaissement_especes`,
//! `encaissement_cheque`, `encaissement_banque`) et son annulation (`annulation_encaissement_*`, écriture inverse), rejet d'un prélèvement déjà encaissé (`rejet_prelevement`).
//! L'imputation d'un crédit n'écrit en trésorerie que pour le trop-perçu d'un règlement (seul excédent jamais comptabilisé).
//! Non couverts, à valider avec l'expert-comptable : bourses et aides affectées (compte 441, §9.2), remise de chèques en banque,
//! remboursements, frais bancaires de rejet.

use crate::comptabilite::{entite_id, geste};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sqlx::PgConnection;
use uuid::Uuid;

/// Compte de réduction : le schéma `facture_famille` le porte lui-même (rôle `reduction`).
const COMPTE_REDUCTION: &str = "709000";
const MAX_FAITS: usize = 5000;

type EchecFait = (&'static str, String, String);

/// Tiers « famille » de l'entité pour un compte payeur du 24 ; créé au besoin, sous son numéro lisible (`C000123`, R-CG21).
async fn tiers_famille(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    fin_compte: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND fin_compte_id = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(fin_compte)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(id) = existant {
        return Ok(id);
    }
    let (collectif, _, _) =
        crate::comptabilite::compte_par_numero(conn, etab, entite, "411000").await?;
    let numero = crate::finances_sepa::tiers_tx(conn, etab, fin_compte).await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_tiers (id, etablissement_id, entite_id, numero, type, compte_collectif_id, fin_compte_id, cree_le) \
         VALUES ($1, $2, $3, $4, 'famille', $5, $6, $7)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(&numero)
    .bind(collectif)
    .bind(fin_compte)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(id)
}

fn motif(e: &EntDbError) -> String {
    match e {
        EntDbError::Refus(_, m) => m.to_string(),
        _ => "erreur interne : réessayer".to_string(),
    }
}

/// Imputations d'une facture ou d'un avoir à partir des totaux par compte de ses lignes (`comptes`) : le sens du schéma de l'avoir
/// est l'inverse de celui de la facture, les montants restent positifs. `Err` : le fait ne se comptabilise pas.
pub(crate) fn imputations_piece(
    avoir: bool,
    total: i64,
    comptes: &[(String, i64)],
    tiers: Uuid,
) -> Result<Vec<ImputationFait>, &'static str> {
    let signe = if avoir { -1 } else { 1 };
    let ttc = signe * total;
    if ttc <= 0 {
        return Err("montant nul ou de sens inattendu");
    }
    let mut imps = vec![ImputationFait {
        role: "ttc".into(),
        montant_centimes: ttc,
        compte_numero: None,
        tiers_id: Some(tiers),
    }];
    for (compte, somme) in comptes {
        let v = signe * somme;
        if compte == COMPTE_REDUCTION {
            if v < 0 {
                imps.push(ImputationFait {
                    role: "reduction".into(),
                    montant_centimes: -v,
                    compte_numero: None,
                    tiers_id: None,
                });
            } else if v > 0 {
                return Err("ligne de réduction de sens inattendu");
            }
        } else if compte == "441000" {
            return Err(
                "aide ou bourse affectée (compte 441) : schéma à valider avec l'expert-comptable",
            );
        } else if v > 0 {
            imps.push(ImputationFait {
                role: "produit".into(),
                montant_centimes: v,
                compte_numero: Some(compte.clone()),
                tiers_id: None,
            });
        } else if v < 0 {
            return Err("ligne négative hors réduction : à corriger dans la facturation");
        }
    }
    Ok(imps)
}

pub(crate) fn type_encaissement(moyen: &str) -> &'static str {
    match moyen {
        "especes" => "encaissement_especes",
        "cheque" => "encaissement_cheque",
        _ => "encaissement_banque",
    }
}

/// Fait inverse d'un règlement annulé (erreur de saisie, chèque impayé).
pub(crate) fn type_annulation(moyen: &str) -> &'static str {
    match moyen {
        "especes" => "annulation_encaissement_especes",
        "cheque" => "annulation_encaissement_cheque",
        _ => "annulation_encaissement_banque",
    }
}

/// Schéma de l'annulation, posé à la demande : celui de l'encaissement de l'entité, sens inversés (mêmes comptes, même journal).
async fn assurer_schema_annulation(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    encaissement: &str,
    annulation: &str,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let sid = Uuid::new_v4();
    let pose = sqlx::query(
        "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
         SELECT $1, $2, $3, $5, left('Annulation : ' || s.libelle, 160), s.journal_type, 1, DATE '2000-01-01', $6 FROM ent_cg_schema s \
          WHERE s.etablissement_id = $2 AND s.entite_id = $3 AND s.type_fait = $4 \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_schema x WHERE x.etablissement_id = $2 AND x.entite_id = $3 AND x.type_fait = $5) \
          ORDER BY s.version DESC LIMIT 1",
    )
    .bind(sid)
    .bind(etab)
    .bind(entite)
    .bind(encaissement)
    .bind(annulation)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if pose.rows_affected() == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, compte_id, optionnel) \
         SELECT gen_random_uuid(), l.etablissement_id, $1, l.ordre, l.role_montant, CASE l.sens WHEN 'D' THEN 'C' ELSE 'D' END, \
                l.source_compte, l.compte_id, l.optionnel \
           FROM ent_cg_schema_ligne l WHERE l.etablissement_id = $2 AND l.schema_id = ( \
                SELECT s.id FROM ent_cg_schema s WHERE s.etablissement_id = $2 AND s.entite_id = $3 AND s.type_fait = $4 \
                 ORDER BY s.version DESC LIMIT 1)",
    )
    .bind(sid)
    .bind(etab)
    .bind(entite)
    .bind(encaissement)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Schéma « perte sur créance » (654 contre le compte de la famille), posé au premier besoin.
async fn assurer_schema_perte(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let sid = Uuid::new_v4();
    let pose = sqlx::query(
        "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
         SELECT $1, $2, $3, 'perte_creance', 'Perte sur une créance de famille', 'od', 1, DATE '2000-01-01', $4 \
          WHERE NOT EXISTS (SELECT 1 FROM ent_cg_schema WHERE etablissement_id = $2 AND entite_id = $3 AND type_fait = 'perte_creance')",
    )
    .bind(sid)
    .bind(etab)
    .bind(entite)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if pose.rows_affected() == 0 {
        return Ok(());
    }
    let compte = crate::comptabilite::compte_par_numero(conn, etab, entite, "654000").await?.0;
    for (ordre, sens, source, fixe) in [(1i16, "D", "fixe", Some(compte)), (2, "C", "tiers", None)] {
        sqlx::query(
            "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, compte_id, optionnel) \
             VALUES (gen_random_uuid(), $1, $2, $3, 'montant', $4, $5, $6, false)",
        )
        .bind(etab)
        .bind(sid)
        .bind(ordre)
        .bind(sens)
        .bind(source)
        .bind(fixe)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Numéros des factures, avoirs, règlements et rejets datés de `du` à `au` sans écriture (mêmes critères que le
/// rattrapage). N'y sont pas, faute de schéma validé : les pièces portant une bourse (441) et les imputations de crédits.
pub(crate) async fn pieces_sans_ecriture(
    conn: &mut PgConnection,
    etab: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<String>, EntDbError> {
    let fuseau: String = sqlx::query_scalar(
        "SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris')",
    )
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query_scalar(
        "SELECT x.libelle FROM ( \
            SELECT f.numero AS libelle FROM ent_fac_facture f \
              WHERE f.etablissement_id = $1 AND f.statut <> 'brouillon' AND f.emise_at IS NOT NULL AND f.total_centimes <> 0 \
                AND (f.emise_at AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_fac_ligne l WHERE l.etablissement_id = f.etablissement_id AND l.facture_id = f.id \
                                AND l.categorie = 'bourse') \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = f.etablissement_id \
                                AND e.origine_type IN ('facture_famille', 'avoir_famille') AND e.origine_id = f.id) \
            UNION ALL \
            SELECT 'règlement ' || f.numero FROM ent_fac_encaissement c \
               JOIN ent_fac_facture f ON f.id = c.facture_id AND f.etablissement_id = c.etablissement_id \
              WHERE c.etablissement_id = $1 AND (c.montant_centimes > 0 OR c.contrepasse_encaissement_id IS NULL) \
                AND (c.encaisse_at AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_pay_credit_mouvement m \
                                  JOIN ent_pay_credit k ON k.etablissement_id = m.etablissement_id AND k.id = m.credit_id \
                                 WHERE m.etablissement_id = c.etablissement_id AND m.encaissement_id = c.id \
                                   AND m.type IN ('imputation', 'reprise') AND k.origine <> 'trop_percu') \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = c.etablissement_id \
                                AND (e.origine_type LIKE 'encaissement\\_%' OR e.origine_type LIKE 'annulation\\_encaissement\\_%') \
                                AND e.origine_id = c.id) \
            UNION ALL \
            SELECT 'rejet ' || f.numero FROM ent_fin_rejet r \
               JOIN ent_fac_sepa_prelevement pr ON pr.id = r.prelevement_id AND pr.etablissement_id = r.etablissement_id \
               JOIN ent_fac_facture f ON f.id = r.facture_id AND f.etablissement_id = r.etablissement_id \
              WHERE r.etablissement_id = $1 AND pr.encaissement_id IS NOT NULL \
                AND (r.traite_le AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = r.etablissement_id \
                                AND e.origine_type = 'rejet_prelevement' AND e.origine_id = r.id) \
            UNION ALL \
            SELECT 'perte ' || f.numero FROM ent_pay_creance_perte p \
               JOIN ent_fac_facture f ON f.id = p.facture_id AND f.etablissement_id = p.etablissement_id \
              WHERE p.etablissement_id = $1 AND (p.decide_le AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = p.etablissement_id \
                                AND e.origine_type = 'perte_creance' AND e.origine_id = p.id) \
         ) x ORDER BY x.libelle LIMIT 5000",
    )
    .bind(etab)
    .bind(du)
    .bind(au)
    .bind(&fuseau)
    .fetch_all(conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// Comptabilise en brouillard les faits des socles 24 et 25 de la période, sans écriture à ce jour (`comptabilite.saisir`).
    /// Idempotent : un fait déjà comptabilisé n'est pas relu. Un fait refusé est listé, rien n'est écrit pour lui ; un fait refusé
    /// pour un tiers ou un schéma manquant se reprend après correction.
    pub async fn cg_comptabiliser_finances_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ComptabiliserFinancesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RapportFaitsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        if b.au < b.du || (b.au - b.du).num_days() > 366 {
            return Err(refus("période : un an au plus, fin après début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        // Deux rattrapages simultanés se succèdent (le second ne trouve plus rien à faire).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_cg_faits_finances:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let fuseau: String = sqlx::query_scalar(
            "SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris')",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;

        // (id, type de pièce, numéro, compte payeur, total, date d'émission)
        let pieces: Vec<(Uuid, String, String, Option<Uuid>, i64, NaiveDate)> = sqlx::query_as(
            "SELECT f.id, f.type_piece, f.numero, f.compte_id, f.total_centimes, (f.emise_at AT TIME ZONE $4)::DATE \
               FROM ent_fac_facture f \
              WHERE f.etablissement_id = $1 AND f.statut <> 'brouillon' AND f.emise_at IS NOT NULL \
                AND (f.emise_at AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture e WHERE e.etablissement_id = f.etablissement_id \
                                AND e.origine_type IN ('facture_famille', 'avoir_famille') AND e.origine_id = f.id) \
              ORDER BY f.emise_at, f.numero LIMIT $5",
        )
        .bind(etab)
        .bind(b.du)
        .bind(b.au)
        .bind(&fuseau)
        .bind(MAX_FAITS as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Une contre-passation de règlement annulé (P1d) et la reprise d'un crédit déjà sorti (P7) donnent l'écriture inverse ; la
        // contre-passation d'une R-transaction (P4, `contrepasse_encaissement_id`) reste portée par son rejet.
        // L'imputation d'un crédit (et sa reprise) n'est un mouvement de trésorerie que pour le trop-perçu d'un règlement, dont
        // l'excédent n'a jamais été comptabilisé. Avoir (déjà au crédit du 411) et prélèvement en trop (déjà passé en entier en
        // banque) : aucune écriture. Crédits saisis à la main (bourse, voyage, caution, départ) : listés, à passer à la main.
        // (id, numéro de la facture, compte payeur, montant, date, moyen, annulation, origine du crédit saisi à la main)
        let encaissements: Vec<(Uuid, String, Option<Uuid>, i64, NaiveDate, String, bool, Option<String>)> = sqlx::query_as(
            "SELECT e.id, f.numero, f.compte_id, abs(e.montant_centimes), (e.encaisse_at AT TIME ZONE $4)::DATE, e.moyen, \
                    e.montant_centimes < 0, k.origine \
               FROM ent_fac_encaissement e \
               LEFT JOIN ent_pay_credit_mouvement m ON m.etablissement_id = e.etablissement_id AND m.encaissement_id = e.id \
                    AND m.type IN ('imputation', 'reprise') \
               LEFT JOIN ent_pay_credit k ON k.etablissement_id = m.etablissement_id AND k.id = m.credit_id \
               JOIN ent_fac_facture f ON f.id = e.facture_id AND f.etablissement_id = e.etablissement_id \
              WHERE e.etablissement_id = $1 AND (e.montant_centimes > 0 OR e.contrepasse_encaissement_id IS NULL) \
                AND (e.encaisse_at AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND (k.origine IS NULL OR k.origine NOT IN ('avoir', 'trop_percu_prelevement')) \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = e.etablissement_id \
                                AND (x.origine_type LIKE 'encaissement\\_%' OR x.origine_type LIKE 'annulation\\_encaissement\\_%') AND x.origine_id = e.id) \
              ORDER BY e.encaisse_at, e.id LIMIT $5",
        )
        .bind(etab)
        .bind(b.du)
        .bind(b.au)
        .bind(&fuseau)
        .bind(MAX_FAITS as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Un rejet d'un prélèvement déjà encaissé annule cet encaissement (KD-02) ; un rejet reçu avant l'exécution n'a rien écrit.
        let rejets: Vec<(Uuid, String, Option<Uuid>, i64, NaiveDate)> = sqlx::query_as(
            "SELECT r.id, f.numero, f.compte_id, r.montant_centimes, (r.traite_le AT TIME ZONE $4)::DATE \
               FROM ent_fin_rejet r \
               JOIN ent_fac_sepa_prelevement pr ON pr.id = r.prelevement_id AND pr.etablissement_id = r.etablissement_id \
               JOIN ent_fac_facture f ON f.id = r.facture_id AND f.etablissement_id = r.etablissement_id \
              WHERE r.etablissement_id = $1 AND pr.encaissement_id IS NOT NULL \
                AND (r.traite_le AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = r.etablissement_id \
                                AND x.origine_type = 'rejet_prelevement' AND x.origine_id = r.id) \
              ORDER BY r.traite_le, r.id LIMIT $5",
        )
        .bind(etab)
        .bind(b.du)
        .bind(b.au)
        .bind(&fuseau)
        .bind(MAX_FAITS as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;

        let mut rapport = RapportFaitsDto::default();
        let mut echecs: Vec<EchecFait> = Vec::new();

        for (id, type_piece, numero, compte, total, jour) in pieces {
            let avoir = type_piece == "avoir";
            let type_fait = if avoir {
                "avoir_famille"
            } else {
                "facture_famille"
            };
            let r = async {
                let mut sp = sqlx::Connection::begin(&mut *tx).await.map_err(db)?;
                let resultat = async {
                    let fin = compte.ok_or_else(|| refus("compte payeur manquant sur la pièce"))?;
                    let tiers = tiers_famille(&mut sp, etab, entite, fin, maintenant).await?;
                    let comptes: Vec<(String, i64)> = sqlx::query_as(
                        "SELECT CASE WHEN l.categorie = 'reduction' THEN '709000' \
                                     WHEN l.categorie = 'bourse' THEN '441000' \
                                     ELSE coalesce(a.compte_produit, '706000') END AS compte, \
                                sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT \
                           FROM ent_fac_ligne l \
                           LEFT JOIN ent_fac_ligne o ON o.id = l.ligne_origine_id AND o.etablissement_id = l.etablissement_id \
                           LEFT JOIN ent_fin_article a ON a.id = coalesce(l.article_id, o.article_id) \
                                AND a.etablissement_id = l.etablissement_id \
                          WHERE l.etablissement_id = $1 AND l.facture_id = $2 \
                          GROUP BY 1 ORDER BY 1",
                    )
                    .bind(etab)
                    .bind(id)
                    .fetch_all(&mut *sp)
                    .await
                    .map_err(db)?;
                    let imputations = imputations_piece(avoir, total, &comptes, tiers).map_err(refus)?;
                    let fait = FaitComptable {
                        type_fait: type_fait.into(),
                        fait_id: id,
                        version: 1,
                        date_fait: jour,
                        date_piece: Some(jour),
                        piece_ref: Some(numero.clone()),
                        libelle: format!("{} {numero}", if avoir { "Avoir" } else { "Facture" }),
                        journal_code: None,
                        parallele: false,
                        imputations,
                    };
                    let e = self.cg_comptabiliser_conn(&mut sp, etab, actor, &fait, false, maintenant).await?;
                    if !avoir {
                        // Échéance de la créance : la première de l'échéancier posé à l'émission ou, à défaut (pièce reprise), le délai de
                        // l'établissement. Le prévisionnel de trésorerie répartit ensuite la créance sur tout l'échéancier.
                        sqlx::query(
                            "UPDATE ent_cg_ecriture_ligne l SET echeance = COALESCE( \
                                    (SELECT min(x.date_echeance) FROM ent_fac_echeance x \
                                      WHERE x.etablissement_id = l.etablissement_id AND x.facture_id = $3), \
                                    $4::DATE + COALESCE((SELECT delai_echeance_famille_jours FROM ent_fin_parametres \
                                                          WHERE etablissement_id = l.etablissement_id), 30)::INT) \
                               FROM ent_cg_compte c \
                              WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 AND c.etablissement_id = l.etablissement_id \
                                AND c.id = l.compte_id AND c.numero LIKE '411%'",
                        )
                        .bind(etab)
                        .bind(e.id)
                        .bind(id)
                        .bind(jour)
                        .execute(&mut *sp)
                        .await
                        .map_err(db)?;
                    }
                    Ok(e)
                }
                .await;
                match resultat {
                    Ok(_) => sp.commit().await.map_err(db),
                    Err(e) => {
                        let _ = sp.rollback().await;
                        Err(e)
                    }
                }
            }
            .await;
            match r {
                Ok(()) if avoir => rapport.avoirs += 1,
                Ok(()) => rapport.factures += 1,
                Err(e) => echecs.push((type_fait, numero, motif(&e))),
            }
        }

        for (id, numero, compte, montant, jour, moyen, annulation, origine) in encaissements {
            let type_fait = if annulation {
                type_annulation(&moyen)
            } else {
                type_encaissement(&moyen)
            };
            if origine.is_some_and(|o| o != "trop_percu") {
                echecs.push((
                    type_fait,
                    numero,
                    "imputation d'un crédit saisi à la main : aucun mouvement de trésorerie, à passer en opération diverse".into(),
                ));
                continue;
            }
            let r = async {
                let mut sp = sqlx::Connection::begin(&mut *tx).await.map_err(db)?;
                let resultat = async {
                    let fin = compte.ok_or_else(|| refus("compte payeur manquant sur la pièce"))?;
                    let tiers = tiers_famille(&mut sp, etab, entite, fin, maintenant).await?;
                    if annulation {
                        assurer_schema_annulation(
                            &mut sp,
                            etab,
                            entite,
                            type_encaissement(&moyen),
                            type_fait,
                            maintenant,
                        )
                        .await?;
                    }
                    let fait = FaitComptable {
                        type_fait: type_fait.into(),
                        fait_id: id,
                        version: 1,
                        date_fait: jour,
                        date_piece: Some(jour),
                        piece_ref: Some(numero.clone()),
                        libelle: format!(
                            "{} {numero}",
                            if annulation {
                                "Annulation du règlement"
                            } else {
                                "Règlement"
                            }
                        ),
                        journal_code: None,
                        parallele: false,
                        imputations: vec![ImputationFait {
                            role: "montant".into(),
                            montant_centimes: montant,
                            compte_numero: None,
                            tiers_id: Some(tiers),
                        }],
                    };
                    self.cg_comptabiliser_conn(&mut sp, etab, actor, &fait, false, maintenant)
                        .await
                }
                .await;
                match resultat {
                    Ok(_) => sp.commit().await.map_err(db),
                    Err(e) => {
                        let _ = sp.rollback().await;
                        Err(e)
                    }
                }
            }
            .await;
            match r {
                Ok(()) => rapport.encaissements += 1,
                Err(e) => echecs.push((type_fait, numero, motif(&e))),
            }
        }

        for (id, numero, compte, montant, jour) in rejets {
            let r = async {
                let mut sp = sqlx::Connection::begin(&mut *tx).await.map_err(db)?;
                let resultat = async {
                    let fin = compte.ok_or_else(|| refus("compte payeur manquant sur la pièce"))?;
                    let tiers = tiers_famille(&mut sp, etab, entite, fin, maintenant).await?;
                    let fait = FaitComptable {
                        type_fait: "rejet_prelevement".into(),
                        fait_id: id,
                        version: 1,
                        date_fait: jour,
                        date_piece: Some(jour),
                        piece_ref: Some(numero.clone()),
                        libelle: format!("Rejet de prélèvement {numero}"),
                        journal_code: None,
                        parallele: false,
                        imputations: vec![ImputationFait {
                            role: "montant".into(),
                            montant_centimes: montant,
                            compte_numero: None,
                            tiers_id: Some(tiers),
                        }],
                    };
                    self.cg_comptabiliser_conn(&mut sp, etab, actor, &fait, false, maintenant)
                        .await
                }
                .await;
                match resultat {
                    Ok(_) => sp.commit().await.map_err(db),
                    Err(e) => {
                        let _ = sp.rollback().await;
                        Err(e)
                    }
                }
            }
            .await;
            match r {
                Ok(()) => rapport.rejets += 1,
                Err(e) => echecs.push(("rejet_prelevement", numero, motif(&e))),
            }
        }

        // Les pertes sur créances (socle 48 et effacements de surendettement) : 654 contre le compte de la famille.
        let pertes: Vec<(Uuid, String, Option<Uuid>, i64, NaiveDate)> = sqlx::query_as(
            "SELECT p.id, f.numero, f.compte_id, p.montant_centimes, (p.decide_le AT TIME ZONE $4)::DATE \
               FROM ent_pay_creance_perte p \
               JOIN ent_fac_facture f ON f.id = p.facture_id AND f.etablissement_id = p.etablissement_id \
              WHERE p.etablissement_id = $1 AND (p.decide_le AT TIME ZONE $4)::DATE BETWEEN $2 AND $3 \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_ecriture x WHERE x.etablissement_id = p.etablissement_id \
                                AND x.origine_type = 'perte_creance' AND x.origine_id = p.id) \
              ORDER BY p.decide_le, p.id LIMIT $5",
        )
        .bind(etab)
        .bind(b.du)
        .bind(b.au)
        .bind(&fuseau)
        .bind(MAX_FAITS as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id, numero, compte, montant, jour) in pertes {
            let r = async {
                let mut sp = sqlx::Connection::begin(&mut *tx).await.map_err(db)?;
                let resultat = async {
                    let fin = compte.ok_or_else(|| refus("compte payeur manquant sur la pièce"))?;
                    let tiers = tiers_famille(&mut sp, etab, entite, fin, maintenant).await?;
                    assurer_schema_perte(&mut sp, etab, entite, maintenant).await?;
                    let fait = FaitComptable {
                        type_fait: "perte_creance".into(),
                        fait_id: id,
                        version: 1,
                        date_fait: jour,
                        date_piece: Some(jour),
                        piece_ref: Some(numero.clone()),
                        libelle: format!("Perte sur créance {numero}"),
                        journal_code: None,
                        parallele: false,
                        imputations: vec![ImputationFait {
                            role: "montant".into(),
                            montant_centimes: montant,
                            compte_numero: None,
                            tiers_id: Some(tiers),
                        }],
                    };
                    self.cg_comptabiliser_conn(&mut sp, etab, actor, &fait, false, maintenant)
                        .await
                }
                .await;
                match resultat {
                    Ok(_) => sp.commit().await.map_err(db),
                    Err(e) => {
                        let _ = sp.rollback().await;
                        Err(e)
                    }
                }
            }
            .await;
            match r {
                Ok(()) => rapport.pertes += 1,
                Err(e) => echecs.push(("perte_creance", numero, motif(&e))),
            }
        }

        rapport.refuses = echecs
            .into_iter()
            .map(|(type_fait, piece, motif)| FaitRefuseDto {
                type_fait: type_fait.into(),
                piece,
                motif,
            })
            .collect();
        self.comptabiliser_cfa(&mut tx, etab, actor, entite, b.du, b.au, maintenant, &mut rapport)
            .await?;
        let detail = format!(
            "f{}_a{}_r{}_j{}_x{}",
            rapport.factures,
            rapport.avoirs,
            rapport.encaissements,
            rapport.rejets,
            rapport.refuses.len()
        );
        geste(
            &mut tx,
            etab,
            actor,
            "faits_finances_comptabilises",
            None,
            Some(&detail),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tiers() -> Uuid {
        Uuid::from_u128(7)
    }

    fn somme(imps: &[ImputationFait], role: &str) -> i64 {
        imps.iter()
            .filter(|i| i.role == role)
            .map(|i| i.montant_centimes)
            .sum()
    }

    #[test]
    fn facture_avec_reduction_equilibree() {
        // 1 000 € de produit, 100 € de réduction : 900 € dus.
        let comptes = vec![
            ("706100".to_string(), 100_000),
            ("709000".to_string(), -10_000),
        ];
        let imps = imputations_piece(false, 90_000, &comptes, tiers()).unwrap();
        assert_eq!(somme(&imps, "ttc"), 90_000);
        assert_eq!(somme(&imps, "reduction"), 10_000);
        assert_eq!(somme(&imps, "produit"), 100_000);
        assert_eq!(
            somme(&imps, "ttc") + somme(&imps, "reduction"),
            somme(&imps, "produit")
        );
    }

    #[test]
    fn avoir_inverse_les_signes_et_garde_des_montants_positifs() {
        let comptes = vec![
            ("706100".to_string(), -50_000),
            ("709000".to_string(), 5_000),
        ];
        let imps = imputations_piece(true, -45_000, &comptes, tiers()).unwrap();
        assert_eq!(somme(&imps, "ttc"), 45_000);
        assert_eq!(somme(&imps, "reduction"), 5_000);
        assert_eq!(somme(&imps, "produit"), 50_000);
        assert!(imps.iter().all(|i| i.montant_centimes > 0));
    }

    #[test]
    fn cas_refuses_sans_ecriture() {
        assert!(imputations_piece(false, 0, &[], tiers()).is_err());
        assert!(imputations_piece(false, -100, &[("706100".into(), -100)], tiers()).is_err());
        assert!(imputations_piece(true, 100, &[("706100".into(), 100)], tiers()).is_err());
        let bourse = vec![
            ("706100".to_string(), 100_000),
            ("441000".to_string(), -20_000),
        ];
        let e = imputations_piece(false, 80_000, &bourse, tiers()).unwrap_err();
        assert!(e.contains("441"));
        let negatif = vec![
            ("706100".to_string(), 100_000),
            ("706200".to_string(), -1_000),
        ];
        assert!(imputations_piece(false, 99_000, &negatif, tiers()).is_err());
    }

    #[test]
    fn moyens_vers_types_de_fait() {
        assert_eq!(type_encaissement("especes"), "encaissement_especes");
        assert_eq!(type_encaissement("cheque"), "encaissement_cheque");
        for m in ["virement", "cb", "autre", "prelevement"] {
            assert_eq!(type_encaissement(m), "encaissement_banque");
        }
    }
}
