//! Socle 48 (comptabilité), lot CG3 : **demandes d'achat** (`§11.1`, migration 2968).
//!
//! Une demande naît en brouillon (lignes HT avec taux de TVA, compte d'imputation, devis joints), se soumet, puis suit le circuit :
//! **responsable** (`achats.valider`) puis **direction** (`budget.voter`) quand le montant dépasse le seuil de direction ou le
//! disponible. Personne ne valide sa propre demande (R-CG23), la direction n'est pas le responsable. Contrôles à la soumission : disponible
//! du compte (voté − réalisé − réservé, lecture du budget CG2), doublon probable (même objet, même montant, 30 jours), deux devis au-delà
//! du seuil (dérogation motivée possible). Un dépassement n'est pas interdit, il est **décidé** : motif, auteur, date (R-CG17). Une demande
//! ne se supprime jamais, elle s'annule avec un motif (R-CG19).
//!
//! Hors de ce lot : commandes récurrentes (« lait le lundi »), regroupement de demandes en commande (CG4), carte mobile.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_fournisseurs::{
    categorie_par_code, compteur, jour_paris_db, normaliser_nom, parametres,
};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::comptabilite_achats::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

/// TVA d'une ligne HT au taux `tva_bp` (points de base : 2000 = 20 %), arrondie au centime supérieur à partir de la demie.
pub(crate) fn tva_de(ht: i64, tva_bp: i32) -> i64 {
    (ht * i64::from(tva_bp) + 5_000) / 10_000
}

/// Montant qui engage le budget : TTC quand la TVA n'est pas récupérable (défaut, D-048), HT sinon (R-CG16).
pub(crate) fn base_engagement(tva_regime: &str, ht: i64, tva: i64) -> i64 {
    if tva_regime == "recuperable" {
        ht
    } else {
        ht + tva
    }
}

fn texte(t: &Option<String>, max: usize, msg: &'static str) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max => Err(refus(msg)),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn motif_requis(t: &Option<String>) -> Result<String, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.chars().count() <= 300 => Ok(s.to_string()),
        Some(_) => Err(refus("motif : 300 caractères au plus")),
        None => Err(refus("motif obligatoire")),
    }
}

#[derive(sqlx::FromRow)]
struct LigneDemandeBrute {
    id: Uuid,
    ordre: i16,
    designation: String,
    quantite: i32,
    unite: String,
    prix_unitaire_ht_centimes: i64,
    tva_bp: i32,
    total_ht_centimes: i64,
    total_tva_centimes: i64,
    compte_numero: String,
    categorie_code: Option<String>,
    article_code: Option<String>,
}

#[derive(sqlx::FromRow)]
struct DemandeBrute {
    id: Uuid,
    numero: String,
    objet: String,
    demandeur_user_id: Uuid,
    etat: String,
    fournisseur_id: Option<Uuid>,
    fournisseur_numero: Option<String>,
    fournisseur_suggere: Option<String>,
    date_souhaitee: Option<chrono::NaiveDate>,
    lieu_livraison: Option<String>,
    justification: Option<String>,
    total_ht_centimes: i64,
    total_tva_centimes: i64,
    niveau_requis: Option<String>,
    etape_attendue: Option<String>,
    depassement: bool,
    derogation_devis_motif: Option<String>,
    soumise_le: Option<DateTime<Utc>>,
    valide_1_par_user_id: Option<Uuid>,
    valide_1_le: Option<DateTime<Utc>>,
    valide_2_par_user_id: Option<Uuid>,
    valide_2_le: Option<DateTime<Utc>>,
    motif_decision: Option<String>,
    annulee_motif: Option<String>,
    cree_le: DateTime<Utc>,
    nb_devis: i64,
}

const COLONNES_DEMANDE: &str = "d.id, d.numero, d.objet, d.demandeur_user_id, d.etat, d.fournisseur_id, f.numero AS fournisseur_numero, \
     d.fournisseur_suggere, d.date_souhaitee, d.lieu_livraison, d.justification, d.total_ht_centimes, d.total_tva_centimes, d.niveau_requis, \
     d.etape_attendue, d.depassement, d.derogation_devis_motif, d.soumise_le, d.valide_1_par_user_id, d.valide_1_le, d.valide_2_par_user_id, \
     d.valide_2_le, d.motif_decision, d.annulee_motif, d.cree_le, \
     (SELECT count(*) FROM ent_cg_demande_devis v WHERE v.etablissement_id = d.etablissement_id AND v.demande_id = d.id) AS nb_devis";

const SOURCE_DEMANDE: &str =
    "FROM ent_cg_demande d LEFT JOIN ent_cg_fournisseur f ON f.etablissement_id = d.etablissement_id AND f.id = d.fournisseur_id";

fn vers_demande(r: DemandeBrute) -> DemandeDto {
    DemandeDto {
        id: r.id,
        numero: r.numero,
        objet: r.objet,
        demandeur_user_id: r.demandeur_user_id,
        etat: r.etat,
        fournisseur_id: r.fournisseur_id,
        fournisseur_numero: r.fournisseur_numero,
        fournisseur_suggere: r.fournisseur_suggere,
        date_souhaitee: r.date_souhaitee,
        lieu_livraison: r.lieu_livraison,
        justification: r.justification,
        total_ht_centimes: r.total_ht_centimes,
        total_tva_centimes: r.total_tva_centimes,
        total_ttc_centimes: r.total_ht_centimes + r.total_tva_centimes,
        niveau_requis: r.niveau_requis,
        etape_attendue: r.etape_attendue,
        depassement: r.depassement,
        derogation_devis_motif: r.derogation_devis_motif,
        soumise_le: r.soumise_le,
        valide_1_par_user_id: r.valide_1_par_user_id,
        valide_1_le: r.valide_1_le,
        valide_2_par_user_id: r.valide_2_par_user_id,
        valide_2_le: r.valide_2_le,
        motif_decision: r.motif_decision,
        annulee_motif: r.annulee_motif,
        cree_le: r.cree_le,
        nb_devis: r.nb_devis,
    }
}

