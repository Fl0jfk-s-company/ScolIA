//! Socle 48 (comptabilité), lot CG6b : **notes de frais** (`§11.4`, CCG-31, migration 3101).
//!
//! Un agent avance de l'argent de sa poche : il saisit une note (dépenses avec justificatif, trajets au **barème kilométrique**
//! paramétré), la soumet, puis le circuit est : **responsable** (`achats.valider`), puis **direction** (`budget.voter`) quand la note
//! dépasse le plafond (la note d'un détenteur de `budget.voter` se valide directement par la direction, R-CG46) ; le **comptable**
//! (`comptabilite.saisir`) la comptabilise (tiers « personnel », hors paie, R-CG22) ; le règlement (`paiements_fournisseurs.valider`)
//! la solde. Personne ne valide, ne comptabilise ni ne règle sa propre note (R-CG23). Les notes ne sont visibles que de leur agent, du
//! valideur et du comptable (R-CG54) ; la direction n'a que des totaux par personne. Toute consultation par un tiers est journalisée
//! (CGA-281). Une note ne se supprime jamais : elle s'annule avec un motif (R-CG19).
//!
//! Le remboursement lui-même (virement à l'agent) se fait hors lot SEPA : la comptabilité ne conserve pas l'IBAN des agents ; le
//! règlement consigne le moyen, la référence et l'écriture de banque.

use crate::comptabilite::{
    compte_par_numero, compteur_suivant, date_et_exercice, entite_id, geste, valider_une,
};
use crate::comptabilite_demandes::{base_engagement, introuvable};
use crate::comptabilite_fournisseurs::{compteur, jour_paris_db};
use crate::comptabilite_plan::{Source, SCHEMAS};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::{FaitComptable, ImputationFait};
use ent_types::comptabilite_notes_frais::*;
use sqlx::PgConnection;
use uuid::Uuid;

const NATURES: [&str; 7] = [
    "repas",
    "transport",
    "hebergement",
    "peage_parking",
    "fournitures",
    "autre",
    "kilometrique",
];
const MAX_LIGNES: usize = 100;
const MAX_TTC_CENTIMES: i64 = 100_000_000; // 1 M€ : au-delà, ce n'est plus une note de frais.

/// Barème kilométrique livré (véhicules automobiles) : (cv_min, cv_max, tranche 1, tranche 2, forfait de tranche 2 en centimes,
/// tranche 3). Coefficients en millièmes d'euro par kilomètre. **À confirmer chaque année par l'expert-comptable [NV]**.
const BAREME_LIVRE: [(i16, i16, i32, i32, i64, i32); 5] = [
    (1, 3, 529, 316, 106_500, 370),
    (4, 4, 606, 340, 133_000, 407),
    (5, 5, 636, 357, 139_500, 427),
    (6, 6, 665, 374, 145_700, 447),
    (7, 50, 697, 394, 151_500, 470),
];

/// Compte de charge par défaut d'une nature de dépense.
fn compte_defaut(nature: &str) -> &'static str {
    match nature {
        "repas" | "hebergement" | "autre" => "625600",
        "fournitures" => "606400",
        _ => "625100",
    }
}

/// Indemnité cumulée (centimes) pour `d` kilomètres sur l'année : d × t1 jusqu'à d1, d × t2 + forfait jusqu'à d2, d × t3 au-delà.
pub(crate) fn indemnite_cumulee(
    d: i64,
    d1: i64,
    d2: i64,
    t1: i64,
    t2: i64,
    forfait: i64,
    t3: i64,
) -> i64 {
    // milli-euro par km → centimes : ÷ 10, arrondi à la demie supérieure.
    let c = |km: i64, milli: i64| (km * milli + 5) / 10;
    if d <= d1 {
        c(d, t1)
    } else if d <= d2 {
        c(d, t2) + forfait
    } else {
        c(d, t3)
    }
}

/// TVA contenue dans un montant TTC au taux `tva_bp` : (HT, TVA), HT arrondi au centime.
pub(crate) fn decomposer_ttc(ttc: i64, tva_bp: i32) -> (i64, i64) {
    let ht = (ttc * 10_000 + (10_000 + i64::from(tva_bp)) / 2) / (10_000 + i64::from(tva_bp));
    (ht, ttc - ht)
}

fn texte_opt(
    t: &Option<String>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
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

// ───────────────────────── Réglages et barème ─────────────────────────

async fn parametres(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
) -> Result<NoteFraisParametreDto, EntDbError> {
    sqlx::query("INSERT INTO ent_cg_note_frais_parametre (etablissement_id, entite_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(entite)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let r: (i64, i64, i32) = sqlx::query_as(
        "SELECT plafond_note_centimes, plafond_ligne_centimes, anciennete_max_jours FROM ent_cg_note_frais_parametre \
          WHERE etablissement_id = $1 AND entite_id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(NoteFraisParametreDto {
        plafond_note_centimes: r.0,
        plafond_ligne_centimes: r.1,
        anciennete_max_jours: r.2,
    })
}

#[derive(sqlx::FromRow)]
struct BaremeBrut {
    id: Uuid,
    annee: i32,
    cv_min: i16,
    cv_max: i16,
    d1_max_km: i32,
    d2_max_km: i32,
    tranche1_milli: i32,
    tranche2_milli: i32,
    tranche2_forfait_centimes: i64,
    tranche3_milli: i32,
    a_confirmer: bool,
}

impl From<BaremeBrut> for BaremeKmDto {
    fn from(b: BaremeBrut) -> Self {
        BaremeKmDto {
            id: b.id,
            annee: b.annee,
            cv_min: b.cv_min,
            cv_max: b.cv_max,
            d1_max_km: b.d1_max_km,
            d2_max_km: b.d2_max_km,
            tranche1_milli: b.tranche1_milli,
            tranche2_milli: b.tranche2_milli,
            tranche2_forfait_centimes: b.tranche2_forfait_centimes,
            tranche3_milli: b.tranche3_milli,
            a_confirmer: b.a_confirmer,
        }
    }
}

const COLONNES_BAREME: &str = "id, annee, cv_min, cv_max, d1_max_km, d2_max_km, tranche1_milli, tranche2_milli, tranche2_forfait_centimes, \
                               tranche3_milli, a_confirmer";

