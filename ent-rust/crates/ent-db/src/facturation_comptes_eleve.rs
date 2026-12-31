//! Facturation par payeur : les comptes qui paient pour un enfant, ce qui manque à chacun, et la tranche imposée (6458).
//!
//! Le quotient et la tranche disent les ressources d'un foyer : leurs montants et le motif ne sont rendus qu'à qui gère la
//! facturation (`facturation.gerer`) ; la lecture seule sait qu'ils existent.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::finances_comptes::{
    CompteEnfantDto, CompteIncompletDto, MandatChoixDto, OrdreFratrie, TrancheImposeeBody, TrancheImposeeDto,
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
    mandat_designe: bool,
    mode: String,
    quotient: Option<i64>,
    quotient_an_dernier: bool,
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
    if l.mode == "prelevement" && l.mandats > 1 && !l.mandat_designe {
        m.push("plusieurs mandats actifs : désignez celui à prélever");
    }
    if l.mode == "prelevement" && l.mandats == 0 {
        m.push(if l.rib {
            "mandat de prélèvement à signer"
        } else {
            "RIB et mandat de prélèvement"
        });
    }
    if l.grille_a_tranches && l.quotient.is_none() && l.impose.is_none() {
        m.push(if l.quotient_an_dernier {
            "quotient familial à renouveler (saisi l'an dernier, plein tarif appliqué)"
        } else {
            "quotient familial (plein tarif appliqué)"
        });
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

/// « 2030-2031 » → « 2029-2030 » ; vide si la forme est inattendue (aucun quotient ne correspond alors).
fn annee_precedente(annee: &str) -> String {
    annee
        .split_once('-')
        .and_then(|(a, _)| a.parse::<u16>().ok())
        .map(|a| format!("{}-{a}", a.saturating_sub(1)))
        .unwrap_or_default()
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
                EXISTS (SELECT 1 FROM ent_fin_compte_payeur c JOIN ent_fac_sepa_mandat m
                          ON m.etablissement_id = c.etablissement_id AND m.id = c.mandat_id AND m.foyer_id = c.foyer_id
                         WHERE c.etablissement_id = $1 AND c.foyer_id = b.foyer_id AND m.statut = 'actif') AS mandat_designe,
                COALESCE((SELECT c.mode_paiement FROM ent_fin_compte_payeur c
                           WHERE c.etablissement_id = $1 AND c.foyer_id = b.foyer_id), 'prelevement') AS mode,
                (SELECT q.quotient_centimes FROM ent_foyer_quotient q
                  WHERE q.etablissement_id = $1 AND q.foyer_id = b.foyer_id AND q.annee_scolaire = $2) AS quotient,
                EXISTS (SELECT 1 FROM ent_foyer_quotient q
                         WHERE q.etablissement_id = $1 AND q.foyer_id = b.foyer_id AND q.annee_scolaire = $4) AS quotient_an_dernier,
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
    .bind(annee_precedente(annee))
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
        let foyers: Vec<Uuid> = lignes.iter().filter(|l| l.mandats > 1).map(|l| l.foyer_id).collect();
        let mut choix = choix_de_mandats(&mut tx, etab, &foyers).await?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| CompteEnfantDto {
                mandats: choix.remove(&l.foyer_id).unwrap_or_default(),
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

    /// Désigne le mandat à prélever sur un compte qui en a plusieurs (`facturation.gerer`).
    pub async fn designer_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        mandat: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_compte(&mut tx, etab, foyer).await?;
        let ok: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_fac_sepa_mandat
              WHERE etablissement_id = $1 AND foyer_id = $2 AND id = $3 AND statut = 'actif'",
        )
        .bind(etab)
        .bind(foyer)
        .bind(mandat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        ok.ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_fin_compte_payeur (etablissement_id, foyer_id, mandat_id, updated_by)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, foyer_id) DO UPDATE SET mandat_id = $3, updated_by = $4",
        )
        .bind(etab)
        .bind(foyer)
        .bind(mandat)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        noter(&mut tx, etab, actor, role, mandat, foyer, "mandat.designer").await?;
        tx.commit().await.map_err(db)
    }

    /// Règle de fratrie de l'établissement : `true` = tous les comptes d'un même foyer de vie (`facturation.lire`).
    pub async fn regle_fratrie_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let v: Option<bool> = sqlx::query_scalar(
            "SELECT fratrie_par_foyer_de_vie FROM ent_fin_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v.unwrap_or(false))
    }

    /// Quel enfant a le rang 1 (`facturation.lire`).
    pub async fn ordre_fratrie_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<OrdreFratrie, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let v: Option<String> =
            sqlx::query_scalar("SELECT fratrie_ordre FROM ent_fin_parametres WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(OrdreFratrie::depuis_code(v.as_deref().unwrap_or_default()))
    }

    /// Change le rang 1 (`facturation.parametrer`) ; n'agit que sur les calculs à venir.
    pub async fn regler_ordre_fratrie_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ordre: OrdreFratrie,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "INSERT INTO ent_fin_parametres (etablissement_id, fratrie_ordre) VALUES ($1, $2)
             ON CONFLICT (etablissement_id) DO UPDATE SET fratrie_ordre = $2",
        )
        .bind(etab)
        .bind(ordre.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Comptes, "fratrie.ordre", "parametres").detail(ordre.code()),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Change la règle (`facturation.parametrer`) ; n'agit que sur les calculs à venir.
    pub async fn regler_fratrie_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        par_foyer_de_vie: bool,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationParametrer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "INSERT INTO ent_fin_parametres (etablissement_id, fratrie_par_foyer_de_vie) VALUES ($1, $2)
             ON CONFLICT (etablissement_id) DO UPDATE SET fratrie_par_foyer_de_vie = $2",
        )
        .bind(etab)
        .bind(par_foyer_de_vie)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Comptes, "fratrie.regle", "parametres")
                .detail(if par_foyer_de_vie { "foyer de vie" } else { "compte payeur" }),
        )
        .await?;
        tx.commit().await.map_err(db)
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
        let direction = self.a_action_etablissement(etab, actor, role, Action::FacturationVoter).await?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_compte(&mut tx, etab, foyer).await?;
        retirer(&mut tx, etab, actor, foyer, &b.annee_scolaire).await?;
        // Sans tranche imposée : le prix de référence pour mesurer la baisse.
        let reference = if direction {
            None
        } else {
            crate::finances_ajustements::annee_du_foyer(&mut tx, etab, &b.annee_scolaire, foyer).await?
        };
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
        if !direction {
            let apres = crate::finances_ajustements::annee_du_foyer(&mut tx, etab, &b.annee_scolaire, foyer).await?;
            let baisse = reference.zip(apres).map(|(r, a)| r - a);
            crate::finances_ajustements::exiger_sous_le_seuil(&mut tx, etab, baisse).await?;
        }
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