async fn demande_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DemandeDto, EntDbError> {
    let r: Option<DemandeBrute> = sqlx::query_as(&format!(
        "SELECT {COLONNES_DEMANDE} {SOURCE_DEMANDE} WHERE d.etablissement_id = $1 AND d.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_demande).ok_or_else(introuvable)
}

async fn lignes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<LigneDemandeDto>, EntDbError> {
    let l: Vec<LigneDemandeBrute> = sqlx::query_as(
        "SELECT l.id, l.ordre, l.designation, l.quantite, l.unite, l.prix_unitaire_ht_centimes, l.tva_bp, l.total_ht_centimes, l.total_tva_centimes, \
                c.numero AS compte_numero, k.code AS categorie_code, a.code AS article_code \
           FROM ent_cg_demande_ligne l JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
           LEFT JOIN ent_cg_categorie_achat k ON k.etablissement_id = l.etablissement_id AND k.id = l.categorie_id \
           LEFT JOIN ent_cg_catalogue_article a ON a.etablissement_id = l.etablissement_id AND a.id = l.article_id \
          WHERE l.etablissement_id = $1 AND l.demande_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| LigneDemandeDto {
            id: r.id,
            ordre: r.ordre,
            designation: r.designation,
            quantite: r.quantite,
            unite: r.unite,
            pu_ht_centimes: r.prix_unitaire_ht_centimes,
            tva_bp: r.tva_bp,
            total_ht_centimes: r.total_ht_centimes,
            total_tva_centimes: r.total_tva_centimes,
            compte_numero: r.compte_numero,
            categorie_code: r.categorie_code,
            article_code: r.article_code,
        })
        .collect())
}

async fn devis_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<DevisDto>, EntDbError> {
    let l: Vec<(Uuid, String, i64, Option<String>, bool, DateTime<Utc>)> = sqlx::query_as(
        "SELECT id, libelle, montant_ttc_centimes, piece_reference, retenu, cree_le FROM ent_cg_demande_devis \
          WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY cree_le, id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| DevisDto {
            id: r.0,
            libelle: r.1,
            montant_ttc_centimes: r.2,
            piece_reference: r.3,
            retenu: r.4,
            cree_le: r.5,
        })
        .collect())
}

async fn validations_de(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<ValidationDemandeDto>, EntDbError> {
    let l: Vec<(String, String, Uuid, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT etape, decision, par_user_id, le, motif FROM ent_cg_demande_validation \
          WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY le, id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| ValidationDemandeDto {
            etape: r.0,
            decision: r.1,
            par_user_id: r.2,
            le: r.3,
            motif: r.4,
        })
        .collect())
}

