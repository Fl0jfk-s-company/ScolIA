//! Facturation par payeur : les comptes qui paient pour un enfant, ce qui manque à chacun, et la tranche imposée (6458).
//!
//! Le quotient et la tranche disent les ressources d'un foyer : leurs montants et le motif ne sont rendus qu'à qui gère la
//! facturation (`facturation.gerer`) ; la lecture seule sait qu'ils existent.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::finances_comptes::{
    CompteEnfantDto, CompteIncompletDto, TrancheImposeeBody, TrancheImposeeDto,
};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::introuvable;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};

#[derive(sqlx::FromRow)]
struct Ligne {
    eleve_id: Uuid,
    eleve: String,
    foyer_id: Uuid,
    libelle: Option<String>,
    nature: String,
    rib: bool,
    mandats: i64,
    mode: String,
    quotient: Option<i64>,
    impose: Option<i64>,
    impose_motif: Option<String>,
    impose_le: Option<DateTime<Utc>>,
    grille_a_tranches: bool,
    payeur_connecte: bool,
    payeurs: Vec<String>,
    partage: Vec<String>,
}

/// Ce qui manque à un compte avant l'émission, en mots pour le secrétariat.
fn manques(l: &Ligne) -> Vec<String> {
    let mut m = Vec::new();
    if l.mode == "prelevement" && l.mandats == 0 {
        m.push(if l.rib {
            "mandat de prélèvement à signer"
        } else {
            "RIB et mandat de prélèvement"
        });
    }
    if l.grille_a_tranches && l.quotient.is_none() && l.impose.is_none() {
        m.push("quotient familial (plein tarif appliqué)");
    }
    if !l.payeur_connecte {
        m.push("aucun payeur avec un compte de connexion");
    }
    m.into_iter().map(String::from).collect()
}

fn annee_valide(annee: &str) -> Result<(), EntDbError> {
    let ok = annee.len() == 9
        && annee.split_once('-').is_some_and(|(a, b)| {
            matches!((a.parse::<u16>(), b.parse::<u16>()), (Ok(a), Ok(b)) if b == a + 1)
        });
    ok.then_some(())
        .ok_or_else(|| refus("année scolaire attendue sous la forme 2026-2027"))
}

/// Comptes payeurs des enfants : d'un enfant (`eleve`), sinon de tous les enfants présents ou préinscrits.
async fn lignes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    annee: &str,
    eleve: Option<Uuid>,
) -> Result<Vec<Ligne>, EntDbError> {
    sqlx::query_as(
        "WITH base AS (
            SELECT DISTINCT e.id AS eleve_id, concat_ws(' ', e.nom, e.prenom) AS eleve, pc.foyer_id
              FROM ent_eleve e
              JOIN ent_fin_payeur_compte pc ON pc.etablissement_id = e.etablissement_id AND pc.eleve_id = e.id AND NOT pc.ancien
             WHERE e.etablissement_id = $1 AND ($3::uuid IS NULL OR e.id = $3)
               AND ($3::uuid IS NOT NULL OR e.status IN ('actif', 'preinscrit'))
         )
         SELECT b.eleve_id, b.eleve, b.foyer_id, f.libelle, f.nature,
                EXISTS (SELECT 1 FROM ent_foyer_iban_histo i WHERE i.etablissement_id = $1 AND i.foyer_id = b.foyer_id) AS rib,
                (SELECT count(*) FROM ent_fac_sepa_mandat m
                  WHERE m.etablissement_id = $1 AND m.foyer_id = b.foyer_id AND m.statut = 'actif') AS mandats,
                COALESCE((SELECT c.mode_paiement FROM ent_fin_compte_payeur c
                           WHERE c.etablissement_id = $1 AND c.foyer_id = b.foyer_id), 'prelevement') AS mode,
                (SELECT q.quotient_centimes FROM ent_foyer_quotient q
                  WHERE q.etablissement_id = $1 AND q.foyer_id = b.foyer_id AND q.annee_scolaire = $2) AS quotient,
                t.quotient_centimes AS impose, t.motif AS impose_motif, t.created_at AS impose_le,
                EXISTS (SELECT 1 FROM ent_fin_tarif r WHERE r.etablissement_id = $1 AND r.annee_scolaire = $2 AND r.actif
                           AND (r.qf_min_centimes IS NOT NULL OR r.qf_max_centimes IS NOT NULL)) AS grille_a_tranches,
                EXISTS (SELECT 1 FROM ent_fin_payeur_compte p
                         WHERE p.etablissement_id = $1 AND p.foyer_id = b.foyer_id AND p.user_id IS NOT NULL) AS payeur_connecte,
                ARRAY(SELECT DISTINCT concat_ws(' ', pe.prenom, pe.nom) FROM ent_fin_payeur_compte p
                        JOIN ent_personne pe ON pe.etablissement_id = p.etablissement_id AND pe.id = p.personne_id
                       WHERE p.etablissement_id = $1 AND p.foyer_id = b.foyer_id AND p.eleve_id = b.eleve_id AND NOT p.ancien
                       ORDER BY 1) AS payeurs,
                ARRAY(SELECT DISTINCT concat_ws(' ', pe.prenom, pe.nom) FROM ent_eleve_lien_finances v
                        JOIN ent_personne pe ON pe.etablissement_id = v.etablissement_id AND pe.id = v.personne_id
                       WHERE v.etablissement_id = $1 AND v.foyer_id = b.foyer_id AND v.eleve_id = b.eleve_id AND NOT v.payeur
                       ORDER BY 1) AS partage
           FROM base b
           JOIN ent_foyer f ON f.etablissement_id = $1 AND f.id = b.foyer_id
           LEFT JOIN ent_fin_tranche_imposee t ON t.etablissement_id = $1 AND t.foyer_id = b.foyer_id
                AND t.annee_scolaire = $2 AND t.retire_le IS NULL
          ORDER BY b.eleve, b.foyer_id
          LIMIT 20000",
    )
    .bind(etab)
    .bind(annee)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn libelle(l: &Ligne) -> String {
    l.libelle
        .clone()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| format!("Foyer {}", &l.foyer_id.simple().to_string()[..8]))
}