/// Mandat sur lequel prélever un compte : le seul actif, sinon celui que la comptabilité a désigné. Jamais un choix
/// arbitraire entre deux comptes bancaires, ni un mandat suspendu ou celui d'un payeur sorti (la base le refuserait).
pub(crate) async fn mandat_a_prelever(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    foyer: Uuid,
) -> Result<Result<(Uuid, String), &'static str>, EntDbError> {
    let actifs: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT m.id, m.rum, COALESCE(m.id = c.mandat_id, false) FROM ent_fac_sepa_mandat m
           LEFT JOIN ent_fin_compte_payeur c ON c.etablissement_id = m.etablissement_id AND c.foyer_id = m.foyer_id
          WHERE m.etablissement_id = $1 AND m.foyer_id = $2 AND m.statut = 'actif'
            AND ent_fin_mandat_utilisable(m.etablissement_id, m.id)",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(match actifs.as_slice() {
        [] => Err("aucun mandat actif utilisable"),
        [(id, rum, _)] => Ok((*id, rum.clone())),
        plusieurs => plusieurs
            .iter()
            .find(|m| m.2)
            .map(|m| (m.0, m.1.clone()))
            .ok_or("plusieurs mandats actifs : désignez celui à prélever"),
    })
}

async fn choix_de_mandats(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    foyers: &[Uuid],
) -> Result<HashMap<Uuid, Vec<MandatChoixDto>>, EntDbError> {
    let rows: Vec<(Uuid, Uuid, String, DateTime<Utc>, Option<String>, bool)> = sqlx::query_as(
        "SELECT m.foyer_id, m.id, m.rum, m.signe_at,
                (SELECT concat_ws(' ', p.prenom, p.nom) FROM ent_personne p
                  WHERE p.etablissement_id = m.etablissement_id AND p.user_id = m.payeur_user_id LIMIT 1),
                COALESCE(m.id = c.mandat_id, false)
           FROM ent_fac_sepa_mandat m
           LEFT JOIN ent_fin_compte_payeur c ON c.etablissement_id = m.etablissement_id AND c.foyer_id = m.foyer_id
          WHERE m.etablissement_id = $1 AND m.foyer_id = ANY($2) AND m.statut = 'actif'
          ORDER BY m.signe_at, m.id",
    )
    .bind(etab)
    .bind(foyers)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut r: HashMap<Uuid, Vec<MandatChoixDto>> = HashMap::new();
    for (foyer, id, rum, signe_le, payeur, designe) in rows {
        r.entry(foyer).or_default().push(MandatChoixDto {
            id,
            rum,
            signe_le,
            payeur,
            designe,
        });
    }
    Ok(r)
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