pub(crate) async fn journaliser_validation(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    etape: &str,
    decision: &str,
    par: Uuid,
    motif: Option<&str>,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_demande_validation (id, etablissement_id, demande_id, etape, decision, par_user_id, le, motif) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(demande)
    .bind(etape)
    .bind(decision)
    .bind(par)
    .bind(le)
    .bind(motif)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Verrou de l'entité pour les calculs de disponible : deux soumissions ou validations simultanées se succèdent, la seconde voit la
/// réservation de la première.
pub(crate) async fn verrou_disponible(
    conn: &mut PgConnection,
    entite: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_disponible:' || $1::TEXT, 0))")
        .bind(entite)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// Montants engagés par les commandes en cours, par compte (engagements non libérés, CG4).
pub(crate) async fn engage_par_compte(
    conn: &mut PgConnection,
    etab: Uuid,
    _entite: Uuid,
) -> Result<BTreeMap<Uuid, i64>, EntDbError> {
    crate::comptabilite_commandes::engage_par_compte(conn, etab).await
}

/// (compte, numéro, libellé, classe, montant de la demande) → disponible après la demande, pour chaque compte.
pub(crate) async fn disponibles(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    jour: chrono::NaiveDate,
    exclure_demande: Option<Uuid>,
    imputations: &BTreeMap<Uuid, i64>,
) -> Result<Vec<DisponibleCompteDto>, EntDbError> {
    let regime: String = sqlx::query_scalar(
        "SELECT tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let budget: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT b.id, b.exercice_id FROM ent_cg_budget b JOIN ent_cg_exercice e ON e.etablissement_id = b.etablissement_id AND e.id = b.exercice_id \
          WHERE b.etablissement_id = $1 AND b.entite_id = $2 AND b.etat = 'vote' AND $3 BETWEEN e.du AND e.au ORDER BY b.version DESC LIMIT 1",
    )
    .bind(etab)
    .bind(entite)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let engage = engage_par_compte(conn, etab, entite).await?;
    let mut out = Vec::new();
    for (compte, montant) in imputations {
        let (numero, libelle, classe): (String, String, i16) =
            sqlx::query_as("SELECT numero, libelle, classe FROM ent_cg_compte WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(compte)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        if classe != 6 {
            out.push(DisponibleCompteDto {
                compte_numero: numero,
                compte_libelle: libelle,
                budgete: false,
                vote_centimes: 0,
                realise_centimes: 0,
                reserve_centimes: 0,
                demande_centimes: *montant,
                disponible_apres_centimes: 0,
            });
            continue;
        }
        let vote: i64 = match budget {
            Some((b, _)) => sqlx::query_scalar(
                "SELECT COALESCE((SELECT montant_centimes FROM ent_cg_budget_ligne WHERE etablissement_id = $1 AND budget_id = $2 AND compte_id = $3), 0)",
            )
            .bind(etab)
            .bind(b)
            .bind(compte)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?,
            None => 0,
        };
        let realise: i64 = match budget {
            Some((_, ex)) => sqlx::query_scalar(
                "SELECT COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l \
                   JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id AND e.etat = 'validee' AND e.exercice_id = $3 \
                  WHERE l.etablissement_id = $1 AND l.compte_id = $2",
            )
            .bind(etab)
            .bind(compte)
            .bind(ex)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?,
            None => 0,
        };
        // Réservé par les autres demandes soumises ou validées (pas encore commandées).
        let reserve_demandes: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(CASE WHEN $4 = 'recuperable' THEN l.total_ht_centimes ELSE l.total_ht_centimes + l.total_tva_centimes END), 0)::BIGINT \
               FROM ent_cg_demande_ligne l JOIN ent_cg_demande d ON d.etablissement_id = l.etablissement_id AND d.id = l.demande_id \
              WHERE l.etablissement_id = $1 AND l.compte_id = $2 AND d.etat IN ('soumise', 'validee') AND ($3::uuid IS NULL OR d.id <> $3)",
        )
        .bind(etab)
        .bind(compte)
        .bind(exclure_demande)
        .bind(&regime)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let reserve = reserve_demandes + engage.get(compte).copied().unwrap_or(0);
        out.push(DisponibleCompteDto {
            compte_numero: numero,
            compte_libelle: libelle,
            budgete: true,
            vote_centimes: vote,
            realise_centimes: realise,
            reserve_centimes: reserve,
            demande_centimes: *montant,
            disponible_apres_centimes: vote - realise - reserve - *montant,
        });
    }
    Ok(out)
}

