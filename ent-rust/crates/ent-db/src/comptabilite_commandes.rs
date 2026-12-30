//! Socle 48 (comptabilité), lots CG4a et CG4b : **commandes**, **engagements budgétaires**, **contrats** et **réceptions**
//! (`§11.2`, `§11.3`, migrations 2969 et 2970).
//!
//! Une commande réunit des demandes validées d'un même fournisseur (ou, en urgence, naît sans demande avec un motif visible du
//! responsable), reçoit un numéro `CMD-AAAA-NNNNN` sans trou et **engage** le budget par compte (TTC quand la TVA n'est pas
//! récupérable, R-CG16). Un dépassement du disponible est une décision tracée, pas une interdiction (R-CG17). L'engagement se
//! consomme à la facture, s'ajuste en cas d'écart de prix (alerte au-delà de la tolérance) et se libère à l'annulation ou au solde.
//! Les contrats portent un échéancier ; chaque échéance se commande. Les réceptions (totales ou partielles, service fait) sont des
//! constats en ajout seul, avec écarts et alerte de surlivraison. Les droits n'ont aucun rôle par défaut (D-017).

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::{
    base_engagement, disponibles, fournisseur_actif, introuvable, journaliser_validation,
    resoudre_lignes, verrou_disponible, LigneResolue,
};
use crate::comptabilite_fournisseurs::{compteur, jour_paris_db, parametres};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite_achats::*;
use sqlx::PgConnection;
use std::collections::BTreeMap;
use uuid::Uuid;

fn texte(t: &Option<String>, max: usize, msg: &'static str) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max => Err(refus(msg)),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn motif_obligatoire(t: &Option<String>) -> Result<String, EntDbError> {
    texte(t, 300, "motif : 300 caractères au plus")?.ok_or_else(|| refus("motif obligatoire"))
}

// ───────────────────────── Lecture ─────────────────────────

#[derive(sqlx::FromRow)]
struct CommandeBrute {
    id: Uuid,
    numero: String,
    fournisseur_id: Uuid,
    fournisseur_numero: String,
    fournisseur_nom: String,
    objet: String,
    etat: String,
    motif_sans_demande: Option<String>,
    contrat_id: Option<Uuid>,
    date_livraison_prevue: Option<NaiveDate>,
    lieu_livraison: Option<String>,
    total_ht_centimes: i64,
    total_tva_centimes: i64,
    depassement: bool,
    envoyee_le: Option<DateTime<Utc>>,
    annulee_motif: Option<String>,
    close_motif: Option<String>,
    passee_par_user_id: Uuid,
    cree_le: DateTime<Utc>,
}

const COLONNES_COMMANDE: &str = "c.id, c.numero, c.fournisseur_id, f.numero AS fournisseur_numero, f.raison_sociale AS fournisseur_nom, c.objet, c.etat, \
     c.motif_sans_demande, c.contrat_id, c.date_livraison_prevue, c.lieu_livraison, c.total_ht_centimes, c.total_tva_centimes, c.depassement, \
     c.envoyee_le, c.annulee_motif, c.close_motif, c.passee_par_user_id, c.cree_le";

const SOURCE_COMMANDE: &str =
    "FROM ent_cg_commande c JOIN ent_cg_fournisseur f ON f.etablissement_id = c.etablissement_id AND f.id = c.fournisseur_id";

fn vers_commande(r: CommandeBrute) -> CommandeDto {
    CommandeDto {
        id: r.id,
        numero: r.numero,
        fournisseur_id: r.fournisseur_id,
        fournisseur_numero: r.fournisseur_numero,
        fournisseur_nom: r.fournisseur_nom,
        objet: r.objet,
        etat: r.etat,
        motif_sans_demande: r.motif_sans_demande,
        contrat_id: r.contrat_id,
        date_livraison_prevue: r.date_livraison_prevue,
        lieu_livraison: r.lieu_livraison,
        total_ht_centimes: r.total_ht_centimes,
        total_tva_centimes: r.total_tva_centimes,
        total_ttc_centimes: r.total_ht_centimes + r.total_tva_centimes,
        depassement: r.depassement,
        envoyee_le: r.envoyee_le,
        annulee_motif: r.annulee_motif,
        close_motif: r.close_motif,
        passee_par_user_id: r.passee_par_user_id,
        cree_le: r.cree_le,
    }
}