/// Barème d'une année : créé au premier usage, par copie du plus récent déjà paramétré (sinon du barème livré), à confirmer.
async fn assurer_bareme(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    annee: i32,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    // Deux agents peuvent créer en même temps le premier barème de l'année : on sérialise la création.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::TEXT, 0))")
        .bind(format!("nf-bareme:{etab}:{entite}:{annee}"))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let existe: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_note_frais_bareme WHERE etablissement_id = $1 AND entite_id = $2 AND annee = $3)")
            .bind(etab)
            .bind(entite)
            .bind(annee)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    if existe {
        return Ok(());
    }
    let precedent: Option<i32> = sqlx::query_scalar(
        "SELECT max(annee) FROM ent_cg_note_frais_bareme WHERE etablissement_id = $1 AND entite_id = $2 AND annee < $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(annee)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if let Some(p) = precedent {
        sqlx::query(
            "INSERT INTO ent_cg_note_frais_bareme (id, etablissement_id, entite_id, annee, vehicule, cv_min, cv_max, d1_max_km, d2_max_km, \
                    tranche1_milli, tranche2_milli, tranche2_forfait_centimes, tranche3_milli, a_confirmer, maj_le) \
             SELECT gen_random_uuid(), etablissement_id, entite_id, $4, vehicule, cv_min, cv_max, d1_max_km, d2_max_km, tranche1_milli, \
                    tranche2_milli, tranche2_forfait_centimes, tranche3_milli, true, $5 \
               FROM ent_cg_note_frais_bareme WHERE etablissement_id = $1 AND entite_id = $2 AND annee = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(p)
        .bind(annee)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        return Ok(());
    }
    for (cv_min, cv_max, t1, t2, forfait, t3) in BAREME_LIVRE {
        sqlx::query(
            "INSERT INTO ent_cg_note_frais_bareme (id, etablissement_id, entite_id, annee, cv_min, cv_max, tranche1_milli, tranche2_milli, \
                    tranche2_forfait_centimes, tranche3_milli, a_confirmer, maj_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, true, $11)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entite)
        .bind(annee)
        .bind(cv_min)
        .bind(cv_max)
        .bind(t1)
        .bind(t2)
        .bind(forfait)
        .bind(t3)
        .bind(le)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

async fn bareme_pour(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    annee: i32,
    cv: i16,
    le: DateTime<Utc>,
) -> Result<BaremeBrut, EntDbError> {
    assurer_bareme(conn, etab, entite, annee, le).await?;
    let b: Option<BaremeBrut> = sqlx::query_as(&format!(
        "SELECT {COLONNES_BAREME} FROM ent_cg_note_frais_bareme WHERE etablissement_id = $1 AND entite_id = $2 AND annee = $3 \
            AND vehicule = 'auto' AND $4 BETWEEN cv_min AND cv_max"
    ))
    .bind(etab)
    .bind(entite)
    .bind(annee)
    .bind(cv)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    b.ok_or_else(|| refus("puissance fiscale absente du barème de l'année"))
}

/// Kilomètres déjà indemnisés pour l'agent sur l'année : lignes des **autres** notes soumises (ni refusées, ni annulées, ni en brouillon).
async fn cumul_km(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    agent: Uuid,
    annee: i32,
    hors_note: Option<Uuid>,
) -> Result<i32, EntDbError> {
    let n: Option<i64> = sqlx::query_scalar(
        "SELECT sum(l.distance_km)::BIGINT FROM ent_cg_note_frais_ligne l \
           JOIN ent_cg_note_frais n ON n.etablissement_id = l.etablissement_id AND n.id = l.note_id \
          WHERE n.etablissement_id = $1 AND n.entite_id = $2 AND n.agent_user_id = $3 AND l.nature = 'kilometrique' \
            AND n.etat IN ('soumise', 'a_completer', 'validee', 'comptabilisee', 'payee') AND extract(year FROM l.date_depense)::INT = $4 \
            AND ($5::UUID IS NULL OR n.id <> $5)",
    )
    .bind(etab)
    .bind(entite)
    .bind(agent)
    .bind(annee)
    .bind(hors_note)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(i32::try_from(n.unwrap_or(0)).unwrap_or(i32::MAX))
}

fn indemnite(b: &BaremeBrut, cumul: i64, d: i64) -> i64 {
    let f = |x: i64| {
        indemnite_cumulee(
            x,
            i64::from(b.d1_max_km),
            i64::from(b.d2_max_km),
            i64::from(b.tranche1_milli),
            i64::from(b.tranche2_milli),
            b.tranche2_forfait_centimes,
            i64::from(b.tranche3_milli),
        )
    };
    (f(cumul + d) - f(cumul)).max(0)
}

// ───────────────────────── Lignes ─────────────────────────

struct LigneResolue {
    date_depense: NaiveDate,
    nature: String,
    libelle: String,
    ht: i64,
    tva_bp: i32,
    tva: i64,
    ttc: i64,
    compte_id: Uuid,
    trajet: Option<String>,
    distance_km: Option<i32>,
    cv_fiscaux: Option<i16>,
    bareme_id: Option<Uuid>,
    cumul_avant_km: Option<i32>,
    justificatif: Option<Uuid>,
}

/// Un justificatif est un fichier **déposé par l'agent** pour ses notes de frais (geste `justificatif_depose`), jamais un autre
/// objet de l'établissement ni celui d'un collègue ; et le même contenu ne sert qu'à une note (hors notes refusées ou annulées).
/// Deux dépenses d'une même note peuvent partager une pièce.
async fn controler_justificatif(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    note: Option<Uuid>,
    objet: Uuid,
) -> Result<(), EntDbError> {
    let sha: Option<String> = sqlx::query_scalar(
        "SELECT o.sha256 FROM ent_objet o JOIN ent_cg_geste g ON g.etablissement_id = o.etablissement_id AND g.objet_id = o.id \
          WHERE o.etablissement_id = $1 AND o.id = $2 AND g.acteur_user_id = $3 \
            AND g.action = 'note_frais_modifiee' AND g.detail = 'justificatif_depose' LIMIT 1",
    )
    .bind(etab)
    .bind(objet)
    .bind(agent)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(sha) = sha else {
        return Err(refus("justificatif introuvable"));
    };
    // Deux notes enregistrées en même temps ne se partagent pas la pièce.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::TEXT, 0))")
        .bind(format!("nf-justificatif:{etab}:{sha}"))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let deja: Option<String> = sqlx::query_scalar(
        "SELECT n.numero FROM ent_cg_note_frais_ligne l \
           JOIN ent_cg_note_frais n ON n.etablissement_id = l.etablissement_id AND n.id = l.note_id \
           JOIN ent_objet o ON o.etablissement_id = l.etablissement_id AND o.id = l.justificatif_objet_id \
          WHERE l.etablissement_id = $1 AND o.sha256 = $2 AND n.etat NOT IN ('refusee', 'annulee') \
            AND ($3::UUID IS NULL OR n.id <> $3) LIMIT 1",
    )
    .bind(etab)
    .bind(sha)
    .bind(note)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    if deja.is_some() {
        return Err(conflit(
            "ce justificatif figure déjà sur une autre note de frais",
        ));
    }
    Ok(())
}

/// Valide et chiffre les lignes saisies : montants, comptes de charge, barème kilométrique (cumul de l'agent), justificatifs.
async fn resoudre_lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    agent: Uuid,
    note: Option<Uuid>,
    lignes: &[LigneNoteFraisBody],
    jour: NaiveDate,
    le: DateTime<Utc>,
) -> Result<Vec<LigneResolue>, EntDbError> {
    if lignes.len() > MAX_LIGNES {
        return Err(refus("100 lignes au plus par note"));
    }
    // Les kilomètres de la même note s'ajoutent dans l'ordre de saisie.
    let mut dans_la_note: std::collections::BTreeMap<i32, i32> = std::collections::BTreeMap::new();
    let mut out = Vec::with_capacity(lignes.len());
    for l in lignes {
        let nature = l.nature.trim();
        if !NATURES.contains(&nature) {
            return Err(refus("nature de ligne inconnue"));
        }
        let libelle = l.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 200 {
            return Err(refus("libellé de ligne : 1 à 200 caractères"));
        }
        let date = l
            .date_depense
            .ok_or_else(|| refus("date de la dépense obligatoire"))?;
        if date > jour {
            return Err(refus("dépense datée du futur"));
        }
        let justificatif = match l.justificatif_objet_id {
            None => None,
            Some(o) => {
                let ok: Option<bool> = sqlx::query_scalar(
                    "SELECT true FROM ent_objet WHERE etablissement_id = $1 AND id = $2 AND supprime_le IS NULL",
                )
                .bind(etab)
                .bind(o)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
                if ok.is_none() {
                    return Err(refus("justificatif introuvable"));
                }
                controler_justificatif(conn, etab, agent, note, o).await?;
                Some(o)
            }
        };
        let numero_compte = match texte_opt(&l.compte_numero, 20, "compte : 20 caractères au plus")?
        {
            Some(n) => n,
            None => compte_defaut(nature).to_string(),
        };
        let (compte_id, actif, nature_compte) =
            compte_par_numero(conn, etab, entite, &numero_compte).await?;
        if !actif || nature_compte != "general" || !numero_compte.starts_with('6') {
            return Err(refus("le compte d'imputation d'une note de frais est un compte de charge actif (classe 6)"));
        }
        if nature == "kilometrique" {
            let trajet = texte_opt(&l.trajet, 200, "trajet : 200 caractères au plus")?
                .ok_or_else(|| refus("trajet obligatoire pour des frais kilométriques"))?;
            let d = l.distance_km.ok_or_else(|| refus("distance obligatoire"))?;
            if !(1..=5000).contains(&d) {
                return Err(refus("distance : 1 à 5 000 km par ligne"));
            }
            let cv = l
                .cv_fiscaux
                .ok_or_else(|| refus("puissance fiscale obligatoire"))?;
            if !(1..=50).contains(&cv) {
                return Err(refus("puissance fiscale : 1 à 50 CV"));
            }
            let annee = date.year();
            let b = bareme_pour(conn, etab, entite, annee, cv, le).await?;
            let deja = cumul_km(conn, etab, entite, agent, annee, note).await?
                + dans_la_note.get(&annee).copied().unwrap_or(0);
            let montant = indemnite(&b, i64::from(deja), i64::from(d));
            if montant <= 0 {
                return Err(refus("indemnité nulle : vérifier la distance et le barème"));
            }
            *dans_la_note.entry(annee).or_insert(0) += d;
            out.push(LigneResolue {
                date_depense: date,
                nature: nature.into(),
                libelle: libelle.into(),
                ht: montant,
                tva_bp: 0,
                tva: 0,
                ttc: montant,
                compte_id,
                trajet: Some(trajet),
                distance_km: Some(d),
                cv_fiscaux: Some(cv),
                bareme_id: Some(b.id),
                cumul_avant_km: Some(deja),
                justificatif,
            });
            continue;
        }
        let ttc = l
            .montant_ttc_centimes
            .ok_or_else(|| refus("montant TTC obligatoire"))?;
        if ttc <= 0 || ttc > MAX_TTC_CENTIMES {
            return Err(refus("montant TTC : de 1 centime à 1 million d'euros"));
        }
        let tva_bp = l.tva_bp.unwrap_or(0);
        if !(0..=3000).contains(&tva_bp) {
            return Err(refus("taux de TVA : 0 à 30 %"));
        }
        let (ht, tva) = decomposer_ttc(ttc, tva_bp);
        if ht <= 0 {
            return Err(refus(
                "montant trop faible : le hors-taxe doit être d'au moins un centime",
            ));
        }
        out.push(LigneResolue {
            date_depense: date,
            nature: nature.into(),
            libelle: libelle.into(),
            ht,
            tva_bp,
            tva,
            ttc,
            compte_id,
            trajet: None,
            distance_km: None,
            cv_fiscaux: None,
            bareme_id: None,
            cumul_avant_km: None,
            justificatif,
        });
    }
    Ok(out)
}

/// Remplace les lignes d'une note (brouillon ou « à compléter ») et met ses totaux à jour.
async fn ecrire_lignes(
    conn: &mut PgConnection,
    etab: Uuid,
    note: Uuid,
    lignes: &[LigneResolue],
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("DELETE FROM ent_cg_note_frais_ligne WHERE etablissement_id = $1 AND note_id = $2")
        .bind(etab)
        .bind(note)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let (mut ht, mut tva) = (0i64, 0i64);
    for (i, l) in lignes.iter().enumerate() {
        ht += l.ht;
        tva += l.tva;
        sqlx::query(
            "INSERT INTO ent_cg_note_frais_ligne (id, etablissement_id, note_id, ordre, date_depense, nature, libelle, montant_ht_centimes, tva_bp, \
                montant_tva_centimes, montant_ttc_centimes, compte_id, trajet, distance_km, cv_fiscaux, bareme_id, cumul_avant_km, justificatif_objet_id) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(note)
        .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
        .bind(l.date_depense)
        .bind(&l.nature)
        .bind(&l.libelle)
        .bind(l.ht)
        .bind(l.tva_bp)
        .bind(l.tva)
        .bind(l.ttc)
        .bind(l.compte_id)
        .bind(&l.trajet)
        .bind(l.distance_km)
        .bind(l.cv_fiscaux)
        .bind(l.bareme_id)
        .bind(l.cumul_avant_km)
        .bind(l.justificatif)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    sqlx::query(
        "UPDATE ent_cg_note_frais SET total_ht_centimes = $3, total_tva_centimes = $4, total_ttc_centimes = $5, nb_lignes = $6, maj_le = $7 \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(note)
    .bind(ht)
    .bind(tva)
    .bind(ht + tva)
    .bind(i32::try_from(lignes.len()).unwrap_or(i32::MAX))
    .bind(le)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

// ───────────────────────── Lecture ─────────────────────────

#[derive(sqlx::FromRow)]
struct NoteBrute {
    id: Uuid,
    numero: String,
    agent_user_id: Uuid,
    objet: String,
    etat: String,
    total_ht_centimes: i64,
    total_tva_centimes: i64,
    total_ttc_centimes: i64,
    nb_lignes: i32,
    niveau_requis: Option<String>,
    etape_attendue: Option<String>,
    derogation_plafond_motif: Option<String>,
    soumise_le: Option<DateTime<Utc>>,
    valide_1_par_user_id: Option<Uuid>,
    valide_1_le: Option<DateTime<Utc>>,
    valide_2_par_user_id: Option<Uuid>,
    valide_2_le: Option<DateTime<Utc>>,
    motif_decision: Option<String>,
    annulee_motif: Option<String>,
    tiers_numero: Option<String>,
    comptabilisee_le: Option<DateTime<Utc>>,
    cree_le: DateTime<Utc>,
}

const SELECT_NOTE: &str = "SELECT n.id, n.numero, n.agent_user_id, n.objet, n.etat, n.total_ht_centimes, n.total_tva_centimes, n.total_ttc_centimes, \
     n.nb_lignes, n.niveau_requis, n.etape_attendue, n.derogation_plafond_motif, n.soumise_le, n.valide_1_par_user_id, n.valide_1_le, \
     n.valide_2_par_user_id, n.valide_2_le, n.motif_decision, n.annulee_motif, t.numero AS tiers_numero, n.comptabilisee_le, n.cree_le \
     FROM ent_cg_note_frais n LEFT JOIN ent_cg_tiers t ON t.etablissement_id = n.etablissement_id AND t.id = n.tiers_id";

impl From<NoteBrute> for NoteFraisDto {
    fn from(r: NoteBrute) -> Self {
        NoteFraisDto {
            id: r.id,
            numero: r.numero,
            agent_user_id: r.agent_user_id,
            objet: r.objet,
            etat: r.etat,
            total_ht_centimes: r.total_ht_centimes,
            total_tva_centimes: r.total_tva_centimes,
            total_ttc_centimes: r.total_ttc_centimes,
            nb_lignes: r.nb_lignes,
            niveau_requis: r.niveau_requis,
            etape_attendue: r.etape_attendue,
            derogation_plafond_motif: r.derogation_plafond_motif,
            soumise_le: r.soumise_le,
            valide_1_par_user_id: r.valide_1_par_user_id,
            valide_1_le: r.valide_1_le,
            valide_2_par_user_id: r.valide_2_par_user_id,
            valide_2_le: r.valide_2_le,
            motif_decision: r.motif_decision,
            annulee_motif: r.annulee_motif,
            tiers_numero: r.tiers_numero,
            comptabilisee_le: r.comptabilisee_le,
            cree_le: r.cree_le,
        }
    }
}

async fn note_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<NoteFraisDto, EntDbError> {
    let r: Option<NoteBrute> = sqlx::query_as(&format!(
        "{SELECT_NOTE} WHERE n.etablissement_id = $1 AND n.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(NoteFraisDto::from).ok_or_else(introuvable)
}

async fn lignes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    note: Uuid,
) -> Result<Vec<LigneNoteFraisDto>, EntDbError> {
    type L = (
        Uuid,
        i16,
        NaiveDate,
        String,
        String,
        i64,
        i32,
        i64,
        i64,
        String,
        Option<String>,
        Option<i32>,
        Option<i16>,
        Option<i32>,
        Option<Uuid>,
    );
    let l: Vec<L> = sqlx::query_as(
        "SELECT l.id, l.ordre, l.date_depense, l.nature, l.libelle, l.montant_ht_centimes, l.tva_bp, l.montant_tva_centimes, l.montant_ttc_centimes, \
                c.numero, l.trajet, l.distance_km, l.cv_fiscaux, l.cumul_avant_km, l.justificatif_objet_id \
           FROM ent_cg_note_frais_ligne l JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND l.note_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(note)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| LigneNoteFraisDto {
            id: r.0,
            ordre: r.1,
            date_depense: r.2,
            nature: r.3,
            libelle: r.4,
            montant_ht_centimes: r.5,
            tva_bp: r.6,
            montant_tva_centimes: r.7,
            montant_ttc_centimes: r.8,
            compte_numero: r.9,
            trajet: r.10,
            distance_km: r.11,
            cv_fiscaux: r.12,
            cumul_avant_km: r.13,
            justificatif_objet_id: r.14,
        })
        .collect())
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
    jour: NaiveDate,
) -> Result<NoteFraisDetailDto, EntDbError> {
    let note = note_dto(conn, etab, id).await?;
    let lignes = lignes_de(conn, etab, id).await?;
    let d: Vec<(String, String, Uuid, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT etape, decision, par_user_id, le, motif FROM ent_cg_note_frais_decision WHERE etablissement_id = $1 AND note_id = $2 ORDER BY le, id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let r: Option<(String, i64, NaiveDate, Option<String>, Uuid, DateTime<Utc>)> = sqlx::query_as(
        "SELECT moyen, montant_centimes, date_reglement, reference, regle_par_user_id, regle_le FROM ent_cg_note_frais_reglement \
          WHERE etablissement_id = $1 AND note_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let p = parametres(conn, etab, entite).await?;
    let mut alertes = Vec::new();
    for l in &lignes {
        if l.nature != "kilometrique" && l.justificatif_objet_id.is_none() {
            alertes.push(format!("ligne {} : justificatif manquant", l.ordre));
        }
        if l.montant_ttc_centimes > p.plafond_ligne_centimes {
            alertes.push(format!("ligne {} : au-dessus du plafond de ligne", l.ordre));
        }
        if (jour - l.date_depense).num_days() > i64::from(p.anciennete_max_jours) {
            alertes.push(format!(
                "ligne {} : dépense de plus de {} jours",
                l.ordre, p.anciennete_max_jours
            ));
        }
    }
    if note.total_ttc_centimes > p.plafond_note_centimes {
        alertes.push("note au-dessus du plafond : validation de la direction".into());
    }
    Ok(NoteFraisDetailDto {
        note,
        lignes,
        decisions: d
            .into_iter()
            .map(|x| DecisionNoteFraisDto {
                etape: x.0,
                decision: x.1,
                par_user_id: x.2,
                le: x.3,
                motif: x.4,
            })
            .collect(),
        reglement: r.map(|x| ReglementNoteFraisDto {
            moyen: x.0,
            montant_centimes: x.1,
            date_reglement: x.2,
            reference: x.3,
            regle_par_user_id: x.4,
            regle_le: x.5,
        }),
        alertes,
    })
}

async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    note: Uuid,
    etape: &str,
    decision: &str,
    par: Uuid,
    motif: Option<&str>,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_note_frais_decision (id, etablissement_id, note_id, etape, decision, par_user_id, le, motif) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(note)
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

/// Note verrouillée : (agent, état, étape attendue, niveau requis, valide_1).
type Verrou = (Uuid, String, Option<String>, Option<String>, Option<Uuid>);

async fn note_verrouillee(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<Verrou, EntDbError> {
    let l: Option<Verrou> = sqlx::query_as(
        "SELECT agent_user_id, etat, etape_attendue, niveau_requis, valide_1_par_user_id FROM ent_cg_note_frais \
          WHERE etablissement_id = $1 AND id = $2 AND entite_id = $3 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .bind(entite)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.ok_or_else(introuvable)
}

async fn verrou_agent(
    conn: &mut PgConnection,
    entite: Uuid,
    agent: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('cg_note_frais:' || $1::TEXT || ':' || $2::TEXT, 0))")
        .bind(entite)
        .bind(agent)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

/// Schéma comptable d'un type de fait, semé à la demande pour les entités créées avant ce lot.
async fn assurer_schema(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    type_fait: &str,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_schema WHERE etablissement_id = $1 AND entite_id = $2 AND type_fait = $3)")
        .bind(etab)
        .bind(entite)
        .bind(type_fait)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if existe {
        return Ok(());
    }
    let def = SCHEMAS
        .iter()
        .find(|s| s.type_fait == type_fait)
        .ok_or_else(|| refus("schéma comptable inconnu"))?;
    let sid = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
         VALUES ($1, $2, $3, $4, $5, $6, 1, DATE '2000-01-01', $7)",
    )
    .bind(sid)
    .bind(etab)
    .bind(entite)
    .bind(def.type_fait)
    .bind(def.libelle)
    .bind(def.journal_type)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for (i, lg) in def.lignes.iter().enumerate() {
        let (source, compte) = match lg.source {
            Source::Fixe(n) => (
                "fixe",
                Some(compte_par_numero(conn, etab, entite, n).await?.0),
            ),
            Source::Fait => ("fait", None),
            Source::Tiers => ("tiers", None),
        };
        sqlx::query(
            "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, compte_id, optionnel) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(sid)
        .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
        .bind(lg.role)
        .bind(lg.sens.to_string())
        .bind(source)
        .bind(compte)
        .bind(lg.optionnel)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Tiers « personnel » de l'agent pour l'entité (créé au besoin, numéro lisible `S000012`, jamais de nom, R-CG21).
async fn tiers_agent(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    agent: Uuid,
    le: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    // Deux notes du même agent comptabilisées en parallèle ne créent qu'un seul tiers.
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::TEXT, 0))")
        .bind(format!("nf-tiers:{etab}:{entite}:{agent}"))
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let t: Option<Uuid> = sqlx::query_scalar("SELECT tiers_id FROM ent_cg_agent_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND agent_user_id = $3")
        .bind(etab)
        .bind(entite)
        .bind(agent)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    if let Some(t) = t {
        return Ok(t);
    }
    let (collectif, actif, nature) = compte_par_numero(conn, etab, entite, "421000").await?;
    if !actif || nature != "tiers_collectif" {
        return Err(conflit(
            "compte 421000 absent ou inactif : tiers « personnel » impossible",
        ));
    }
    let n = compteur_suivant(conn, etab, entite, "tiers:S").await?;
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_tiers (id, etablissement_id, entite_id, numero, type, compte_collectif_id, cree_le) VALUES ($1, $2, $3, $4, 'personnel', $5, $6)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(format!("S{n:06}"))
    .bind(collectif)
    .bind(le)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query("INSERT INTO ent_cg_agent_tiers (etablissement_id, entite_id, agent_user_id, tiers_id, cree_le) VALUES ($1, $2, $3, $4, $5)")
        .bind(etab)
        .bind(entite)
        .bind(agent)
        .bind(id)
        .bind(le)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(id)
}

// ───────────────────────── Service ─────────────────────────

impl PgEnt {
    async fn note_a_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    async fn note_est_comptable(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        Ok(self
            .note_a_droit(etab, actor, role, Action::ComptabiliteSaisir)
            .await?
            || self
                .note_a_droit(etab, actor, role, Action::ComptabiliteValider)
                .await?)
    }

    /// Réglages (lecture : un agent qui dépose, un valideur, la comptabilité).
    pub async fn cg_note_frais_parametres_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<NoteFraisParametreDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::ComptabiliteSaisir,
                Action::ComptabiliteLire,
                Action::ComptabiliteParametrer,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let p = parametres(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Modifie les réglages (`comptabilite.parametrer`) : seuls les champs présents changent.
    pub async fn cg_note_frais_parametres_modifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ModifierNoteFraisParametreBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisParametreDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if b.plafond_note_centimes
            .is_some_and(|v| !(0..=100_000_000_000).contains(&v))
            || b.plafond_ligne_centimes
                .is_some_and(|v| !(0..=100_000_000_000).contains(&v))
        {
            return Err(refus("plafond : de 0 à 1 milliard d'euros"));
        }
        if b.anciennete_max_jours
            .is_some_and(|v| !(1..=3650).contains(&v))
        {
            return Err(refus("ancienneté maximale : 1 à 3 650 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        parametres(&mut tx, etab, entite).await?;
        sqlx::query(
            "UPDATE ent_cg_note_frais_parametre SET plafond_note_centimes = COALESCE($3, plafond_note_centimes), \
                plafond_ligne_centimes = COALESCE($4, plafond_ligne_centimes), anciennete_max_jours = COALESCE($5, anciennete_max_jours), maj_le = $6 \
              WHERE etablissement_id = $1 AND entite_id = $2",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.plafond_note_centimes)
        .bind(b.plafond_ligne_centimes)
        .bind(b.anciennete_max_jours)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_parametre_modifie",
            None,
            None,
            maintenant,
        )
        .await?;
        let p = parametres(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Barème kilométrique d'une année (créé au premier usage, à confirmer).
    pub async fn cg_note_frais_bareme_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: i32,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<BaremeKmDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::ComptabiliteSaisir,
                Action::ComptabiliteLire,
                Action::ComptabiliteParametrer,
            ],
        )
        .await?;
        if !(2000..=2100).contains(&annee) {
            return Err(refus("année : 2000 à 2100"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        assurer_bareme(&mut tx, etab, entite, annee, maintenant).await?;
        let l: Vec<BaremeBrut> = sqlx::query_as(&format!(
            "SELECT {COLONNES_BAREME} FROM ent_cg_note_frais_bareme WHERE etablissement_id = $1 AND entite_id = $2 AND annee = $3 ORDER BY cv_min"
        ))
        .bind(etab)
        .bind(entite)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(BaremeKmDto::from).collect())
    }

    /// Modifie une tranche du barème (`comptabilite.parametrer`) : la ligne est alors confirmée.
    pub async fn cg_note_frais_bareme_modifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierBaremeKmBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BaremeKmDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        for m in [b.tranche1_milli, b.tranche2_milli, b.tranche3_milli]
            .into_iter()
            .flatten()
        {
            if !(1..=5000).contains(&m) {
                return Err(refus(
                    "coefficient : 1 à 5 000 millièmes d'euro par kilomètre",
                ));
            }
        }
        if b.tranche2_forfait_centimes
            .is_some_and(|v| !(0..=10_000_000).contains(&v))
        {
            return Err(refus("forfait : de 0 à 100 000 €"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let n = sqlx::query(
            "UPDATE ent_cg_note_frais_bareme SET d1_max_km = COALESCE($4, d1_max_km), d2_max_km = COALESCE($5, d2_max_km), \
                tranche1_milli = COALESCE($6, tranche1_milli), tranche2_milli = COALESCE($7, tranche2_milli), \
                tranche2_forfait_centimes = COALESCE($8, tranche2_forfait_centimes), tranche3_milli = COALESCE($9, tranche3_milli), \
                a_confirmer = false, maj_par_user_id = $10, maj_le = $11 WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(id)
        .bind(b.d1_max_km)
        .bind(b.d2_max_km)
        .bind(b.tranche1_milli)
        .bind(b.tranche2_milli)
        .bind(b.tranche2_forfait_centimes)
        .bind(b.tranche3_milli)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23514")) {
                refus("tranches incohérentes : la première borne précède la seconde")
            } else {
                db(e)
            }
        })?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_bareme_modifie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let r: BaremeBrut = sqlx::query_as(&format!("SELECT {COLONNES_BAREME} FROM ent_cg_note_frais_bareme WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.into())
    }

    /// Indemnité d'un trajet pour l'agent (cumul de l'année compris), avant de saisir la ligne.
    pub async fn cg_note_frais_estimer_km_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        q: &EstimerKmQuery,
        maintenant: DateTime<Utc>,
    ) -> Result<EstimationKmDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        if !(1..=5000).contains(&q.distance_km) || !(1..=50).contains(&q.cv_fiscaux) {
            return Err(refus(
                "distance : 1 à 5 000 km ; puissance fiscale : 1 à 50 CV",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let date = q.date.unwrap_or(jour);
        let annee = date.year();
        let b = bareme_pour(&mut tx, etab, entite, annee, q.cv_fiscaux, maintenant).await?;
        let cumul = cumul_km(&mut tx, etab, entite, actor, annee, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(EstimationKmDto {
            annee,
            distance_km: q.distance_km,
            cv_fiscaux: q.cv_fiscaux,
            cumul_avant_km: cumul,
            indemnite_centimes: indemnite(&b, i64::from(cumul), i64::from(q.distance_km)),
        })
    }

    // ── Saisie ──

    /// Crée une note en brouillon (`achats.demander`) : l'agent est l'auteur.
    pub async fn cg_creer_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerNoteFraisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let objet = b.objet.trim();
        if objet.is_empty() || objet.chars().count() > 200 {
            return Err(refus("objet : 1 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_agent(&mut tx, entite, actor).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let lignes = resoudre_lignes(
            &mut tx, etab, entite, actor, None, &b.lignes, jour, maintenant,
        )
        .await?;
        let annee = jour.format("%Y").to_string();
        let n = compteur(&mut tx, etab, entite, &format!("note_frais:{annee}")).await?;
        let numero = format!("NF-{annee}-{n:05}");
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_note_frais (id, etablissement_id, entite_id, numero, agent_user_id, objet, cree_le, maj_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(actor)
        .bind(objet)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        ecrire_lignes(&mut tx, etab, id, &lignes, maintenant).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Modifie une note en brouillon ou « à compléter » (son agent seulement) ; `lignes` présent remplace toutes les lignes.
    pub async fn cg_modifier_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ModifierNoteFraisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let objet = match b.objet.as_deref().map(str::trim) {
            None => None,
            Some(o) if o.is_empty() || o.chars().count() > 200 => {
                return Err(refus("objet : 1 à 200 caractères"))
            }
            Some(o) => Some(o.to_string()),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_agent(&mut tx, entite, actor).await?;
        let (agent, etat, ..) = note_verrouillee(&mut tx, etab, entite, id).await?;
        if agent != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("note soumise : elle ne change plus"));
        }
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        if let Some(o) = objet {
            sqlx::query("UPDATE ent_cg_note_frais SET objet = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(o)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if let Some(l) = &b.lignes {
            let lignes =
                resoudre_lignes(&mut tx, etab, entite, actor, Some(id), l, jour, maintenant)
                    .await?;
            ecrire_lignes(&mut tx, etab, id, &lignes, maintenant).await?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_modifiee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Soumet la note (son agent) : barème recalculé sur le cumul du moment, justificatifs, ancienneté, plafonds, niveau de validation.
    pub async fn cg_soumettre_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &SoumettreNoteFraisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let derogation = texte_opt(
            &b.derogation_plafond_motif,
            300,
            "motif de dérogation : 300 caractères au plus",
        )?;
        let direction = self
            .note_a_droit(etab, actor, role, Action::BudgetVoter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_agent(&mut tx, entite, actor).await?;
        let (agent, etat, ..) = note_verrouillee(&mut tx, etab, entite, id).await?;
        if agent != actor {
            return Err(EntDbError::Forbidden);
        }
        if etat != "brouillon" && etat != "a_completer" {
            return Err(conflit("note déjà soumise"));
        }
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        // Le barème s'applique au cumul du moment : on rechiffre les lignes kilométriques avant de figer la note.
        let l = lignes_de(&mut tx, etab, id).await?;
        if l.is_empty() {
            return Err(refus("une note a au moins une ligne"));
        }
        let saisies: Vec<LigneNoteFraisBody> = l
            .iter()
            .map(|x| LigneNoteFraisBody {
                date_depense: Some(x.date_depense),
                nature: x.nature.clone(),
                libelle: x.libelle.clone(),
                montant_ttc_centimes: Some(x.montant_ttc_centimes),
                tva_bp: Some(x.tva_bp),
                compte_numero: Some(x.compte_numero.clone()),
                trajet: x.trajet.clone(),
                distance_km: x.distance_km,
                cv_fiscaux: x.cv_fiscaux,
                justificatif_objet_id: x.justificatif_objet_id,
            })
            .collect();
        let lignes = resoudre_lignes(
            &mut tx,
            etab,
            entite,
            actor,
            Some(id),
            &saisies,
            jour,
            maintenant,
        )
        .await?;
        ecrire_lignes(&mut tx, etab, id, &lignes, maintenant).await?;
        let p = parametres(&mut tx, etab, entite).await?;
        if l.iter()
            .any(|x| x.nature != "kilometrique" && x.justificatif_objet_id.is_none())
        {
            return Err(conflit(
                "chaque dépense porte son justificatif (la photo du ticket ou de la facture)",
            ));
        }
        if lignes
            .iter()
            .any(|x| (jour - x.date_depense).num_days() > i64::from(p.anciennete_max_jours))
        {
            return Err(conflit(
                "une dépense est trop ancienne pour être remboursée : voir le comptable",
            ));
        }
        let total: i64 = lignes.iter().map(|x| x.ttc).sum();
        let depasse_ligne = lignes.iter().any(|x| x.ttc > p.plafond_ligne_centimes);
        if depasse_ligne && derogation.is_none() {
            return Err(conflit(
                "une ligne dépasse le plafond : un motif de dérogation est demandé",
            ));
        }
        // R-CG46 : la note d'un détenteur de `budget.voter` se valide directement par la direction (une autre personne).
        let (niveau, etape) = if direction {
            ("direction", "direction")
        } else if total > p.plafond_note_centimes {
            ("direction", "responsable")
        } else {
            ("responsable", "responsable")
        };
        sqlx::query(
            "UPDATE ent_cg_note_frais SET etat = 'soumise', niveau_requis = $3, etape_attendue = $4, derogation_plafond_motif = $5, soumise_le = $6, \
                motif_decision = NULL, valide_1_par_user_id = NULL, valide_1_le = NULL, valide_2_par_user_id = NULL, valide_2_le = NULL, maj_le = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(niveau)
        .bind(etape)
        .bind(if depasse_ligne { derogation } else { None })
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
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
            "note_frais_soumise",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Valide l'étape attendue : responsable (`achats.valider`) puis, si le plafond l'exige, direction (`budget.voter`). Jamais par
    /// l'agent, ni deux fois par la même personne (R-CG23).
    pub async fn cg_valider_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::AchatsValider, Action::BudgetVoter],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (agent, etat, etape, niveau, valide_1) =
            note_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "soumise" {
            return Err(conflit("seule une note soumise se valide"));
        }
        let etape = etape.unwrap_or_else(|| "responsable".into());
        let droit = if etape == "direction" {
            Action::BudgetVoter
        } else {
            Action::AchatsValider
        };
        if !self.note_a_droit(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        if crate::individu::meme_individu(&mut tx, etab, agent, actor).await? {
            return Err(conflit(
                "personne ne valide sa propre note de frais (R-CG23)",
            ));
        }
        if etape == "direction"
            && crate::individu::meme_individu_opt(&mut tx, etab, valide_1, actor).await?
        {
            return Err(conflit(
                "la direction est une autre personne que le responsable (R-CG23)",
            ));
        }
        if etape == "responsable" {
            let fin = niveau.as_deref() != Some("direction");
            sqlx::query(
                "UPDATE ent_cg_note_frais SET valide_1_par_user_id = $3, valide_1_le = $4, etat = CASE WHEN $5 THEN 'validee' ELSE etat END, \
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
        } else if valide_1.is_none() {
            // Note de la direction : une seule validation, celle d'une autre personne détenant `budget.voter`.
            sqlx::query(
                "UPDATE ent_cg_note_frais SET valide_1_par_user_id = $3, valide_1_le = $4, etat = 'validee', etape_attendue = NULL, maj_le = $4 \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else {
            sqlx::query(
                "UPDATE ent_cg_note_frais SET valide_2_par_user_id = $3, valide_2_le = $4, etat = 'validee', etape_attendue = NULL, maj_le = $4 \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(&mut tx, etab, id, &etape, "valide", actor, None, maintenant).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_validee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Refuse (définitif) ou renvoie « à compléter » une note soumise, par le détenteur du droit de l'étape ; motif obligatoire.
    pub async fn cg_decider_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        renvoyer: bool,
        b: &DecisionNoteFraisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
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
        let (agent, etat, etape, ..) = note_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "soumise" {
            return Err(conflit("seule une note soumise se refuse ou se renvoie"));
        }
        let etape = etape.unwrap_or_else(|| "responsable".into());
        let droit = if etape == "direction" {
            Action::BudgetVoter
        } else {
            Action::AchatsValider
        };
        if !self.note_a_droit(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        if crate::individu::meme_individu(&mut tx, etab, agent, actor).await? {
            return Err(conflit(
                "personne ne décide de sa propre note de frais (R-CG23)",
            ));
        }
        let (nouvel_etat, decision, nom) = if renvoyer {
            ("a_completer", "a_completer", "note_frais_a_completer")
        } else {
            ("refusee", "refuse", "note_frais_refusee")
        };
        sqlx::query("UPDATE ent_cg_note_frais SET etat = $3, motif_decision = $4, etape_attendue = NULL, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(nouvel_etat)
            .bind(&motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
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
        geste(&mut tx, etab, actor, nom, Some(id), None, maintenant).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule une note (motif obligatoire) : son agent tant qu'elle n'est pas validée ; un valideur ou le comptable avant sa comptabilisation.
    pub async fn cg_annuler_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionNoteFraisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::ComptabiliteSaisir,
                Action::ComptabiliteValider,
            ],
        )
        .await?;
        let motif = motif_requis(&b.motif)?;
        let valideur = self
            .note_a_droit(etab, actor, role, Action::AchatsValider)
            .await?
            || self.note_est_comptable(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (agent, etat, ..) = note_verrouillee(&mut tx, etab, entite, id).await?;
        let autorise = (agent == actor
            && ["brouillon", "a_completer", "soumise"].contains(&etat.as_str()))
            || (valideur && ["soumise", "validee"].contains(&etat.as_str()));
        if !autorise {
            return if agent == actor || valideur {
                Err(conflit("cette note ne s'annule plus à ce stade"))
            } else {
                Err(EntDbError::Forbidden)
            };
        }
        sqlx::query("UPDATE ent_cg_note_frais SET etat = 'annulee', annulee_motif = $3, etape_attendue = NULL, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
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
            "note_frais_annulee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Comptabilise une note validée (`comptabilite.saisir`) : tiers « personnel » de l'agent, écriture d'achat validée dans la foulée.
    pub async fn cg_comptabiliser_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        if !self.note_est_comptable(etab, actor, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (agent, etat, ..) = note_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "validee" {
            return Err(conflit("seule une note validée se comptabilise"));
        }
        if crate::individu::meme_individu(&mut tx, etab, agent, actor).await? {
            return Err(conflit(
                "personne ne comptabilise sa propre note de frais (R-CG23)",
            ));
        }
        let n = note_dto(&mut tx, etab, id).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let regime: String = sqlx::query_scalar(
            "SELECT tva_regime FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let recuperable = regime == "recuperable";
        let tiers = tiers_agent(&mut tx, etab, entite, agent, maintenant).await?;
        assurer_schema(&mut tx, etab, entite, "note_frais", maintenant).await?;
        let lignes = lignes_de(&mut tx, etab, id).await?;
        let mut imp: Vec<ImputationFait> = Vec::new();
        let (mut ttc, mut tva_tot) = (0i64, 0i64);
        for l in &lignes {
            ttc += l.montant_ttc_centimes;
            tva_tot += l.montant_tva_centimes;
            imp.push(ImputationFait {
                role: "ht".into(),
                montant_centimes: base_engagement(
                    if recuperable {
                        "recuperable"
                    } else {
                        "non_recuperable"
                    },
                    l.montant_ht_centimes,
                    l.montant_tva_centimes,
                ),
                compte_numero: Some(l.compte_numero.clone()),
                tiers_id: None,
            });
        }
        if recuperable && tva_tot > 0 {
            imp.push(ImputationFait {
                role: "tva".into(),
                montant_centimes: tva_tot,
                compte_numero: None,
                tiers_id: None,
            });
        }
        imp.push(ImputationFait {
            role: "ttc".into(),
            montant_centimes: ttc,
            compte_numero: None,
            tiers_id: Some(tiers),
        });
        // Dépense d'un exercice clos ou antérieur au premier exercice : l'écriture est datée du jour, la pièce garde sa date.
        let date_piece = lignes
            .iter()
            .map(|l| l.date_depense)
            .max()
            .unwrap_or(jour)
            .min(jour);
        let date_fait = match date_et_exercice(&mut tx, etab, entite, date_piece).await {
            Ok(_) => date_piece,
            Err(_) => jour,
        };
        let fait = FaitComptable {
            type_fait: "note_frais".into(),
            fait_id: id,
            version: 1,
            date_fait,
            date_piece: Some(date_piece),
            piece_ref: Some(n.numero.clone()),
            libelle: format!("Note de frais {} {}", n.numero, n.objet)
                .chars()
                .take(200)
                .collect(),
            journal_code: None,
            parallele: false,
            imputations: imp,
        };
        let e = self
            .cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
            .await?;
        valider_une(&mut tx, etab, actor, e.id, maintenant).await?;
        sqlx::query(
            "UPDATE ent_cg_note_frais SET etat = 'comptabilisee', tiers_id = $3, ecriture_id = $4, comptabilisee_par_user_id = $5, comptabilisee_le = $6, maj_le = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(tiers)
        .bind(e.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            id,
            "comptabilisation",
            "comptabilisee",
            actor,
            None,
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_comptabilisee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Constate le remboursement d'une note comptabilisée (`paiements_fournisseurs.valider`) : écriture de banque, note « payée ».
    pub async fn cg_regler_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ReglerNoteFraisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider])
            .await?;
        if b.moyen != "virement" && b.moyen != "cheque" {
            return Err(refus("moyen de règlement : virement ou chèque"));
        }
        let reference = texte_opt(&b.reference, 80, "référence : 80 caractères au plus")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (agent, etat, ..) = note_verrouillee(&mut tx, etab, entite, id).await?;
        if etat != "comptabilisee" {
            return Err(conflit("seule une note comptabilisée se règle"));
        }
        if crate::individu::meme_individu(&mut tx, etab, agent, actor).await? {
            return Err(conflit(
                "personne ne règle sa propre note de frais (R-CG23)",
            ));
        }
        let n = note_dto(&mut tx, etab, id).await?;
        let tiers: Uuid = sqlx::query_scalar(
            "SELECT tiers_id FROM ent_cg_note_frais WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        assurer_schema(&mut tx, etab, entite, "reglement_note_frais", maintenant).await?;
        let fait = FaitComptable {
            type_fait: "reglement_note_frais".into(),
            fait_id: id,
            version: 1,
            date_fait: jour,
            date_piece: Some(jour),
            piece_ref: Some(n.numero.clone()),
            libelle: format!("Remboursement {}", n.numero),
            journal_code: None,
            parallele: false,
            imputations: vec![ImputationFait {
                role: "montant".into(),
                montant_centimes: n.total_ttc_centimes,
                compte_numero: None,
                tiers_id: Some(tiers),
            }],
        };
        let e = self
            .cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
            .await?;
        valider_une(&mut tx, etab, actor, e.id, maintenant).await?;
        sqlx::query(
            "INSERT INTO ent_cg_note_frais_reglement (id, etablissement_id, note_id, moyen, montant_centimes, date_reglement, reference, ecriture_id, \
                regle_par_user_id, regle_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&b.moyen)
        .bind(n.total_ttc_centimes)
        .bind(jour)
        .bind(reference)
        .bind(e.id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_cg_note_frais SET etat = 'payee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            id,
            "reglement",
            "reglee",
            actor,
            None,
            maintenant,
        )
        .await?;
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_reglee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Lecture ──

    /// Notes visibles selon la portée : les siennes (défaut), à valider (à son étape), à comptabiliser, à régler, ou toutes (valideur,
    /// comptable). Une note d'un autre agent n'apparaît jamais hors de ces portées (R-CG54).
    pub async fn cg_notes_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreNotesFrais,
    ) -> Result<Vec<NoteFraisDto>, EntDbError> {
        let portee = f.portee.as_deref().unwrap_or("mes");
        let valideur = self
            .note_a_droit(etab, actor, role, Action::AchatsValider)
            .await?;
        let direction = self
            .note_a_droit(etab, actor, role, Action::BudgetVoter)
            .await?;
        let comptable = self.note_est_comptable(etab, actor, role).await?;
        let regleur = self
            .note_a_droit(etab, actor, role, Action::PaiementsFournisseursValider)
            .await?;
        let (clause, ok): (&str, bool) = match portee {
            "mes" => ("n.agent_user_id = $2", self.note_a_droit(etab, actor, role, Action::AchatsDemander).await?),
            "a_valider" => (
                "n.etat = 'soumise' AND n.agent_user_id <> $2 AND ((n.etape_attendue = 'responsable' AND $3) OR (n.etape_attendue = 'direction' AND $4 AND n.valide_1_par_user_id IS DISTINCT FROM $2))",
                valideur || direction,
            ),
            "a_comptabiliser" => ("n.etat = 'validee' AND n.agent_user_id <> $2", comptable),
            "a_regler" => ("n.etat = 'comptabilisee' AND n.agent_user_id <> $2", regleur),
            "toutes" => ("n.etat <> 'brouillon'", valideur || comptable),
            _ => return Err(refus("portée inconnue")),
        };
        if !ok {
            return Err(EntDbError::Forbidden);
        }
        if let Some(e) = &f.etat {
            if ![
                "brouillon",
                "soumise",
                "a_completer",
                "validee",
                "refusee",
                "comptabilisee",
                "payee",
                "annulee",
            ]
            .contains(&e.as_str())
            {
                return Err(refus("état inconnu"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l: Vec<NoteBrute> = sqlx::query_as(&format!(
            "{SELECT_NOTE} WHERE n.etablissement_id = $1 AND n.entite_id = $5 AND ({clause}) AND ($6::TEXT IS NULL OR n.etat = $6) ORDER BY n.cree_le DESC, n.id LIMIT 500"
        ))
        .bind(etab)
        .bind(actor)
        .bind(valideur)
        .bind(direction)
        .bind(entite)
        .bind(f.etat.as_deref())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(NoteFraisDto::from).collect())
    }

    /// Détail d'une note : son agent, le valideur, le comptable, ou la direction à son étape ; toute consultation par un autre que
    /// l'agent est journalisée (CGA-281).
    pub async fn cg_note_frais_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<NoteFraisDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::BudgetVoter,
                Action::ComptabiliteSaisir,
                Action::ComptabiliteValider,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let valideur = self
            .note_a_droit(etab, actor, role, Action::AchatsValider)
            .await?;
        let direction = self
            .note_a_droit(etab, actor, role, Action::BudgetVoter)
            .await?;
        let comptable = self.note_est_comptable(etab, actor, role).await?;
        let regleur = self
            .note_a_droit(etab, actor, role, Action::PaiementsFournisseursValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let n = note_dto(&mut tx, etab, id).await?;
        // Qui règle ne voit que les notes comptabilisées ou déjà réglées.
        let regleur = regleur && matches!(n.etat.as_str(), "comptabilisee" | "payee");
        let a_son_etape = direction
            && (n.etape_attendue.as_deref() == Some("direction")
                || n.valide_2_par_user_id == Some(actor)
                || n.valide_1_par_user_id == Some(actor));
        // Le brouillon d'un agent n'est visible que de lui (R-CG54) : il n'a pas été soumis.
        if n.agent_user_id != actor
            && (n.etat == "brouillon" || !(valideur || comptable || regleur || a_son_etape))
        {
            // Même réponse qu'une note inexistante : on ne révèle pas l'existence d'une note à qui n'y a pas droit.
            return Err(introuvable());
        }
        if n.agent_user_id != actor {
            geste(
                &mut tx,
                etab,
                actor,
                "note_frais_consultee",
                Some(id),
                None,
                maintenant,
            )
            .await?;
        }
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let d = detail(&mut tx, etab, entite, id, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Totaux par personne (R-CG54) : la direction et la comptabilité voient des montants, jamais le détail des notes. Notes soumises
    /// et suivantes, hors refusées et annulées.
    pub async fn cg_notes_frais_totaux_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<TotalNotesFraisAgentDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::BudgetVoter,
                Action::AchatsValider,
                Action::ComptabiliteLire,
                Action::ComptabiliteSaisir,
                Action::ComptabiliteValider,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT agent_user_id, count(*), sum(total_ttc_centimes)::BIGINT FROM ent_cg_note_frais \
              WHERE etablissement_id = $1 AND entite_id = $2 AND etat IN ('soumise', 'validee', 'comptabilisee', 'payee') \
              GROUP BY agent_user_id ORDER BY 3 DESC, 1 LIMIT 500",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| TotalNotesFraisAgentDto {
                agent_user_id: r.0,
                nb_notes: r.1,
                total_ttc_centimes: r.2,
            })
            .collect())
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn decomposition_ttc_tva() {
        assert_eq!(decomposer_ttc(12_000, 2000), (10_000, 2_000));
        assert_eq!(decomposer_ttc(1_000, 0), (1_000, 0));
        assert_eq!(decomposer_ttc(1_100, 1000), (1_000, 100));
        let (ht, tva) = decomposer_ttc(1_234, 550);
        assert_eq!(ht + tva, 1_234);
    }

    #[test]
    fn bareme_par_tranches_continu_et_croissant() {
        // 5 CV 2025 : 0,636 € jusqu'à 5 000 km, 0,357 € + 1 395 € jusqu'à 20 000 km, 0,427 € au-delà.
        let f = |d| indemnite_cumulee(d, 5000, 20000, 636, 357, 139_500, 427);
        assert_eq!(f(100), 6_360);
        assert_eq!(f(5000), 318_000);
        assert_eq!(
            (5000 * 357 + 5) / 10 + 139_500,
            318_000,
            "continuité à la première borne"
        );
        assert!(f(5001) > f(5000) && f(20001) > f(20000));
        assert_eq!(f(0), 0);
    }
}