/// Contrôles d'une demande (lecture seule) : disponible, doublon, devis, niveau de validation.
async fn controles(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    demande: &DemandeDto,
    maintenant: DateTime<Utc>,
) -> Result<ControleDemandeDto, EntDbError> {
    let regime: String = sqlx::query_scalar(
        "SELECT tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lignes: Vec<(Uuid, i64, i64)> = sqlx::query_as(
        "SELECT compte_id, total_ht_centimes, total_tva_centimes FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2",
    )
    .bind(etab)
    .bind(demande.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut imputations: BTreeMap<Uuid, i64> = BTreeMap::new();
    for (c, ht, tva) in lignes {
        *imputations.entry(c).or_insert(0) += base_engagement(&regime, ht, tva);
    }
    let jour = jour_paris_db(conn, maintenant).await?;
    let disponibles = disponibles(conn, etab, entite, jour, Some(demande.id), &imputations).await?;
    let depassement = disponibles
        .iter()
        .any(|d| d.budgete && d.disponible_apres_centimes < 0);
    let p = parametres(conn, etab, entite).await?;
    let ttc = demande.total_ttc_centimes;
    let doublon: Option<String> = sqlx::query_scalar(
        "SELECT d.numero FROM ent_cg_demande d WHERE d.etablissement_id = $1 AND d.entite_id = $2 AND d.id <> $3 \
            AND d.etat NOT IN ('annulee', 'refusee') AND d.objet_normalise = $4 AND d.total_ht_centimes = $5 AND d.cree_le >= $6 - interval '30 days' \
          ORDER BY d.cree_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(entite)
    .bind(demande.id)
    .bind(normaliser_nom(&demande.objet))
    .bind(demande.total_ht_centimes)
    .bind(maintenant)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let devis_fournis: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_demande_devis WHERE etablissement_id = $1 AND demande_id = $2",
    )
    .bind(etab)
    .bind(demande.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let niveau = if depassement || ttc > p.seuil_direction_centimes {
        "direction"
    } else {
        "responsable"
    };
    Ok(ControleDemandeDto {
        disponibles,
        depassement,
        doublon_probable: doublon,
        devis_requis: ttc > p.seuil_devis_centimes,
        devis_fournis,
        seuil_devis_centimes: p.seuil_devis_centimes,
        seuil_direction_centimes: p.seuil_direction_centimes,
        niveau_requis: niveau.to_string(),
    })
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<DemandeDetailDto, EntDbError> {
    let demande = demande_dto(conn, etab, id).await?;
    let lignes = lignes_de(conn, etab, id).await?;
    let devis = devis_de(conn, etab, id).await?;
    let validations = validations_de(conn, etab, id).await?;
    let controles = controles(conn, etab, entite, &demande, maintenant).await?;
    Ok(DemandeDetailDto {
        demande,
        lignes,
        devis,
        validations,
        controles,
    })
}

/// Lignes résolues d'une saisie : compte d'imputation, montants.
pub(crate) struct LigneResolue {
    pub(crate) designation: String,
    pub(crate) quantite: i32,
    pub(crate) unite: String,
    pub(crate) pu: i64,
    pub(crate) tva_bp: i32,
    pub(crate) ht: i64,
    pub(crate) tva: i64,
    pub(crate) compte: Uuid,
    pub(crate) categorie: Option<Uuid>,
    pub(crate) article: Option<Uuid>,
}

pub(crate) async fn resoudre_lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    lignes: &[LigneDemandeBody],
) -> Result<Vec<LigneResolue>, EntDbError> {
    if lignes.len() > 100 {
        return Err(refus("100 lignes au plus par demande"));
    }
    let mut out = Vec::with_capacity(lignes.len());
    for l in lignes {
        if !(1..=1_000_000).contains(&l.quantite) {
            return Err(refus("quantité : de 1 à 1 000 000"));
        }
        let article: Option<(Uuid, String, String, i64, i32, Option<Uuid>)> = match l.article_code.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            None => None,
            Some(code) => Some(
                sqlx::query_as(
                    "SELECT id, designation, unite, prix_unitaire_ht_centimes, tva_bp, categorie_id FROM ent_cg_catalogue_article \
                      WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3 AND actif",
                )
                .bind(etab)
                .bind(entite)
                .bind(code)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
                .ok_or_else(|| refus("article du catalogue inconnu ou désactivé"))?,
            ),
        };
        let designation = match l
            .designation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(s) => s.to_string(),
            None => article
                .as_ref()
                .map(|a| a.1.clone())
                .ok_or_else(|| refus("désignation obligatoire"))?,
        };
        if designation.chars().count() > 200 {
            return Err(refus("désignation : 200 caractères au plus"));
        }
        let unite = l
            .unite
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or_else(|| article.as_ref().map(|a| a.2.clone()))
            .unwrap_or_else(|| "u".into());
        if unite.chars().count() > 20 {
            return Err(refus("unité : 20 caractères au plus"));
        }
        let pu = l
            .pu_ht_centimes
            .or_else(|| article.as_ref().map(|a| a.3))
            .ok_or_else(|| refus("prix unitaire HT obligatoire"))?;
        if !(0..=100_000_000_000).contains(&pu) {
            return Err(refus("prix unitaire : de 0 à 1 milliard d'euros"));
        }
        let tva_bp = l
            .tva_bp
            .or_else(|| article.as_ref().map(|a| a.4))
            .unwrap_or(2000);
        if !(0..=3000).contains(&tva_bp) {
            return Err(refus("taux de TVA : de 0 à 30 %"));
        }
        let categorie = match l
            .categorie_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(code) => Some(categorie_par_code(conn, etab, entite, code).await?),
            None => article.as_ref().and_then(|a| a.5),
        };
        let compte: Uuid = match l.compte_numero.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(n) => sqlx::query_scalar(
                "SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif AND classe IN (2, 6)",
            )
            .bind(etab)
            .bind(entite)
            .bind(n)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
            .ok_or_else(|| refus("compte d'imputation inconnu, inactif ou ni charge (6) ni immobilisation (2)"))?,
            None => {
                let cat = categorie.ok_or_else(|| refus("compte d'imputation ou catégorie obligatoire"))?;
                sqlx::query_scalar("SELECT compte_id FROM ent_cg_categorie_achat WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(cat)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?
            }
        };
        let ht = i64::from(l.quantite) * pu;
        if ht > 100_000_000_000 {
            return Err(refus("montant de ligne : 1 milliard d'euros au plus"));
        }
        out.push(LigneResolue {
            designation,
            quantite: l.quantite,
            unite,
            pu,
            tva_bp,
            ht,
            tva: tva_de(ht, tva_bp),
            compte,
            categorie,
            article: article.map(|a| a.0),
        });
    }
    Ok(out)
}