async fn commande_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CommandeDto, EntDbError> {
    let r: Option<CommandeBrute> = sqlx::query_as(&format!(
        "SELECT {COLONNES_COMMANDE} {SOURCE_COMMANDE} WHERE c.etablissement_id = $1 AND c.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(vers_commande).ok_or_else(introuvable)
}

#[derive(sqlx::FromRow)]
struct LigneBrute {
    id: Uuid,
    ordre: i32,
    designation: String,
    quantite: i32,
    unite: String,
    prix_unitaire_ht_centimes: i64,
    tva_bp: i32,
    total_ht_centimes: i64,
    total_tva_centimes: i64,
    compte_numero: String,
    quantite_conforme: i32,
    quantite_ecart: i32,
}

async fn lignes_commande(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<LigneCommandeDto>, EntDbError> {
    let l: Vec<LigneBrute> = sqlx::query_as(
        "SELECT l.id, l.ordre::INT AS ordre, l.designation, l.quantite, l.unite, l.prix_unitaire_ht_centimes, l.tva_bp, l.total_ht_centimes, \
                l.total_tva_centimes, k.numero AS compte_numero, l.quantite_conforme, l.quantite_ecart \
           FROM ent_cg_commande_ligne l JOIN ent_cg_compte k ON k.etablissement_id = l.etablissement_id AND k.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND l.commande_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| LigneCommandeDto {
            id: r.id,
            ordre: r.ordre,
            designation: r.designation,
            quantite: r.quantite,
            unite: r.unite,
            prix_unitaire_ht_centimes: r.prix_unitaire_ht_centimes,
            tva_bp: r.tva_bp,
            total_ht_centimes: r.total_ht_centimes,
            total_tva_centimes: r.total_tva_centimes,
            compte_numero: r.compte_numero,
            quantite_conforme: r.quantite_conforme,
            quantite_ecart: r.quantite_ecart,
            reste_a_recevoir: (r.quantite - r.quantite_conforme).max(0),
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct EngagementBrut {
    compte_numero: String,
    montant_initial_centimes: i64,
    montant_courant_centimes: i64,
    libere_le: Option<DateTime<Utc>>,
    libere_motif: Option<String>,
}

fn vers_engagement(r: EngagementBrut) -> EngagementDto {
    EngagementDto {
        compte_numero: r.compte_numero,
        montant_initial_centimes: r.montant_initial_centimes,
        montant_courant_centimes: r.montant_courant_centimes,
        libere_le: r.libere_le,
        libere_motif: r.libere_motif,
    }
}

async fn engagements_de(
    conn: &mut PgConnection,
    etab: Uuid,
    commande: Uuid,
) -> Result<Vec<EngagementDto>, EntDbError> {
    let l: Vec<EngagementBrut> = sqlx::query_as(
        "SELECT k.numero AS compte_numero, e.montant_initial_centimes, e.montant_courant_centimes, e.libere_le, e.libere_motif \
           FROM ent_cg_engagement e JOIN ent_cg_compte k ON k.etablissement_id = e.etablissement_id AND k.id = e.compte_id \
          WHERE e.etablissement_id = $1 AND e.commande_id = $2 ORDER BY k.numero",
    )
    .bind(etab)
    .bind(commande)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(vers_engagement).collect())
}

#[derive(sqlx::FromRow)]
struct ReceptionBrute {
    id: Uuid,
    numero: String,
    commande_id: Uuid,
    nature: String,
    date_reception: NaiveDate,
    bon_livraison_reference: Option<String>,
    commentaire: Option<String>,
    recu_par_user_id: Uuid,
    cree_le: DateTime<Utc>,
}

async fn receptions_de(
    conn: &mut PgConnection,
    etab: Uuid,
    commande: Uuid,
) -> Result<Vec<ReceptionDto>, EntDbError> {
    let l: Vec<ReceptionBrute> = sqlx::query_as(
        "SELECT id, numero, commande_id, nature, date_reception, bon_livraison_reference, commentaire, recu_par_user_id, cree_le \
           FROM ent_cg_reception WHERE etablissement_id = $1 AND commande_id = $2 ORDER BY cree_le, numero",
    )
    .bind(etab)
    .bind(commande)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(l.len());
    for r in l {
        out.push(reception_dto(conn, etab, r).await?);
    }
    Ok(out)
}

async fn reception_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    r: ReceptionBrute,
) -> Result<ReceptionDto, EntDbError> {
    let lignes: Vec<(Uuid, String, i32, i32, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT rl.commande_ligne_id, cl.designation, rl.quantite_conforme, rl.quantite_ecart, rl.ecart_nature, rl.commentaire, rl.alerte \
           FROM ent_cg_reception_ligne rl JOIN ent_cg_commande_ligne cl ON cl.etablissement_id = rl.etablissement_id AND cl.id = rl.commande_ligne_id \
          WHERE rl.etablissement_id = $1 AND rl.reception_id = $2 ORDER BY cl.ordre",
    )
    .bind(etab)
    .bind(r.id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(ReceptionDto {
        id: r.id,
        numero: r.numero,
        commande_id: r.commande_id,
        nature: r.nature,
        date_reception: r.date_reception,
        bon_livraison_reference: r.bon_livraison_reference,
        commentaire: r.commentaire,
        recu_par_user_id: r.recu_par_user_id,
        cree_le: r.cree_le,
        lignes: lignes
            .into_iter()
            .map(
                |(
                    commande_ligne_id,
                    designation,
                    quantite_conforme,
                    quantite_ecart,
                    ecart_nature,
                    commentaire,
                    alerte,
                )| ReceptionLigneDto {
                    commande_ligne_id,
                    designation,
                    quantite_conforme,
                    quantite_ecart,
                    ecart_nature,
                    commentaire,
                    alerte,
                },
            )
            .collect(),
    })
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CommandeDetailDto, EntDbError> {
    let commande = commande_dto(conn, etab, id).await?;
    let lignes = lignes_commande(conn, etab, id).await?;
    let demandes: Vec<String> = sqlx::query_scalar(
        "SELECT d.numero FROM ent_cg_commande_demande cd JOIN ent_cg_demande d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.demande_id \
          WHERE cd.etablissement_id = $1 AND cd.commande_id = $2 ORDER BY d.numero",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let engagements = engagements_de(conn, etab, id).await?;
    let receptions = receptions_de(conn, etab, id).await?;
    Ok(CommandeDetailDto {
        commande,
        lignes,
        demandes,
        engagements,
        receptions,
    })
}

/// Montants engagés par les commandes en cours, par compte (engagements non libérés).
pub(crate) async fn engage_par_compte(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<BTreeMap<Uuid, i64>, EntDbError> {
    let l: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT compte_id, sum(montant_courant_centimes)::BIGINT FROM ent_cg_engagement WHERE etablissement_id = $1 AND libere_le IS NULL GROUP BY compte_id",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

// ───────────────────────── Engagements (services internes, repris par CG6) ─────────────────────────

/// Seuil d'alerte d'un écart d'engagement : le plus grand de la tolérance en centimes et de la tolérance en points de base du courant.
async fn ecart_en_alerte(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    courant: i64,
    delta: i64,
) -> Result<bool, EntDbError> {
    let p = parametres(conn, etab, entite).await?;
    let tolere = p
        .tolerance_ecart_centimes
        .max(courant * i64::from(p.tolerance_ecart_pct_bp) / 10_000);
    Ok(delta.abs() > tolere)
}

async fn mouvement(
    conn: &mut PgConnection,
    etab: Uuid,
    engagement: Uuid,
    nature: &str,
    delta: i64,
    motif: Option<&str>,
    alerte: bool,
    par: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_engagement_mouvement (id, etablissement_id, engagement_id, nature, delta_centimes, motif, alerte, par_user_id, le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(engagement)
    .bind(nature)
    .bind(delta)
    .bind(motif)
    .bind(alerte)
    .bind(par)
    .bind(le)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Ajuste l'engagement d'une commande sur un compte (écart de prix à la facture, correction) ; rend vrai quand l'écart dépasse la tolérance.
pub(crate) async fn engagement_ajuster(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    commande: Uuid,
    compte: Uuid,
    nouveau: i64,
    motif: &str,
    par: Uuid,
    le: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    if nouveau < 0 {
        return Err(refus("montant d'engagement négatif"));
    }
    let l: Option<(Uuid, i64, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, montant_courant_centimes, libere_le FROM ent_cg_engagement WHERE etablissement_id = $1 AND commande_id = $2 AND compte_id = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(commande)
    .bind(compte)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (id, courant, libere) =
        l.ok_or_else(|| conflit("aucun engagement de cette commande sur ce compte"))?;
    if libere.is_some() {
        return Err(conflit("engagement déjà libéré"));
    }
    let delta = nouveau - courant;
    let alerte = ecart_en_alerte(conn, etab, entite, courant, delta).await?;
    sqlx::query("UPDATE ent_cg_engagement SET montant_courant_centimes = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(nouveau)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    mouvement(
        conn,
        etab,
        id,
        "ajustement",
        delta,
        Some(motif),
        alerte,
        par,
        le,
    )
    .await?;
    Ok(alerte)
}

/// Consomme l'engagement à la facture (jamais en dessous de zéro) ; rend le montant effectivement consommé.
pub(crate) async fn engagement_consommer(
    conn: &mut PgConnection,
    etab: Uuid,
    commande: Uuid,
    compte: Uuid,
    montant: i64,
    par: Uuid,
    le: DateTime<Utc>,
) -> Result<i64, EntDbError> {
    let l: Option<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, montant_courant_centimes FROM ent_cg_engagement WHERE etablissement_id = $1 AND commande_id = $2 AND compte_id = $3 \
            AND libere_le IS NULL FOR UPDATE",
    )
    .bind(etab)
    .bind(commande)
    .bind(compte)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((id, courant)) = l else { return Ok(0) };
    let pris = montant.clamp(0, courant);
    sqlx::query("UPDATE ent_cg_engagement SET montant_courant_centimes = montant_courant_centimes - $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(pris)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    mouvement(
        conn,
        etab,
        id,
        "consommation",
        -pris,
        Some("facture"),
        false,
        par,
        le,
    )
    .await?;
    Ok(pris)
}

/// Libère tous les engagements restants d'une commande (`facture`, `annulation` ou `solde`).
pub(crate) async fn engagements_liberer(
    conn: &mut PgConnection,
    etab: Uuid,
    commande: Uuid,
    motif: &str,
    par: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let l: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, montant_courant_centimes FROM ent_cg_engagement WHERE etablissement_id = $1 AND commande_id = $2 AND libere_le IS NULL FOR UPDATE",
    )
    .bind(etab)
    .bind(commande)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, courant) in l {
        sqlx::query("UPDATE ent_cg_engagement SET libere_le = $3, libere_motif = $4, maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(le)
            .bind(motif)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        mouvement(
            conn,
            etab,
            id,
            "liberation",
            -courant,
            Some(motif),
            false,
            par,
            le,
        )
        .await?;
    }
    Ok(())
}

// ───────────────────────── Création ─────────────────────────

struct LigneACommander {
    res: LigneResolue,
    demande_ligne: Option<Uuid>,
}

struct NouvelleCommande {
    fournisseur: Uuid,
    objet: String,
    motif_sans_demande: Option<String>,
    contrat: Option<Uuid>,
    echeance: Option<Uuid>,
    livraison: Option<NaiveDate>,
    lieu: Option<String>,
    lignes: Vec<LigneACommander>,
    demandes: Vec<Uuid>,
}

/// Insère la commande, ses lignes, ses engagements et fait passer ses demandes à « commandée ». Rend l'identifiant de la commande.
async fn inserer_commande(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    actor: Uuid,
    le: DateTime<Utc>,
    n: NouvelleCommande,
) -> Result<Uuid, EntDbError> {
    let regime: String = sqlx::query_scalar(
        "SELECT tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let jour = jour_paris_db(conn, le).await?;
    let (mut ht, mut tva) = (0i64, 0i64);
    let mut imputations: BTreeMap<Uuid, i64> = BTreeMap::new();
    for l in &n.lignes {
        ht += l.res.ht;
        tva += l.res.tva;
        *imputations.entry(l.res.compte).or_insert(0) +=
            base_engagement(&regime, l.res.ht, l.res.tva);
    }
    if ht > 100_000_000_000 {
        return Err(refus("total de la commande : 1 milliard d'euros au plus"));
    }
    // Les demandes passent à « commandée » d'abord : leur réservation disparaît, l'engagement la remplace.
    let id = Uuid::new_v4();
    for d in &n.demandes {
        sqlx::query("UPDATE ent_cg_demande SET etat = 'commandee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(d)
            .bind(le)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    let dispo = disponibles(conn, etab, entite, jour, None, &imputations).await?;
    let depassement = dispo
        .iter()
        .any(|d| d.budgete && d.disponible_apres_centimes < 0);
    let annee = jour.year();
    let numero_n = compteur(conn, etab, entite, &format!("commande:{annee}")).await?;
    let numero = format!("CMD-{annee}-{numero_n:05}");
    sqlx::query(
        "INSERT INTO ent_cg_commande (id, etablissement_id, entite_id, numero, fournisseur_id, objet, motif_sans_demande, contrat_id, echeance_id, \
            date_livraison_prevue, lieu_livraison, total_ht_centimes, total_tva_centimes, depassement, passee_par_user_id, cree_le, maj_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $16)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(&numero)
    .bind(n.fournisseur)
    .bind(&n.objet)
    .bind(&n.motif_sans_demande)
    .bind(n.contrat)
    .bind(n.echeance)
    .bind(n.livraison)
    .bind(&n.lieu)
    .bind(ht)
    .bind(tva)
    .bind(depassement)
    .bind(actor)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (i, l) in n.lignes.iter().enumerate() {
        sqlx::query(
            "INSERT INTO ent_cg_commande_ligne (id, etablissement_id, commande_id, ordre, designation, quantite, unite, prix_unitaire_ht_centimes, tva_bp, \
                total_ht_centimes, total_tva_centimes, compte_id, categorie_id, demande_ligne_id) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
        .bind(&l.res.designation)
        .bind(l.res.quantite)
        .bind(&l.res.unite)
        .bind(l.res.pu)
        .bind(l.res.tva_bp)
        .bind(l.res.ht)
        .bind(l.res.tva)
        .bind(l.res.compte)
        .bind(l.res.categorie)
        .bind(l.demande_ligne)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    for d in &n.demandes {
        sqlx::query("INSERT INTO ent_cg_commande_demande (etablissement_id, commande_id, demande_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(id)
            .bind(d)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        journaliser_validation(
            conn,
            etab,
            *d,
            "commande",
            "commandee",
            actor,
            Some(&numero),
            le,
        )
        .await?;
        geste(conn, etab, actor, "demande_commandee", Some(*d), None, le).await?;
    }
    for (compte, montant) in imputations {
        let eid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_engagement (id, etablissement_id, commande_id, compte_id, montant_initial_centimes, montant_courant_centimes, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $5, $6)",
        )
        .bind(eid)
        .bind(etab)
        .bind(id)
        .bind(compte)
        .bind(montant)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        mouvement(
            conn,
            etab,
            eid,
            "creation",
            montant,
            None,
            depassement,
            actor,
            le,
        )
        .await?;
    }
    geste(conn, etab, actor, "commande_creee", Some(id), None, le).await?;
    Ok(id)
}

#[derive(sqlx::FromRow)]
struct DemandeACommander {
    etat: String,
    fournisseur_id: Option<Uuid>,
    objet: String,
}

impl PgEnt {
    async fn commande_a_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    /// Vrai pour le détenteur d'un droit d'achats (commander, valider, réceptionner, voter le budget).
    async fn gere_les_commandes(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        for a in [
            Action::AchatsCommander,
            Action::AchatsValider,
            Action::AchatsReceptionner,
            Action::BudgetVoter,
        ] {
            if self.commande_a_droit(etab, actor, role, a).await? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Un demandeur voit les commandes qui réunissent ses demandes ; le détenteur d'un droit d'achats voit toutes.
    async fn exiger_lecture_commande(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        commande: Uuid,
    ) -> Result<(), EntDbError> {
        if self.gere_les_commandes(etab, actor, role).await? {
            return Ok(());
        }
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_commande_demande cd JOIN ent_cg_demande d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.demande_id \
              WHERE cd.etablissement_id = $1 AND cd.commande_id = $2 AND d.demandeur_user_id = $3)",
        )
        .bind(etab)
        .bind(commande)
        .bind(actor)
        .fetch_one(conn)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Crée une commande : de demandes validées d'un même fournisseur, ou d'urgence sans demande (motif obligatoire ; au-delà du seuil
    /// de direction, la direction seule commande sans demande).
    pub async fn cg_creer_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCommandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let lieu = texte(
            &b.lieu_livraison,
            120,
            "lieu de livraison : 120 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let mut demandes = b.demande_ids.clone();
        demandes.sort();
        demandes.dedup();
        let (fournisseur, objet, motif, lignes) = if demandes.is_empty() {
            if b.lignes.is_empty() {
                return Err(refus("une commande a au moins une ligne"));
            }
            let motif = motif_obligatoire(&b.motif_sans_demande)?;
            let fournisseur = b
                .fournisseur_id
                .ok_or_else(|| refus("fournisseur obligatoire"))?;
            let objet = texte(&b.objet, 200, "objet : 200 caractères au plus")?
                .ok_or_else(|| refus("objet obligatoire"))?;
            let res = resoudre_lignes(&mut tx, etab, entite, &b.lignes).await?;
            let ttc: i64 = res.iter().map(|l| l.ht + l.tva).sum();
            let p = parametres(&mut tx, etab, entite).await?;
            if ttc > p.seuil_direction_centimes
                && !self
                    .commande_a_droit(etab, actor, role, Action::BudgetVoter)
                    .await?
            {
                return Err(EntDbError::Forbidden);
            }
            (
                fournisseur,
                objet,
                Some(motif),
                res.into_iter()
                    .map(|res| LigneACommander {
                        res,
                        demande_ligne: None,
                    })
                    .collect::<Vec<_>>(),
            )
        } else {
            if !b.lignes.is_empty() || b.motif_sans_demande.is_some() {
                return Err(refus(
                    "les lignes et le motif d'urgence ne vont qu'aux commandes sans demande",
                ));
            }
            if demandes.len() > 50 {
                return Err(refus("50 demandes au plus par commande"));
            }
            let mut trouvees: Vec<DemandeACommander> = Vec::new();
            for d in &demandes {
                let r: Option<DemandeACommander> = sqlx::query_as(
                    "SELECT etat, fournisseur_id, objet FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
                )
                .bind(etab)
                .bind(d)
                .bind(entite)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let r = r.ok_or_else(introuvable)?;
                if r.etat != "validee" {
                    return Err(conflit("seules des demandes validées se commandent"));
                }
                trouvees.push(r);
            }
            let mut fournisseurs: Vec<Uuid> =
                trouvees.iter().filter_map(|d| d.fournisseur_id).collect();
            fournisseurs.sort();
            fournisseurs.dedup();
            if fournisseurs.len() > 1 {
                return Err(conflit(
                    "demandes de fournisseurs différents : une commande par fournisseur",
                ));
            }
            let fournisseur = match (fournisseurs.first().copied(), b.fournisseur_id) {
                (Some(f), Some(g)) if f != g => {
                    return Err(conflit("le fournisseur donné n'est pas celui des demandes"))
                }
                (Some(f), _) => f,
                (None, Some(g)) => g,
                (None, None) => {
                    return Err(refus(
                        "fournisseur obligatoire : aucune demande n'en désigne",
                    ))
                }
            };
            let objet = match texte(&b.objet, 200, "objet : 200 caractères au plus")? {
                Some(o) => o,
                None => {
                    let o = trouvees
                        .iter()
                        .map(|d| d.objet.as_str())
                        .collect::<Vec<_>>()
                        .join(" ; ");
                    o.chars().take(200).collect()
                }
            };
            let mut lignes = Vec::new();
            for d in &demandes {
                let l: Vec<(Uuid, String, i32, String, i64, i32, i64, i64, Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
                    "SELECT id, designation, quantite, unite, prix_unitaire_ht_centimes, tva_bp, total_ht_centimes, total_tva_centimes, compte_id, categorie_id, article_id \
                       FROM ent_cg_demande_ligne WHERE etablissement_id = $1 AND demande_id = $2 ORDER BY ordre",
                )
                .bind(etab)
                .bind(d)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                for (
                    id,
                    designation,
                    quantite,
                    unite,
                    pu,
                    tva_bp,
                    ht,
                    tva,
                    compte,
                    categorie,
                    article,
                ) in l
                {
                    lignes.push(LigneACommander {
                        res: LigneResolue {
                            designation,
                            quantite,
                            unite,
                            pu,
                            tva_bp,
                            ht,
                            tva,
                            compte,
                            categorie,
                            article,
                        },
                        demande_ligne: Some(id),
                    });
                }
            }
            if lignes.len() > 300 {
                return Err(refus("300 lignes au plus par commande"));
            }
            (fournisseur, objet, None, lignes)
        };
        fournisseur_actif(&mut tx, etab, fournisseur).await?;
        let id = inserer_commande(
            &mut tx,
            etab,
            entite,
            actor,
            maintenant,
            NouvelleCommande {
                fournisseur,
                objet,
                motif_sans_demande: motif,
                contrat: None,
                echeance: None,
                livraison: b.date_livraison_prevue,
                lieu,
                lignes,
                demandes,
            },
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Liste des commandes : toutes pour le détenteur d'un droit d'achats, celles de ses demandes pour un demandeur.
    pub async fn cg_commandes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreCommandes,
    ) -> Result<Vec<CommandeDto>, EntDbError> {
        if f.etat
            .as_deref()
            .is_some_and(|e| !["emise", "partielle", "recue", "close", "annulee"].contains(&e))
        {
            return Err(refus("état inconnu"));
        }
        let gere = self.gere_les_commandes(etab, actor, role).await?;
        if !gere
            && !self
                .commande_a_droit(etab, actor, role, Action::AchatsDemander)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COLONNES_COMMANDE} {SOURCE_COMMANDE} WHERE c.etablissement_id = $1 AND ($4::text IS NULL OR c.etat = $4) \
                AND ($5::uuid IS NULL OR c.fournisseur_id = $5) \
                AND ($3 OR EXISTS (SELECT 1 FROM ent_cg_commande_demande cd JOIN ent_cg_demande d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.demande_id \
                     WHERE cd.etablissement_id = c.etablissement_id AND cd.commande_id = c.id AND d.demandeur_user_id = $2)) \
              ORDER BY c.cree_le DESC, c.numero DESC LIMIT 500"
        );
        let l: Vec<CommandeBrute> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(actor)
            .bind(gere)
            .bind(&f.etat)
            .bind(f.fournisseur_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vers_commande).collect())
    }

    pub async fn cg_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CommandeDetailDto, EntDbError> {
        if !self.gere_les_commandes(etab, actor, role).await?
            && !self
                .commande_a_droit(etab, actor, role, Action::AchatsDemander)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let _ = commande_dto(&mut tx, etab, id).await?;
        self.exiger_lecture_commande(&mut tx, etab, actor, role, id)
            .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Note l'envoi de la commande au fournisseur (l'envoi par courriel avec aperçu est un lot ultérieur) : date et auteur, une seule fois.
    pub async fn cg_envoyer_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, envoyee): (String, Option<DateTime<Utc>>) =
            sqlx::query_as("SELECT etat, envoyee_le FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        if etat != "emise" {
            return Err(conflit("seule une commande émise s'envoie"));
        }
        if envoyee.is_some() {
            return Err(conflit("commande déjà envoyée"));
        }
        sqlx::query("UPDATE ent_cg_commande SET envoyee_le = $3, envoyee_par_user_id = $4, maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "commande_envoyee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule une commande émise sans réception : libère l'engagement, remet ses demandes à « validée » et son échéance à « prévue ».
    pub async fn cg_annuler_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let motif = motif_obligatoire(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let (etat, numero): (String, String) = sqlx::query_as("SELECT etat, numero FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if etat != "emise" {
            return Err(conflit(
                "seule une commande émise, sans réception, s'annule (sinon : la solder)",
            ));
        }
        let receptions: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_reception WHERE etablissement_id = $1 AND commande_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if receptions > 0 {
            return Err(conflit(
                "commande déjà réceptionnée : la solder plutôt que l'annuler",
            ));
        }
        sqlx::query("UPDATE ent_cg_commande SET etat = 'annulee', annulee_motif = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        engagements_liberer(&mut tx, etab, id, "annulation", actor, maintenant).await?;
        let demandes: Vec<Uuid> = sqlx::query_scalar("SELECT demande_id FROM ent_cg_commande_demande WHERE etablissement_id = $1 AND commande_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        for d in demandes {
            sqlx::query("UPDATE ent_cg_demande SET etat = 'validee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'commandee'")
                .bind(etab)
                .bind(d)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser_validation(
                &mut tx,
                etab,
                d,
                "annulation",
                "annulee",
                actor,
                Some(
                    &format!("{numero} annulée : {motif}")
                        .chars()
                        .take(300)
                        .collect::<String>(),
                ),
                maintenant,
            )
            .await?;
        }
        sqlx::query("UPDATE ent_cg_contrat_echeance SET etat = 'prevue', commande_id = NULL WHERE etablissement_id = $1 AND commande_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "commande_annulee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Solde une commande (reliquat abandonné, ou tout reçu et facturé) : libère l'engagement restant, ferme ses demandes.
    pub async fn cg_solder_commande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let motif = motif_obligatoire(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        solder(&mut tx, etab, entite, actor, id, &motif, maintenant).await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Ajuste à la main l'engagement d'une commande sur un compte (écart de prix constaté, correction) ; motif obligatoire, alerte au-delà de la tolérance.
    pub async fn cg_ajuster_engagement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AjusterEngagementBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AjustementEngagementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let motif = motif_obligatoire(&Some(b.motif.clone()))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let etat: String = sqlx::query_scalar("SELECT etat FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if etat == "close" || etat == "annulee" {
            return Err(conflit("commande fermée : plus d'ajustement"));
        }
        let compte: Uuid = sqlx::query_scalar("SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3")
            .bind(etab)
            .bind(entite)
            .bind(b.compte_numero.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| refus("compte inconnu"))?;
        let alerte = engagement_ajuster(
            &mut tx,
            etab,
            entite,
            id,
            compte,
            b.montant_centimes,
            &motif,
            actor,
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "engagement_ajuste",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let e = engagements_de(&mut tx, etab, id)
            .await?
            .into_iter()
            .find(|e| e.compte_numero == b.compte_numero.trim())
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(AjustementEngagementDto {
            engagement: e,
            alerte,
        })
    }

    // ───────────────────────── Contrats ─────────────────────────

    pub async fn cg_creer_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerContratBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ContratDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let objet = texte(
            &Some(b.objet.clone()),
            200,
            "objet : 200 caractères au plus",
        )?
        .ok_or_else(|| refus("objet obligatoire"))?;
        let pas = match b.periodicite.as_str() {
            "mensuelle" => 1u32,
            "trimestrielle" => 3,
            "semestrielle" => 6,
            "annuelle" => 12,
            _ => {
                return Err(refus(
                    "périodicité : mensuelle, trimestrielle, semestrielle ou annuelle",
                ))
            }
        };
        if !(1..=100_000_000_000).contains(&b.montant_echeance_ht_centimes) {
            return Err(refus("montant d'échéance : de 0,01 € à 1 milliard d'euros"));
        }
        let tva_bp = b.tva_bp.unwrap_or(2000);
        if !(0..=3000).contains(&tva_bp) {
            return Err(refus("taux de TVA : de 0 à 30 %"));
        }
        let preavis = b.preavis_jours.unwrap_or(0);
        if !(0..=730).contains(&preavis) {
            return Err(refus("préavis : de 0 à 730 jours"));
        }
        if b.date_fin < b.date_debut || (b.date_fin - b.date_debut).num_days() > 3660 {
            return Err(refus(
                "période du contrat : fin après début, dix ans au plus",
            ));
        }
        let mut dates = Vec::new();
        let mut k = 0u32;
        while let Some(d) = b.date_debut.checked_add_months(Months::new(k * pas)) {
            if d > b.date_fin {
                break;
            }
            dates.push(d);
            k += 1;
            if dates.len() > 400 {
                return Err(refus("400 échéances au plus"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        fournisseur_actif(&mut tx, etab, b.fournisseur_id).await?;
        let compte: Uuid = sqlx::query_scalar("SELECT id FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif AND classe = 6")
            .bind(etab)
            .bind(entite)
            .bind(b.compte_numero.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| refus("compte de charge (classe 6) inconnu ou inactif"))?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let annee = jour.year();
        let n = compteur(&mut tx, etab, entite, &format!("contrat:{annee}")).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_contrat (id, etablissement_id, entite_id, numero, fournisseur_id, objet, compte_id, tva_bp, periodicite, montant_echeance_ht_centimes, \
                date_debut, date_fin, reconduction_tacite, preavis_jours, cree_par_user_id, cree_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $16)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(format!("CT-{annee}-{n:05}"))
        .bind(b.fournisseur_id)
        .bind(&objet)
        .bind(compte)
        .bind(tva_bp)
        .bind(&b.periodicite)
        .bind(b.montant_echeance_ht_centimes)
        .bind(b.date_debut)
        .bind(b.date_fin)
        .bind(b.reconduction_tacite)
        .bind(preavis)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, d) in dates.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_cg_contrat_echeance (id, etablissement_id, contrat_id, rang, date_echeance, montant_ht_centimes) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(i32::try_from(i + 1).unwrap_or(i32::MAX))
            .bind(d)
            .bind(b.montant_echeance_ht_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "contrat_cree",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = contrat_detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn cg_contrats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ContratDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsCommander,
                Action::AchatsValider,
                Action::BudgetVoter,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<ContratBrut> = sqlx::query_as(&format!("SELECT {COLONNES_CONTRAT} {SOURCE_CONTRAT} WHERE c.etablissement_id = $1 ORDER BY c.date_fin, c.numero"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vers_contrat).collect())
    }

    pub async fn cg_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ContratDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsCommander,
                Action::AchatsValider,
                Action::BudgetVoter,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = contrat_detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Résilie un contrat (motif obligatoire) : ses échéances prévues sont annulées ; celles déjà commandées suivent leur commande.
    pub async fn cg_resilier_contrat_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionDemandeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ContratDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let motif = motif_obligatoire(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_contrat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "actif" {
            return Err(conflit("contrat déjà résilié"));
        }
        sqlx::query("UPDATE ent_cg_contrat SET etat = 'resilie', resilie_le = $3, resilie_motif = $4, maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_cg_contrat_echeance SET etat = 'annulee' WHERE etablissement_id = $1 AND contrat_id = $2 AND etat = 'prevue'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "contrat_resilie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = contrat_detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Contrats à reconduction tacite dont la date limite de résiliation tombe dans les `jours` jours (alerte avant la date limite).
    pub async fn cg_contrats_a_echoir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jours: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ContratDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsCommander,
                Action::AchatsValider,
                Action::BudgetVoter,
            ],
        )
        .await?;
        if !(1..=730).contains(&jours) {
            return Err(refus("horizon : de 1 à 730 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let l: Vec<ContratBrut> = sqlx::query_as(&format!(
            "SELECT {COLONNES_CONTRAT} {SOURCE_CONTRAT} WHERE c.etablissement_id = $1 AND c.etat = 'actif' AND c.reconduction_tacite \
                AND (c.date_fin - c.preavis_jours) BETWEEN $2::DATE AND $2::DATE + $3::INT ORDER BY (c.date_fin - c.preavis_jours), c.numero"
        ))
        .bind(etab)
        .bind(jour)
        .bind(i32::try_from(jours).unwrap_or(730))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(vers_contrat).collect())
    }

    /// Commande une échéance de contrat : une commande d'une ligne rattachée au contrat, qui engage l'échéance.
    pub async fn cg_commander_echeance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        echeance: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_disponible(&mut tx, entite).await?;
        let c: ContratBrut = sqlx::query_as(&format!("SELECT {COLONNES_CONTRAT} {SOURCE_CONTRAT} WHERE c.etablissement_id = $1 AND c.id = $2 FOR UPDATE OF c"))
            .bind(etab)
            .bind(contrat)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if c.etat != "actif" {
            return Err(conflit("contrat résilié"));
        }
        let e: Option<(i32, NaiveDate, i64, String)> = sqlx::query_as(
            "SELECT rang, date_echeance, montant_ht_centimes, etat FROM ent_cg_contrat_echeance WHERE etablissement_id = $1 AND contrat_id = $2 AND id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(contrat)
        .bind(echeance)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (rang, date, montant, etat) = e.ok_or_else(introuvable)?;
        if etat != "prevue" {
            return Err(conflit("échéance déjà commandée ou annulée"));
        }
        fournisseur_actif(&mut tx, etab, c.fournisseur_id).await?;
        let compte: Uuid = sqlx::query_scalar(
            "SELECT compte_id FROM ent_cg_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let tva = crate::comptabilite_demandes::tva_de(montant, c.tva_bp);
        let designation: String = format!("{} — échéance {rang} du {date}", c.objet)
            .chars()
            .take(200)
            .collect();
        let res = LigneResolue {
            designation,
            quantite: 1,
            unite: "u".into(),
            pu: montant,
            tva_bp: c.tva_bp,
            ht: montant,
            tva,
            compte,
            categorie: None,
            article: None,
        };
        let id = inserer_commande(
            &mut tx,
            etab,
            entite,
            actor,
            maintenant,
            NouvelleCommande {
                fournisseur: c.fournisseur_id,
                objet: c.objet.chars().take(200).collect(),
                motif_sans_demande: Some(format!("Échéance {rang} du contrat {}", c.numero)),
                contrat: Some(contrat),
                echeance: Some(echeance),
                livraison: Some(date),
                lieu: None,
                lignes: vec![LigneACommander {
                    res,
                    demande_ligne: None,
                }],
                demandes: vec![],
            },
        )
        .await?;
        sqlx::query("UPDATE ent_cg_contrat_echeance SET etat = 'commandee', commande_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(echeance)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "contrat_echeance_commandee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ───────────────────────── Réceptions ─────────────────────────

    /// Enregistre une réception totale ou partielle (ou un service fait). Droit `achats.receptionner`, ou demandeur de l'une des demandes
    /// de la commande (les siennes seulement). Une quantité reçue au-delà de la commande lève une alerte de surlivraison.
    pub async fn cg_enregistrer_reception_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        commande: Uuid,
        b: &EnregistrerReceptionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ReceptionResultatDto, EntDbError> {
        let nature = b.nature.as_deref().unwrap_or("livraison");
        if nature != "livraison" && nature != "service_fait" {
            return Err(refus("nature : livraison ou service_fait"));
        }
        let bl = texte(
            &b.bon_livraison_reference,
            160,
            "référence du bon de livraison : 160 caractères au plus",
        )?;
        let commentaire = texte(&b.commentaire, 500, "commentaire : 500 caractères au plus")?;
        if b.lignes.len() > 300 {
            return Err(refus("300 lignes au plus"));
        }
        let droit = self
            .commande_a_droit(etab, actor, role, Action::AchatsReceptionner)
            .await?;
        if !droit
            && !self
                .commande_a_droit(etab, actor, role, Action::AchatsDemander)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let etat: String = sqlx::query_scalar("SELECT etat FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
            .bind(etab)
            .bind(commande)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if !droit {
            let sienne: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_cg_commande_demande cd JOIN ent_cg_demande d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.demande_id \
                  WHERE cd.etablissement_id = $1 AND cd.commande_id = $2 AND d.demandeur_user_id = $3)",
            )
            .bind(etab)
            .bind(commande)
            .bind(actor)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !sienne {
                return Err(EntDbError::Forbidden);
            }
        }
        if etat != "emise" && etat != "partielle" {
            return Err(conflit(
                "seule une commande émise ou partiellement reçue se réceptionne",
            ));
        }
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        if b.date_reception > jour {
            return Err(refus("la date de réception n'est pas dans le futur"));
        }
        let existantes = lignes_commande(&mut tx, etab, commande).await?;
        // Lignes à enregistrer : (ligne, conforme, écart, nature, commentaire).
        let mut a_ecrire: Vec<(LigneCommandeDto, i32, i32, Option<String>, Option<String>)> =
            Vec::new();
        if b.lignes.is_empty() {
            if nature != "service_fait" {
                return Err(refus("une livraison a au moins une ligne"));
            }
            for l in existantes.iter().filter(|l| l.reste_a_recevoir > 0) {
                a_ecrire.push((l.clone(), l.reste_a_recevoir, 0, None, None));
            }
            if a_ecrire.is_empty() {
                return Err(conflit("rien à constater : tout est déjà reçu"));
            }
        } else {
            let mut vues: Vec<Uuid> = Vec::new();
            for r in &b.lignes {
                if vues.contains(&r.commande_ligne_id) {
                    return Err(refus(
                        "une ligne de commande ne figure qu'une fois par réception",
                    ));
                }
                vues.push(r.commande_ligne_id);
                let l = existantes
                    .iter()
                    .find(|l| l.id == r.commande_ligne_id)
                    .ok_or_else(|| refus("ligne étrangère à la commande"))?;
                if r.quantite_conforme < 0
                    || r.quantite_ecart < 0
                    || r.quantite_conforme.max(r.quantite_ecart) > 1_000_000
                {
                    return Err(refus("quantités : de 0 à 1 000 000"));
                }
                if r.quantite_conforme + r.quantite_ecart == 0 {
                    return Err(refus("une ligne reçue porte une quantité"));
                }
                let nat = match (r.quantite_ecart, r.ecart_nature.as_deref()) {
                    (0, None) => None,
                    (0, Some(_)) => return Err(refus("nature d'écart sans quantité d'écart")),
                    (_, Some(n @ ("manquant" | "abime" | "non_conforme"))) => Some(n.to_string()),
                    (_, _) => {
                        return Err(refus(
                            "écart : nature obligatoire (manquant, abime ou non_conforme)",
                        ))
                    }
                };
                a_ecrire.push((
                    l.clone(),
                    r.quantite_conforme,
                    r.quantite_ecart,
                    nat,
                    texte(
                        &r.commentaire,
                        300,
                        "commentaire de ligne : 300 caractères au plus",
                    )?,
                ));
            }
        }
        let annee = jour.year();
        let n = compteur(&mut tx, etab, entite, &format!("reception:{annee}")).await?;
        let numero = format!("REC-{annee}-{n:05}");
        let rid = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_reception (id, etablissement_id, entite_id, commande_id, numero, nature, date_reception, bon_livraison_reference, commentaire, \
                recu_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(rid)
        .bind(etab)
        .bind(entite)
        .bind(commande)
        .bind(&numero)
        .bind(nature)
        .bind(b.date_reception)
        .bind(&bl)
        .bind(&commentaire)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut alertes = Vec::new();
        for (l, conforme, ecart, nat, com) in &a_ecrire {
            let cumul = l.quantite_conforme + conforme;
            let alerte = if cumul > l.quantite {
                Some("surlivraison")
            } else {
                None
            };
            if alerte.is_some() {
                alertes.push(format!(
                    "surlivraison ligne {} : {cumul} reçus pour {} commandés",
                    l.ordre, l.quantite
                ));
            }
            if *ecart > 0 {
                alertes.push(format!(
                    "écart ligne {} : {ecart} ({})",
                    l.ordre,
                    nat.as_deref().unwrap_or("")
                ));
            }
            sqlx::query(
                "INSERT INTO ent_cg_reception_ligne (id, etablissement_id, reception_id, commande_ligne_id, quantite_conforme, quantite_ecart, ecart_nature, commentaire, alerte) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(rid)
            .bind(l.id)
            .bind(conforme)
            .bind(ecart)
            .bind(nat)
            .bind(com)
            .bind(alerte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_cg_commande_ligne SET quantite_conforme = quantite_conforme + $3, quantite_ecart = quantite_ecart + $4 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(l.id)
            .bind(conforme)
            .bind(ecart)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let toutes_recues: bool = sqlx::query_scalar(
            "SELECT bool_and(quantite_conforme >= quantite) FROM ent_cg_commande_ligne WHERE etablissement_id = $1 AND commande_id = $2",
        )
        .bind(etab)
        .bind(commande)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let nouvel_etat = if toutes_recues { "recue" } else { "partielle" };
        if nouvel_etat != etat {
            sqlx::query("UPDATE ent_cg_commande SET etat = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(commande)
                .bind(nouvel_etat)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "reception_enregistree",
            Some(rid),
            None,
            maintenant,
        )
        .await?;
        let brute: ReceptionBrute = sqlx::query_as(
            "SELECT id, numero, commande_id, nature, date_reception, bon_livraison_reference, commentaire, recu_par_user_id, cree_le FROM ent_cg_reception \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(rid)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let reception = reception_dto(&mut tx, etab, brute).await?;
        crate::comptabilite_receptions::colis_controles(&mut tx, etab, commande, maintenant)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(ReceptionResultatDto {
            reception,
            commande_etat: nouvel_etat.into(),
            alertes,
        })
    }

    /// Reliquats : lignes de commandes émises ou partiellement reçues dont une quantité reste à recevoir ; une relance est proposée
    /// quand la livraison prévue est dépassée.
    pub async fn cg_reliquats_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ReliquatDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::AchatsCommander, Action::AchatsReceptionner],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let l: Vec<(Uuid, String, String, String, i32, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT c.id, c.numero, f.numero, l.designation, l.quantite - l.quantite_conforme, c.date_livraison_prevue \
               FROM ent_cg_commande_ligne l JOIN ent_cg_commande c ON c.etablissement_id = l.etablissement_id AND c.id = l.commande_id \
               JOIN ent_cg_fournisseur f ON f.etablissement_id = c.etablissement_id AND f.id = c.fournisseur_id \
              WHERE l.etablissement_id = $1 AND c.etat IN ('emise', 'partielle') AND l.quantite > l.quantite_conforme \
              ORDER BY c.date_livraison_prevue NULLS LAST, c.numero, l.ordre",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(commande_id, commande_numero, fournisseur_numero, designation, reste, prevue)| {
                    let en_retard = prevue.is_some_and(|d| d < jour);
                    ReliquatDto {
                        commande_id,
                        commande_numero,
                        fournisseur_numero,
                        designation,
                        reste_a_recevoir: reste,
                        date_livraison_prevue: prevue,
                        en_retard,
                        relance_proposee: en_retard,
                    }
                },
            )
            .collect())
    }
}

/// Solde une commande dans la transaction courante (aussi appelé par CG6 quand tout est facturé).
pub(crate) async fn solder(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    actor: Uuid,
    id: Uuid,
    motif: &str,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE")
        .bind(etab)
        .bind(id)
        .bind(entite)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    if etat == "close" || etat == "annulee" {
        return Err(conflit("commande déjà fermée ou annulée"));
    }
    sqlx::query("UPDATE ent_cg_commande SET etat = 'close', close_motif = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(motif)
        .bind(maintenant)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    engagements_liberer(conn, etab, id, "solde", actor, maintenant).await?;
    sqlx::query(
        "UPDATE ent_cg_demande SET etat = 'close', maj_le = $3 WHERE etablissement_id = $1 AND etat = 'commandee' AND id IN \
            (SELECT demande_id FROM ent_cg_commande_demande WHERE etablissement_id = $1 AND commande_id = $2)",
    )
    .bind(etab)
    .bind(id)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    geste(
        conn,
        etab,
        actor,
        "commande_soldee",
        Some(id),
        None,
        maintenant,
    )
    .await?;
    Ok(())
}

// ───────────────────────── Contrats : lecture ─────────────────────────

#[derive(sqlx::FromRow)]
struct ContratBrut {
    id: Uuid,
    numero: String,
    fournisseur_id: Uuid,
    fournisseur_numero: String,
    objet: String,
    compte_numero: String,
    tva_bp: i32,
    periodicite: String,
    montant_echeance_ht_centimes: i64,
    date_debut: NaiveDate,
    date_fin: NaiveDate,
    reconduction_tacite: bool,
    preavis_jours: i32,
    date_limite_resiliation: NaiveDate,
    etat: String,
    resilie_le: Option<DateTime<Utc>>,
    resilie_motif: Option<String>,
}

const COLONNES_CONTRAT: &str = "c.id, c.numero, c.fournisseur_id, f.numero AS fournisseur_numero, c.objet, k.numero AS compte_numero, c.tva_bp, c.periodicite, \
     c.montant_echeance_ht_centimes, c.date_debut, c.date_fin, c.reconduction_tacite, c.preavis_jours, (c.date_fin - c.preavis_jours) AS date_limite_resiliation, \
     c.etat, c.resilie_le, c.resilie_motif";

const SOURCE_CONTRAT: &str = "FROM ent_cg_contrat c JOIN ent_cg_fournisseur f ON f.etablissement_id = c.etablissement_id AND f.id = c.fournisseur_id \
     JOIN ent_cg_compte k ON k.etablissement_id = c.etablissement_id AND k.id = c.compte_id";

fn vers_contrat(r: ContratBrut) -> ContratDto {
    ContratDto {
        id: r.id,
        numero: r.numero,
        fournisseur_id: r.fournisseur_id,
        fournisseur_numero: r.fournisseur_numero,
        objet: r.objet,
        compte_numero: r.compte_numero,
        tva_bp: r.tva_bp,
        periodicite: r.periodicite,
        montant_echeance_ht_centimes: r.montant_echeance_ht_centimes,
        date_debut: r.date_debut,
        date_fin: r.date_fin,
        reconduction_tacite: r.reconduction_tacite,
        preavis_jours: r.preavis_jours,
        date_limite_resiliation: r.date_limite_resiliation,
        etat: r.etat,
        resilie_le: r.resilie_le,
        resilie_motif: r.resilie_motif,
    }
}

async fn contrat_detail(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ContratDetailDto, EntDbError> {
    let c: Option<ContratBrut> = sqlx::query_as(&format!(
        "SELECT {COLONNES_CONTRAT} {SOURCE_CONTRAT} WHERE c.etablissement_id = $1 AND c.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let contrat = vers_contrat(c.ok_or_else(introuvable)?);
    let e: Vec<(Uuid, i32, NaiveDate, i64, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, rang, date_echeance, montant_ht_centimes, etat, commande_id FROM ent_cg_contrat_echeance WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY rang",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(ContratDetailDto {
        contrat,
        echeances: e
            .into_iter()
            .map(
                |(id, rang, date_echeance, montant_ht_centimes, etat, commande_id)| {
                    EcheanceContratDto {
                        id,
                        rang,
                        date_echeance,
                        montant_ht_centimes,
                        etat,
                        commande_id,
                    }
                },
            )
            .collect(),
    })
}