impl PgEnt {
    /// Comptes qui paient pour cet enfant (`facturation.lire`) : payeurs, partage, moyen de paiement, quotient, manques.
    pub async fn comptes_de_l_eleve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        annee: &str,
    ) -> Result<Vec<CompteEnfantDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        annee_valide(annee)?;
        let detail = self
            .fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await
            .is_ok();
        let mut tx = self.fin_tx(etab).await?;
        let existe: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        existe.ok_or_else(introuvable)?;
        let lignes = lignes(&mut tx, etab, annee, Some(eleve)).await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| CompteEnfantDto {
                foyer_id: l.foyer_id,
                libelle: libelle(&l),
                compte_propre: l.nature == "personne_seule",
                manques: manques(&l),
                mandats_actifs: l.mandats,
                mode_paiement: l.mode,
                rib_connu: l.rib || l.mandats > 0,
                quotient_saisi: l.quotient.is_some(),
                quotient_centimes: l.quotient.filter(|_| detail),
                tranche_imposee: l.impose.map(|q| TrancheImposeeDto {
                    quotient_centimes: detail.then_some(q),
                    motif: l.impose_motif.filter(|_| detail),
                    decidee_le: l.impose_le,
                }),
                payeurs: l.payeurs,
                en_partage: l.partage,
            })
            .collect())
    }

    /// Comptes auxquels il manque quelque chose avant l'émission (`facturation.lire`), un par enfant et compte.
    pub async fn comptes_incomplets_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<CompteIncompletDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        let lignes = lignes(&mut tx, etab, annee, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter_map(|l| {
                let manques = manques(&l);
                (!manques.is_empty()).then(|| CompteIncompletDto {
                    eleve_id: l.eleve_id,
                    foyer_id: l.foyer_id,
                    libelle: libelle(&l),
                    eleve: l.eleve,
                    payeurs: l.payeurs,
                    manques,
                })
            })
            .collect())
    }

    /// Retient un quotient pour un compte et une année (`facturation.gerer`) ; remplace la tranche en cours, gardée en trace.
    pub async fn imposer_tranche_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        b: &TrancheImposeeBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        annee_valide(&b.annee_scolaire)?;
        let motif = b.motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(refus("motif obligatoire (3 à 300 caractères)"));
        }
        if !(0..=100_000_000).contains(&b.quotient_centimes) {
            return Err(refus("quotient hors limites"));
        }
        let mut tx = self.fin_tx(etab).await?;
        verrou_compte(&mut tx, etab, foyer).await?;
        retirer(&mut tx, etab, actor, foyer, &b.annee_scolaire).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_tranche_imposee (id, etablissement_id, foyer_id, annee_scolaire, quotient_centimes, motif, decide_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(foyer)
        .bind(&b.annee_scolaire)
        .bind(b.quotient_centimes)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        noter(&mut tx, etab, actor, role, id, foyer, "tranche.imposer").await?;
        tx.commit().await.map_err(db)
    }

    /// Retire la tranche imposée en cours : le quotient saisi reprend sa place (`facturation.gerer`).
    pub async fn retirer_tranche_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        annee: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_compte(&mut tx, etab, foyer).await?;
        if retirer(&mut tx, etab, actor, foyer, annee).await? == 0 {
            return Err(conflit("aucune tranche imposée en cours sur ce compte"));
        }
        noter(&mut tx, etab, actor, role, foyer, foyer, "tranche.retirer").await?;
        tx.commit().await.map_err(db)
    }
}

async fn verrou_compte(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<(), EntDbError> {
    let f: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_foyer WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    f.map(|_| ()).ok_or_else(introuvable)
}

async fn retirer(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    annee: &str,
) -> Result<u64, EntDbError> {
    Ok(sqlx::query(
        "UPDATE ent_fin_tranche_imposee SET retire_le = now(), retire_par = $4, updated_at = now()
          WHERE etablissement_id = $1 AND foyer_id = $2 AND annee_scolaire = $3 AND retire_le IS NULL",
    )
    .bind(etab)
    .bind(foyer)
    .bind(annee)
    .bind(actor)
    .execute(conn)
    .await
    .map_err(db)?
    .rows_affected())
}

/// Trace au journal financier, sans montant de revenu ni motif.
async fn noter(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    objet: Uuid,
    foyer: Uuid,
    action: &'static str,
) -> Result<(), EntDbError> {
    journaliser_tx(
        conn,
        &Acte::new(etab, Some(actor), role, Chemin::Comptes, action, "tranche")
            .objet(objet)
            .foyer(foyer),
    )
    .await?;
    Ok(())
}