pub(crate) async fn ecrire_lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    lignes: &[LigneResolue],
) -> Result<(i64, i64), EntDbError> {
    sqlx::query("DELETE FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2")
        .bind(etab)
        .bind(demande)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let (mut ht, mut tva) = (0i64, 0i64);
    for (i, l) in lignes.iter().enumerate() {
        sqlx::query(
            "INSERT INTO ent_cg_demande_ligne (id, etablissement_id, demande_id, ordre, designation, quantite, unite, prix_unitaire_ht_centimes, tva_bp, \
                total_ht_centimes, total_tva_centimes, compte_id, categorie_id, article_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(demande)
        .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
        .bind(&l.designation)
        .bind(l.quantite)
        .bind(&l.unite)
        .bind(l.pu)
        .bind(l.tva_bp)
        .bind(l.ht)
        .bind(l.tva)
        .bind(l.compte)
        .bind(l.categorie)
        .bind(l.article)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        ht += l.ht;
        tva += l.tva;
    }
    if ht > 100_000_000_000 {
        return Err(refus("total de la demande : 1 milliard d'euros au plus"));
    }
    sqlx::query("UPDATE ent_cg_demande SET total_ht_centimes = $3, total_tva_centimes = $4 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(demande)
        .bind(ht)
        .bind(tva)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok((ht, tva))
}

pub(crate) async fn fournisseur_actif(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(), EntDbError> {
    let etat: Option<String> = sqlx::query_scalar(
        "SELECT etat FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match etat.as_deref() {
        None => Err(refus("fournisseur inconnu")),
        Some("actif") => Ok(()),
        Some(_) => Err(conflit(
            "fournisseur bloqué, archivé ou fusionné : aucune nouvelle demande",
        )),
    }
}

impl PgEnt {
    async fn demande_a_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    // ───────────────────────── Catalogue ─────────────────────────

    /// Articles du catalogue (lecture : demander, valider ou commander).
    pub async fn cg_catalogue_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ArticleCatalogueDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::AchatsCommander,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l = articles(&mut tx, etab, entite, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Crée un article (`achats.commander`).
    pub async fn cg_creer_article_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerArticleBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ArticleCatalogueDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsCommander)
            .await?;
        let code = b.code.trim();
        if code.len() < 2
            || code.len() > 30
            || !code
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_' || c == '-')
        {
            return Err(refus("code : 2 à 30 majuscules, chiffres, _ ou -"));
        }
        let designation = b.designation.trim();
        if designation.is_empty() || designation.chars().count() > 200 {
            return Err(refus("désignation : 1 à 200 caractères"));
        }
        let unite = b
            .unite
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("u");
        if unite.chars().count() > 20 {
            return Err(refus("unité : 20 caractères au plus"));
        }
        if !(0..=100_000_000_000).contains(&b.prix_unitaire_ht_centimes) {
            return Err(refus("prix unitaire : de 0 à 1 milliard d'euros"));
        }
        let tva_bp = b.tva_bp.unwrap_or(2000);
        if !(0..=3000).contains(&tva_bp) {
            return Err(refus("taux de TVA : de 0 à 30 %"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let categorie = match b
            .categorie_code
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(c) => Some(categorie_par_code(&mut tx, etab, entite, c).await?),
            None => None,
        };
        if let Some(f) = b.fournisseur_id {
            fournisseur_actif(&mut tx, etab, f).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_catalogue_article (id, etablissement_id, entite_id, code, designation, unite, prix_unitaire_ht_centimes, tva_bp, \
                categorie_id, fournisseur_id, cree_par_user_id, cree_le, maj_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $12)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(code)
        .bind(designation)
        .bind(unite)
        .bind(b.prix_unitaire_ht_centimes)
        .bind(tva_bp)
        .bind(categorie)
        .bind(b.fournisseur_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce code d'article existe déjà"),
            _ => db(e),
        })?;
        geste(
            &mut tx,
            etab,
            actor,
            "article_catalogue_cree",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let a = articles(&mut tx, etab, entite, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Modifie un article (`achats.commander`) : désignation, prix, TVA, activité. Les demandes déjà saisies gardent leur prix.
    pub async fn cg_modifier_article_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierArticleBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ArticleCatalogueDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsCommander)
            .await?;
        if b.designation
            .as_deref()
            .is_some_and(|s| s.trim().is_empty() || s.trim().chars().count() > 200)
            || b.prix_unitaire_ht_centimes
                .is_some_and(|p| !(0..=100_000_000_000).contains(&p))
            || b.tva_bp.is_some_and(|t| !(0..=3000).contains(&t))
        {
            return Err(refus("désignation, prix ou taux de TVA invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_cg_catalogue_article SET designation = COALESCE($3, designation), prix_unitaire_ht_centimes = COALESCE($4, prix_unitaire_ht_centimes), \
                tva_bp = COALESCE($5, tva_bp), actif = COALESCE($6, actif), maj_le = $7 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.designation.as_deref().map(str::trim))
        .bind(b.prix_unitaire_ht_centimes)
        .bind(b.tva_bp)
        .bind(b.actif)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        geste(
            &mut tx,
            etab,
            actor,
            "article_catalogue_modifie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let a = articles(&mut tx, etab, entite, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    // ───────────────────────── Demandes ─────────────────────────

    /// Crée une demande en brouillon (`achats.demander`).
    pub async fn cg_creer_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let objet = b.objet.trim();
        if objet.is_empty() || objet.chars().count() > 200 {
            return Err(refus("objet : 1 à 200 caractères"));
        }
        let suggere = texte(
            &b.fournisseur_suggere,
            160,
            "fournisseur suggéré : 160 caractères au plus",
        )?;
        let lieu = texte(
            &b.lieu_livraison,
            120,
            "lieu de livraison : 120 caractères au plus",
        )?;
        let justification = texte(
            &b.justification,
            500,
            "justification : 500 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(f) = b.fournisseur_id {
            fournisseur_actif(&mut tx, etab, f).await?;
        }
        let lignes = resoudre_lignes(&mut tx, etab, entite, &b.lignes).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let annee = jour.format("%Y").to_string();
        let n = compteur(&mut tx, etab, entite, &format!("demande:{annee}")).await?;
        let numero = format!("DA-{annee}-{n:05}");
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_demande (id, etablissement_id, entite_id, numero, objet, objet_normalise, demandeur_user_id, fournisseur_id, \
                fournisseur_suggere, date_souhaitee, lieu_livraison, justification, cree_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(objet)
        .bind(normaliser_nom(objet))
        .bind(actor)
        .bind(b.fournisseur_id)
        .bind(suggere)
        .bind(b.date_souhaitee)
        .bind(lieu)
        .bind(justification)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ecrire_lignes(&mut tx, etab, id, &lignes).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Modifie une demande en brouillon ou « à compléter » (son demandeur seulement).
    pub async fn cg_modifier_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit(
                "demande soumise : elle ne se modifie plus (brouillon ou à compléter seulement)",
            ));
        }
        if let Some(o) = b.objet.as_deref() {
            let o = o.trim();
            if o.is_empty() || o.chars().count() > 200 {
                return Err(refus("objet : 1 à 200 caractères"));
            }
            sqlx::query("UPDATE ent_cg_demande SET objet = $3, objet_normalise = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(o)
                .bind(normaliser_nom(o))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if let Some(f) = b.fournisseur_id {
            fournisseur_actif(&mut tx, etab, f).await?;
            sqlx::query("UPDATE ent_cg_demande SET fournisseur_id = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(f)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let suggere = texte(
            &b.fournisseur_suggere,
            160,
            "fournisseur suggéré : 160 caractères au plus",
        )?;
        let lieu = texte(
            &b.lieu_livraison,
            120,
            "lieu de livraison : 120 caractères au plus",
        )?;
        let justification = texte(
            &b.justification,
            500,
            "justification : 500 caractères au plus",
        )?;
        sqlx::query(
            "UPDATE ent_cg_demande SET fournisseur_suggere = COALESCE($3, fournisseur_suggere), lieu_livraison = COALESCE($4, lieu_livraison), \
                justification = COALESCE($5, justification), date_souhaitee = COALESCE($6, date_souhaitee), maj_le = $7 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(suggere)
        .bind(lieu)
        .bind(justification)
        .bind(b.date_souhaitee)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(l) = &b.lignes {
            if crate::comptabilite_partage::est_partagee(&mut tx, etab, id).await? {
                return Err(conflit("demande partagée : ajouter ou retirer les lignes une à une, pour garder leurs auteurs"));
            }
            let lignes = resoudre_lignes(&mut tx, etab, entite, l).await?;
            ecrire_lignes(&mut tx, etab, id, &lignes).await?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "demande_modifiee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Joint un devis à une demande en brouillon ou « à compléter » (son demandeur).
    pub async fn cg_ajouter_devis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AjouterDevisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(refus("libellé du devis : 1 à 160 caractères"));
        }
        if b.montant_ttc_centimes <= 0 || b.montant_ttc_centimes > 100_000_000_000 {
            return Err(refus(
                "montant du devis : de 1 centime à 1 milliard d'euros",
            ));
        }
        let piece = texte(
            &b.piece_reference,
            160,
            "référence de la pièce : 160 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande soumise : les devis ne changent plus"));
        }
        let nb: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_demande_devis WHERE etablissement_id = $1 AND demande_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if nb >= 10 {
            return Err(conflit("10 devis au plus par demande"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_demande_devis (id, etablissement_id, demande_id, libelle, montant_ttc_centimes, piece_reference, retenu, \
                cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(libelle)
        .bind(b.montant_ttc_centimes)
        .bind(piece)
        .bind(b.retenu)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Retire un devis d'une demande en brouillon ou « à compléter » (son demandeur).
    pub async fn cg_retirer_devis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        devis: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande soumise : les devis ne changent plus"));
        }
        let n = sqlx::query("DELETE FROM ent_cg_demande_devis WHERE etablissement_id = $1 AND demande_id = $2 AND id = $3")
            .bind(etab)
            .bind(id)
            .bind(devis)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Soumet la demande (`achats.demander`, son demandeur) : contrôles, niveau de validation, réservation du disponible.
    pub async fn cg_soumettre_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &SoumettreDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let derogation = texte(
            &b.derogation_devis_motif,
            300,
            "motif de dérogation : 300 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if demandeur != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("demande déjà soumise"));
        }
        let dto = demande_dto(&mut tx, etab, id).await?;
        let nb_lignes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if nb_lignes == 0 {
            return Err(refus("une demande a au moins une ligne"));
        }
        if let Some(f) = dto.fournisseur_id {
            fournisseur_actif(&mut tx, etab, f).await?;
        }
        crate::comptabilite_enveloppes::controler_demande(&mut tx, etab, id).await?;
        let c = controles(&mut tx, etab, entite, &dto, maintenant).await?;
        if c.devis_requis && c.devis_fournis < 2 && derogation.is_none() {
            return Err(conflit(
                "au-delà du seuil, deux devis sont demandés (ou un motif de dérogation)",
            ));
        }
        sqlx::query(
            "UPDATE ent_cg_demande SET etat = 'soumise', niveau_requis = $3, etape_attendue = 'responsable', depassement = $4, derogation_devis_motif = $5, \
                soumise_le = $6, motif_decision = NULL, valide_1_par_user_id = NULL, valide_1_le = NULL, valide_2_par_user_id = NULL, valide_2_le = NULL, maj_le = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&c.niveau_requis)
        .bind(c.depassement)
        .bind(if c.devis_requis && c.devis_fournis < 2 { derogation } else { None })
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_validation(
            &mut tx,
            etab,
            id,
            "soumission",
            "soumise",
            actor,
            None,
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_soumise",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Valide l'étape attendue : responsable (`achats.valider`) puis, si le niveau l'exige, direction (`budget.voter`). Jamais par le
    /// demandeur ni deux fois par la même personne ; un dépassement du disponible se valide avec un motif (R-CG17).
    pub async fn cg_valider_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::AchatsValider, Action::BudgetVoter],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let l: Option<(Uuid, String, Option<String>, Option<String>, bool, Option<Uuid>)> = sqlx::query_as(
            "SELECT demandeur_user_id, etat, etape_attendue, niveau_requis, depassement, valide_1_par_user_id FROM ent_cg_demande \
              WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (demandeur, etat, etape, niveau, depassement, valide_1) = l.ok_or_else(introuvable)?;
        // Le droit dépend de l'étape ; on le vérifie après avoir lu l'étape, avant toute écriture.
        if etat != "soumise" {
            return Err(conflit("seule une demande soumise se valide"));
        }
        let etape = etape.unwrap_or_else(|| "responsable".into());
        let droit = if etape == "direction" {
            Action::BudgetVoter
        } else {
            Action::AchatsValider
        };
        if !self.demande_a_droit(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        if crate::individu::meme_individu(&mut tx, etab, demandeur, actor).await? {
            return Err(conflit("personne ne valide sa propre demande (R-CG23)"));
        }
        if crate::comptabilite_partage::a_contribue(&mut tx, etab, id, actor).await? {
            return Err(conflit("vous avez contribué à cette demande partagée : une autre personne la valide (R-CG23)"));
        }
        if etape == "direction"
            && crate::individu::meme_individu_opt(&mut tx, etab, valide_1, actor).await?
        {
            return Err(conflit(
                "la direction est une autre personne que le responsable (R-CG23)",
            ));
        }
        let motif = if etape == "direction" && depassement {
            Some(motif_requis(&b.motif)?)
        } else {
            texte(&b.motif, 300, "motif : 300 caractères au plus")?
        };
        if etape == "responsable" {
            let fin = niveau.as_deref() != Some("direction");
            sqlx::query(
                "UPDATE ent_cg_demande SET valide_1_par_user_id = $3, valide_1_le = $4, etat = CASE WHEN $5 THEN 'validee' ELSE etat END, \
                    etape_attendue = CASE WHEN $5 THEN NULL ELSE 'direction' END, maj_le = $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else {
            sqlx::query(
                "UPDATE ent_cg_demande SET valide_2_par_user_id = $3, valide_2_le = $4, etat = 'validee', etape_attendue = NULL, \
                    motif_decision = COALESCE($5, motif_decision), maj_le = $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser_validation(
            &mut tx,
            etab,
            id,
            &etape,
            "valide",
            actor,
            motif.as_deref(),
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_validee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Refuse (motif obligatoire) ou renvoie « à compléter » une demande soumise, par le détenteur du droit de l'étape.
    pub async fn cg_decider_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        renvoyer: bool,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::AchatsValider, Action::BudgetVoter],
        )
        .await?;
        let motif = motif_requis(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let l: Option<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT demandeur_user_id, etat, etape_attendue FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (demandeur, etat, etape) = l.ok_or_else(introuvable)?;
        if etat != "soumise" {
            return Err(conflit("seule une demande soumise se refuse ou se renvoie"));
        }
        let etape = etape.unwrap_or_else(|| "responsable".into());
        let droit = if etape == "direction" {
            Action::BudgetVoter
        } else {
            Action::AchatsValider
        };
        if !self.demande_a_droit(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        if crate::individu::meme_individu(&mut tx, etab, demandeur, actor).await? {
            return Err(conflit("personne ne décide de sa propre demande (R-CG23)"));
        }
        if crate::comptabilite_partage::a_contribue(&mut tx, etab, id, actor).await? {
            return Err(conflit("vous avez contribué à cette demande partagée : une autre personne en décide (R-CG23)"));
        }
        let (nouvel_etat, decision, geste_nom) = if renvoyer {
            ("a_completer", "a_completer", "demande_a_completer")
        } else {
            ("refusee", "refuse", "demande_refusee")
        };
        sqlx::query("UPDATE ent_cg_demande SET etat = $3, motif_decision = $4, etape_attendue = NULL, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(nouvel_etat)
            .bind(&motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_validation(
            &mut tx,
            etab,
            id,
            &etape,
            decision,
            actor,
            Some(&motif),
            maintenant,
        )
        .await?;
        geste(&mut tx, etab, actor, geste_nom, Some(id), None, maintenant).await?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule une demande (motif obligatoire) : son demandeur tant qu'elle n'est pas commandée, ou un valideur. Libère sa réservation.
    pub async fn cg_annuler_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DemandeDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::AchatsDemander, Action::AchatsValider],
        )
        .await?;
        let motif = motif_requis(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let (demandeur, etat) = demande_verrouillee(&mut tx, etab, entite, id).await?;
        if !matches!(
            etat.as_str(),
            "brouillon" | "a_completer" | "soumise" | "validee"
        ) {
            return Err(conflit("cette demande ne s'annule plus"));
        }
        let propre = demandeur == actor
            && self
                .demande_a_droit(etab, actor, role, Action::AchatsDemander)
                .await?;
        if !propre
            && !self
                .demande_a_droit(etab, actor, role, Action::AchatsValider)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query("UPDATE ent_cg_demande SET etat = 'annulee', annulee_motif = $3, etape_attendue = NULL, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_validation(
            &mut tx,
            etab,
            id,
            "annulation",
            "annulee",
            actor,
            Some(&motif),
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_annulee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Demandes : les siennes (défaut), celles à valider par soi, ou toutes (droit de valider ou de commander).
    pub async fn cg_demandes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreDemandes,
    ) -> Result<Vec<DemandeDto>, EntDbError> {
        let portee = f.portee.as_deref().unwrap_or("mes");
        if f.etat.as_deref().is_some_and(|e| {
            ![
                "brouillon",
                "soumise",
                "a_completer",
                "validee",
                "refusee",
                "commandee",
                "close",
                "annulee",
            ]
            .contains(&e)
        }) {
            return Err(refus("état inconnu"));
        }
        let peut_valider = self
            .demande_a_droit(etab, actor, role, Action::AchatsValider)
            .await?;
        let peut_direction = self
            .demande_a_droit(etab, actor, role, Action::BudgetVoter)
            .await?;
        let peut_commander = self
            .demande_a_droit(etab, actor, role, Action::AchatsCommander)
            .await?;
        let peut_demander = self
            .demande_a_droit(etab, actor, role, Action::AchatsDemander)
            .await?;
        match portee {
            "mes" if !peut_demander => return Err(EntDbError::Forbidden),
            "a_valider" if !peut_valider && !peut_direction => return Err(EntDbError::Forbidden),
            "toutes" if !peut_valider && !peut_commander && !peut_direction => {
                return Err(EntDbError::Forbidden)
            }
            "mes" | "a_valider" | "toutes" => {}
            _ => return Err(refus("portée inconnue : mes, a_valider ou toutes")),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COLONNES_DEMANDE} {SOURCE_DEMANDE} WHERE d.etablissement_id = $1 AND ($5::text IS NULL OR d.etat = $5) AND ( \
                ($6 = 'mes' AND (d.demandeur_user_id = $2 OR EXISTS (SELECT 1 FROM ent_cg_demande_contributeur k \
                    WHERE k.etablissement_id = d.etablissement_id AND k.demande_id = d.id AND k.user_id = $2 AND k.retire_le IS NULL))) \
                OR ($6 = 'a_valider' AND d.etat = 'soumise' AND d.demandeur_user_id <> $2 AND ((d.etape_attendue = 'responsable' AND $3) \
                    OR (d.etape_attendue = 'direction' AND $4 AND d.valide_1_par_user_id IS DISTINCT FROM $2))) \
                OR $6 = 'toutes') \
             ORDER BY d.cree_le DESC, d.numero DESC LIMIT 500"
        );
        let l: Vec<DemandeBrute> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(actor)
            .bind(peut_valider)
            .bind(peut_direction)
            .bind(&f.etat)
            .bind(portee)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vers_demande).collect())
    }

    /// Détail d'une demande avec ses contrôles : son demandeur, ou le détenteur d'un droit de valider ou de commander.
    pub async fn cg_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DemandeDetailDto, EntDbError> {
        let gere = self
            .demande_a_droit(etab, actor, role, Action::AchatsValider)
            .await?
            || self
                .demande_a_droit(etab, actor, role, Action::AchatsCommander)
                .await?
            || self
                .demande_a_droit(etab, actor, role, Action::BudgetVoter)
                .await?;
        if !gere
            && !self
                .demande_a_droit(etab, actor, role, Action::AchatsDemander)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (demandeur, _) = demande_verrouillee_lecture(&mut tx, etab, entite, id).await?;
        if demandeur != actor
            && !gere
            && !crate::comptabilite_partage::est_contributeur(&mut tx, etab, id, actor).await?
        {
            return Err(EntDbError::Forbidden);
        }
        let d = detail(&mut tx, etab, entite, id, Utc::now()).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

pub(crate) async fn demande_verrouillee(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    let l: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT demandeur_user_id, etat FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .bind(entite)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.ok_or_else(introuvable)
}

async fn demande_verrouillee_lecture(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    let l: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT demandeur_user_id, etat FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3",
    )
    .bind(etab)
    .bind(id)
    .bind(entite)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.ok_or_else(introuvable)
}

async fn articles(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<ArticleCatalogueDto>, EntDbError> {
    let l: Vec<(Uuid, String, String, String, i64, i32, Option<String>, Option<Uuid>, Option<String>, bool)> = sqlx::query_as(
        "SELECT a.id, a.code, a.designation, a.unite, a.prix_unitaire_ht_centimes, a.tva_bp, k.code, a.fournisseur_id, f.numero, a.actif \
           FROM ent_cg_catalogue_article a \
           LEFT JOIN ent_cg_categorie_achat k ON k.etablissement_id = a.etablissement_id AND k.id = a.categorie_id \
           LEFT JOIN ent_cg_fournisseur f ON f.etablissement_id = a.etablissement_id AND f.id = a.fournisseur_id \
          WHERE a.etablissement_id = $1 AND a.entite_id = $2 AND ($3::uuid IS NULL OR a.id = $3) ORDER BY a.code",
    )
    .bind(etab)
    .bind(entite)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| ArticleCatalogueDto {
            id: r.0,
            code: r.1,
            designation: r.2,
            unite: r.3,
            prix_unitaire_ht_centimes: r.4,
            tva_bp: r.5,
            categorie_code: r.6,
            fournisseur_id: r.7,
            fournisseur_numero: r.8,
            actif: r.9,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tva_arrondie_a_la_demie() {
        assert_eq!(tva_de(10_000, 2000), 2_000);
        assert_eq!(tva_de(1_234, 2000), 247); // 246,8
        assert_eq!(tva_de(125, 550), 7); // 6,875
        assert_eq!(tva_de(10, 2000), 2);
        assert_eq!(tva_de(0, 2000), 0);
    }

    #[test]
    fn engagement_en_ttc_sauf_tva_recuperable() {
        assert_eq!(base_engagement("non_recuperable", 10_000, 2_000), 12_000);
        assert_eq!(base_engagement("prorata", 10_000, 2_000), 12_000);
        assert_eq!(base_engagement("recuperable", 10_000, 2_000), 10_000);
    }
}
