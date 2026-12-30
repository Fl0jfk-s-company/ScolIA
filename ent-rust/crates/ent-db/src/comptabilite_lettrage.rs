//! Socle 48 (comptabilité), lot CG9b : **lettrage**, **rapprochement avec la balance du cabinet**, **dossier de révision** (migration 2990).
//!
//! - Lettrage manuel (`comptabilite.saisir`) : des lignes **validées** d'un même compte et d'un même tiers, non lettrées, dont le total
//!   débit égale le total crédit. Un lot garde son code (jamais réutilisé), son auteur, son mode ; le **délettrage** (`comptabilite.valider`,
//!   motif obligatoire) ne touche que les colonnes de lettrage des lignes : aucune écriture validée n'est modifiée.
//! - Lettrage automatique : règle de la **pièce** (toutes les lignes d'une même pièce s'équilibrent) puis règle du **montant** (un débit
//!   et un crédit égaux, le plus ancien d'abord). Sans `appliquer`, le serveur propose seulement.
//! - Balance du cabinet : import (lignes ou texte CSV), contrôle d'équilibre, empreinte, écart compte par compte avec la balance de
//!   ScolIA à la date de la balance, justification des écarts, annulation motivée.
//! - Dossier de révision : par compte, nombre de lignes, solde, lignes sans pièce, lignes non lettrées, écart avec le cabinet ; statut
//!   `a_revoir` → `prepare` (une personne) → `revu` (une **autre** personne, R-CG23, compte inchangé depuis la préparation).
//!
//! Aucun nom de famille : un tiers se désigne par son numéro ; le nom d'un tiers famille n'est donné qu'avec `facturation.lire`.

use crate::comptabilite_cloture::DATE_COMPTABLE;
use crate::comptabilite::{compte_par_numero, compteur_suivant, entite_id};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap, HashSet};
use uuid::Uuid;

// ───────────────────────── Fonctions pures ─────────────────────────

/// Code de lettrage : 1 → `A`, 26 → `Z`, 27 → `AA`… (jamais réutilisé dans l'entité).
pub fn code_lettrage(mut n: i64) -> String {
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

/// Ligne candidate au lettrage automatique.
#[derive(Clone, Debug)]
pub struct Candidate {
    pub piece: Option<String>,
    pub debit: i64,
    pub credit: i64,
}

/// Propose des lots parmi des lignes non lettrées **d'un même compte et d'un même tiers**, triées de la plus ancienne à la plus récente.
/// Règle `piece` d'abord (une pièce dont le débit égale le crédit), puis règle `montant` (un débit, un crédit égal, le plus ancien).
/// Retourne (règle, indices).
pub fn proposer_lots(l: &[Candidate]) -> Vec<(&'static str, Vec<usize>)> {
    let mut pris = vec![false; l.len()];
    let mut lots = Vec::new();
    let mut par_piece: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, c) in l.iter().enumerate() {
        if let Some(p) = c.piece.as_deref().filter(|p| !p.trim().is_empty()) {
            par_piece.entry(p).or_default().push(i);
        }
    }
    for idx in par_piece.values() {
        let (d, c): (i64, i64) = idx
            .iter()
            .fold((0, 0), |a, &i| (a.0 + l[i].debit, a.1 + l[i].credit));
        if idx.len() >= 2 && d == c && d > 0 {
            for &i in idx {
                pris[i] = true;
            }
            lots.push(("piece", idx.clone()));
        }
    }
    for i in 0..l.len() {
        if pris[i] || l[i].debit == 0 {
            continue;
        }
        if let Some(j) = (0..l.len()).find(|&j| !pris[j] && l[j].credit == l[i].debit) {
            pris[i] = true;
            pris[j] = true;
            lots.push(("montant", vec![i, j]));
        }
    }
    lots
}

/// Montant en centimes depuis un texte « 1 234,56 » (virgule ou point, espaces et espaces insécables tolérés). Vide : 0.
pub fn centimes_depuis_texte(t: &str) -> Option<i64> {
    let t: String = t
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\u{202f}')
        .collect();
    if t.is_empty() {
        return Some(0);
    }
    let t = t.replace(',', ".");
    let (ent, dec) = match t.split_once('.') {
        Some((e, d)) => (e, d),
        None => (t.as_str(), ""),
    };
    if dec.len() > 2
        || ent.is_empty() && dec.is_empty()
        || !ent.bytes().all(|b| b.is_ascii_digit())
        || !dec.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let e: i64 = if ent.is_empty() { 0 } else { ent.parse().ok()? };
    let d: i64 = format!("{dec:0<2}").parse().ok()?;
    e.checked_mul(100)?.checked_add(d)
}

/// Lit le texte d'une balance : `compte;libellé;débit;crédit` (`;` ou tabulation), en-tête facultatif. Erreur : numéro de ligne.
pub fn lire_csv_balance(csv: &str) -> Result<Vec<LigneBalanceCabinetBody>, String> {
    let mut v = Vec::new();
    for (n, ligne) in csv.lines().enumerate() {
        let ligne = ligne.trim_start_matches('\u{feff}');
        if ligne.trim().is_empty() {
            continue;
        }
        let sep = if ligne.contains(';') { ';' } else { '\t' };
        let c: Vec<&str> = ligne.split(sep).map(str::trim).collect();
        if c.len() < 3 {
            return Err(format!(
                "ligne {} : compte, libellé, débit, crédit attendus",
                n + 1
            ));
        }
        let (compte, lib, debit, credit) = if c.len() == 3 {
            (c[0], "", c[1], c[2])
        } else {
            (c[0], c[1], c[2], c[3])
        };
        if !compte.bytes().all(|b| b.is_ascii_digit()) {
            if v.is_empty() {
                continue; // en-tête
            }
            return Err(format!("ligne {} : numéro de compte invalide", n + 1));
        }
        let (Some(d), Some(cr)) = (centimes_depuis_texte(debit), centimes_depuis_texte(credit))
        else {
            return Err(format!("ligne {} : montant invalide", n + 1));
        };
        v.push(LigneBalanceCabinetBody {
            compte_numero: compte.to_string(),
            libelle: (!lib.is_empty()).then(|| lib.to_string()),
            debit_centimes: d,
            credit_centimes: cr,
        });
    }
    Ok(v)
}

fn empreinte_balance(date: NaiveDate, l: &[LigneBalanceCabinetBody]) -> String {
    let mut tri: Vec<&LigneBalanceCabinetBody> = l.iter().collect();
    tri.sort_by(|a, b| a.compte_numero.cmp(&b.compte_numero));
    let mut h = Sha256::new();
    h.update(date.to_string().as_bytes());
    for x in tri {
        h.update(
            format!(
                "|{}:{}:{}",
                x.compte_numero, x.debit_centimes, x.credit_centimes
            )
            .as_bytes(),
        );
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Statut d'un compte : concordant, écart, absent de ScolIA ou absent du cabinet.
pub fn statut_ecart(cabinet: Option<i64>, scolia: Option<i64>) -> (&'static str, i64) {
    let (c, s) = (cabinet.unwrap_or(0), scolia.unwrap_or(0));
    let ecart = s - c;
    if ecart == 0 {
        return ("concordant", 0);
    }
    match (cabinet.is_some(), scolia.is_some()) {
        (true, false) => ("absent_scolia", ecart),
        (false, true) => ("absent_cabinet", ecart),
        _ => ("ecart", ecart),
    }
}

// ───────────────────────── Accès base ─────────────────────────

/// Verrou partagé des exercices jusqu'à la fin de la transaction : la clôture (`FOR UPDATE`) attend le lettrage en cours, et
/// réciproquement ; l'état « clos » se teste ensuite sans course. À prendre **avant** tout verrou de ligne ou de lot.
async fn verrouiller_exercices(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 ORDER BY id FOR SHARE")
        .bind(etab)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(())
}

#[derive(sqlx::FromRow)]
struct LigneBrute {
    ligne_id: Uuid,
    ecriture_id: Uuid,
    ecriture_numero: Option<i64>,
    journal_code: String,
    date_ecriture: NaiveDate,
    piece_ref: Option<String>,
    libelle: Option<String>,
    compte_id: Uuid,
    compte_numero: String,
    tiers_id: Option<Uuid>,
    tiers_numero: Option<String>,
    tiers_nom: Option<String>,
    debit_centimes: i64,
    credit_centimes: i64,
    echeance: Option<NaiveDate>,
    lettrage_code: Option<String>,
    etat: String,
    entite_id: Uuid,
    lettrable: bool,
}

const SELECT_LIGNES: &str = "SELECT l.id AS ligne_id, e.id AS ecriture_id, e.numero AS ecriture_numero, j.code AS journal_code, \
        e.date_ecriture, e.piece_ref, COALESCE(l.libelle, e.libelle) AS libelle, l.compte_id, c.numero AS compte_numero, l.tiers_id, \
        t.numero AS tiers_numero, CASE WHEN $NOM THEN fc.libelle_facturation END AS tiers_nom, l.debit_centimes, l.credit_centimes, \
        l.echeance, l.lettrage_code, e.etat, e.entite_id, (c.nature = 'tiers_collectif' OR c.classe = 4) AS lettrable \
     FROM ent_cg_ecriture_ligne l \
     JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
     JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
     JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
     LEFT JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
     LEFT JOIN ent_fin_compte fc ON fc.etablissement_id = t.etablissement_id AND fc.id = t.fin_compte_id";

fn sql_lignes(nom: bool, suite: &str) -> String {
    format!(
        "{} {suite}",
        SELECT_LIGNES.replace("$NOM", if nom { "true" } else { "false" })
    )
}

fn ligne_dto(r: LigneBrute) -> LigneLettrableDto {
    LigneLettrableDto {
        ligne_id: r.ligne_id,
        ecriture_id: r.ecriture_id,
        ecriture_numero: r.ecriture_numero,
        journal_code: r.journal_code,
        date_ecriture: r.date_ecriture,
        piece_ref: r.piece_ref,
        libelle: r.libelle,
        compte_numero: r.compte_numero,
        tiers_numero: r.tiers_numero,
        tiers_nom: r.tiers_nom,
        debit_centimes: r.debit_centimes,
        credit_centimes: r.credit_centimes,
        echeance: r.echeance,
        lettrage_code: r.lettrage_code,
    }
}

type LotBrut = (
    Uuid,
    String,
    String,
    Option<String>,
    String,
    Option<String>,
    i32,
    i64,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
);

const SELECT_LOTS: &str = "SELECT g.id, g.code, c.numero, t.numero, g.mode, g.regle, g.nb_lignes, g.montant_centimes, g.lettre_le, g.delettre_le, \
        g.delettre_motif FROM ent_cg_lettrage g \
     JOIN ent_cg_compte c ON c.etablissement_id = g.etablissement_id AND c.id = g.compte_id \
     LEFT JOIN ent_cg_tiers t ON t.etablissement_id = g.etablissement_id AND t.id = g.tiers_id";

fn lot_dto(r: LotBrut) -> LettrageDto {
    LettrageDto {
        id: r.0,
        code: r.1,
        compte_numero: r.2,
        tiers_numero: r.3,
        mode: r.4,
        regle: r.5,
        nb_lignes: r.6,
        montant_centimes: r.7,
        lettre_le: r.8,
        delettre_le: r.9,
        delettre_motif: r.10,
    }
}

/// Crée le lot et pose le code sur les lignes (déjà verrouillées et contrôlées par l'appelant).
#[allow(clippy::too_many_arguments)]
async fn poser_lot(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    compte: Uuid,
    tiers: Option<Uuid>,
    lignes: &[Uuid],
    montant: i64,
    mode: &str,
    regle: Option<&str>,
    actor: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<LettrageDto, EntDbError> {
    let n = compteur_suivant(conn, etab, entite, "lettrage").await?;
    let code = code_lettrage(n);
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_lettrage (id, etablissement_id, entite_id, compte_id, tiers_id, code, mode, regle, nb_lignes, montant_centimes, \
            lettre_par_user_id, lettre_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(compte)
    .bind(tiers)
    .bind(&code)
    .bind(mode)
    .bind(regle)
    .bind(lignes.len() as i32)
    .bind(montant)
    .bind(actor)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    for l in lignes {
        sqlx::query("INSERT INTO ent_cg_lettrage_ligne (etablissement_id, lettrage_id, ligne_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(id)
            .bind(l)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    let n = sqlx::query(
        "UPDATE ent_cg_ecriture_ligne SET lettrage_code = $3, lettre_le = $4 WHERE etablissement_id = $1 AND id = ANY($2) AND lettrage_code IS NULL",
    )
    .bind(etab)
    .bind(lignes)
    .bind(&code)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?
    .rows_affected();
    if n as usize != lignes.len() {
        return Err(conflit("une ligne vient d'être lettrée par ailleurs"));
    }
    let r: LotBrut = sqlx::query_as(&format!(
        "{SELECT_LOTS} WHERE g.etablissement_id = $1 AND g.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(lot_dto(r))
}

impl PgEnt {
    async fn cg_voit_noms(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<bool, EntDbError> {
        Ok(self
            .a_action_etablissement(etab, actor, role, Action::FacturationLire)
            .await?
            || self
                .a_action_etablissement(etab, actor, role, Action::FacturationGerer)
                .await?)
    }

    /// Lignes d'un compte (`comptabilite.lire`) : `non_lettrees` (défaut), `lettrees` ou `toutes`, éventuellement d'un seul tiers.
    pub async fn cg_lignes_lettrables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte_numero: &str,
        tiers_numero: Option<&str>,
        etat: &str,
    ) -> Result<Vec<LigneLettrableDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        if !matches!(etat, "non_lettrees" | "lettrees" | "toutes") {
            return Err(refus(
                "état de lettrage inconnu (non_lettrees, lettrees, toutes)",
            ));
        }
        let nom = self.cg_voit_noms(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<LigneBrute> = sqlx::query_as(&sql_lignes(
            nom,
            "WHERE l.etablissement_id = $1 AND c.numero = $2 AND e.etat = 'validee' AND ($3::TEXT IS NULL OR t.numero = $3) \
                AND (($4 = 'non_lettrees' AND l.lettrage_code IS NULL) OR ($4 = 'lettrees' AND l.lettrage_code IS NOT NULL) OR $4 = 'toutes') \
              ORDER BY e.date_ecriture, e.numero, l.ordre LIMIT 2000",
        ))
        .bind(etab)
        .bind(compte_numero)
        .bind(tiers_numero)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(ligne_dto).collect())
    }

    /// Lots de lettrage (`comptabilite.lire`), du plus récent au plus ancien ; les lots délettrés n'y figurent qu'à la demande.
    pub async fn cg_lettrages_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte_numero: Option<&str>,
        avec_delettres: bool,
    ) -> Result<Vec<LettrageDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows: Vec<LotBrut> = sqlx::query_as(&format!(
            "{SELECT_LOTS} WHERE g.etablissement_id = $1 AND ($2::TEXT IS NULL OR c.numero = $2) AND ($3 OR g.delettre_le IS NULL) \
              ORDER BY g.lettre_le DESC, g.code DESC LIMIT 1000"
        ))
        .bind(etab)
        .bind(compte_numero)
        .bind(avec_delettres)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.into_iter().map(lot_dto).collect())
    }

    /// Lettrage manuel (`comptabilite.saisir`) : lignes validées, non lettrées, d'un même compte lettrable et d'un même tiers, équilibrées.
    pub async fn cg_lettrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &LettrerBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LettrageDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let ids: Vec<Uuid> = b
            .ligne_ids
            .iter()
            .copied()
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if ids.len() != b.ligne_ids.len() {
            return Err(refus("une ligne n'est citée qu'une fois"));
        }
        if !(2..=500).contains(&ids.len()) {
            return Err(refus("un lettrage réunit de 2 à 500 lignes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller_exercices(&mut tx, etab).await?;
        let rows: Vec<LigneBrute> = sqlx::query_as(&sql_lignes(
            false,
            "WHERE l.etablissement_id = $1 AND l.id = ANY($2) ORDER BY l.id FOR UPDATE OF l",
        ))
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if rows.len() != ids.len() {
            return Err(refus("ligne inconnue"));
        }
        let (compte, tiers, entite) = (rows[0].compte_id, rows[0].tiers_id, rows[0].entite_id);
        let close: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_exercice x ON x.etablissement_id = e.etablissement_id AND x.id = e.exercice_id AND x.etat = 'clos' \
              WHERE l.etablissement_id = $1 AND l.id = ANY($2))",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if close {
            return Err(conflit(
                "exercice clos : lettrer la ligne d'à-nouveaux de l'exercice suivant",
            ));
        }
        if rows.iter().any(|r| r.etat != "validee") {
            return Err(refus("seules les lignes d'écritures validées se lettrent"));
        }
        if rows
            .iter()
            .any(|r| r.compte_id != compte || r.tiers_id != tiers || r.entite_id != entite)
        {
            return Err(refus(
                "les lignes doivent relever du même compte et du même tiers",
            ));
        }
        if !rows[0].lettrable {
            return Err(refus(
                "ce compte ne se lettre pas (comptes de tiers et de classe 4 seulement)",
            ));
        }
        if rows.iter().any(|r| r.lettrage_code.is_some()) {
            return Err(conflit(
                "une des lignes est déjà lettrée : la délettrer d'abord",
            ));
        }
        let (d, c): (i64, i64) = rows.iter().fold((0, 0), |a, r| {
            (a.0 + r.debit_centimes, a.1 + r.credit_centimes)
        });
        if d != c {
            return Err(refus(
                "lettrage déséquilibré : le total des débits doit égaler le total des crédits",
            ));
        }
        let lot = poser_lot(
            &mut tx, etab, entite, compte, tiers, &ids, d, "manuel", None, actor, maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(lot)
    }

    /// Délettrage (`comptabilite.valider`, motif obligatoire) : les lignes redeviennent non lettrées, le lot reste tracé.
    pub async fn cg_delettrer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lot: Uuid,
        b: &DelettrerBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LettrageDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let motif = b.motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(refus(
                "motif du délettrage obligatoire (3 à 300 caractères)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller_exercices(&mut tx, etab).await?;
        let r: Option<(String, Option<DateTime<Utc>>)> =
            sqlx::query_as("SELECT code, delettre_le FROM ent_cg_lettrage WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(lot)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let Some((code, deja)) = r else {
            return Err(refus("lettrage inconnu"));
        };
        if deja.is_some() {
            return Err(conflit("lettrage déjà délettré"));
        }
        // Un lot entièrement dans des exercices clos reste lettré : ses lignes n'ont pas été reportées à nouveau.
        let ouvert: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_lettrage_ligne m \
               JOIN ent_cg_ecriture_ligne l ON l.etablissement_id = m.etablissement_id AND l.id = m.ligne_id \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_exercice x ON x.etablissement_id = e.etablissement_id AND x.id = e.exercice_id AND x.etat <> 'clos' \
              WHERE m.etablissement_id = $1 AND m.lettrage_id = $2)",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ouvert {
            return Err(conflit("exercice clos : ce lettrage ne se défait plus"));
        }
        sqlx::query(
            "UPDATE ent_cg_ecriture_ligne SET lettrage_code = NULL, lettre_le = NULL WHERE etablissement_id = $1 AND lettrage_code = $2 \
               AND id IN (SELECT ligne_id FROM ent_cg_lettrage_ligne WHERE etablissement_id = $1 AND lettrage_id = $3)",
        )
        .bind(etab)
        .bind(&code)
        .bind(lot)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_cg_lettrage SET delettre_le = $3, delettre_par_user_id = $4, delettre_motif = $5 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(lot)
        .bind(maintenant)
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r: LotBrut = sqlx::query_as(&format!(
            "{SELECT_LOTS} WHERE g.etablissement_id = $1 AND g.id = $2"
        ))
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lot_dto(r))
    }

    /// Lettrage automatique (`comptabilite.saisir`) : propose, puis applique si `appliquer`.
    pub async fn cg_lettrage_auto_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &LettrageAutoBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RapportLettrageAutoDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        verrouiller_exercices(&mut tx, etab).await?;
        let rows: Vec<LigneBrute> = sqlx::query_as(&sql_lignes(
            false,
            "WHERE l.etablissement_id = $1 AND e.etat = 'validee' AND l.lettrage_code IS NULL \
                AND (c.nature = 'tiers_collectif' OR c.classe = 4) AND ($2::TEXT IS NULL OR c.numero = $2) \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_exercice x WHERE x.etablissement_id = e.etablissement_id \
                                   AND x.id = e.exercice_id AND x.etat = 'clos') \
              ORDER BY l.compte_id, l.tiers_id NULLS FIRST, e.date_ecriture, e.numero, l.ordre LIMIT 20000 FOR UPDATE OF l",
        ))
        .bind(etab)
        .bind(b.compte_numero.as_deref())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut groupes: BTreeMap<(Uuid, Option<Uuid>), Vec<LigneBrute>> = BTreeMap::new();
        for r in rows {
            groupes
                .entry((r.compte_id, r.tiers_id))
                .or_default()
                .push(r);
        }
        let mut propositions = Vec::new();
        let mut lettrages = Vec::new();
        for ((compte, tiers), lignes) in groupes {
            let cand: Vec<Candidate> = lignes
                .iter()
                .map(|r| Candidate {
                    piece: r.piece_ref.clone(),
                    debit: r.debit_centimes,
                    credit: r.credit_centimes,
                })
                .collect();
            for (regle, idx) in proposer_lots(&cand) {
                let ids: Vec<Uuid> = idx.iter().map(|&i| lignes[i].ligne_id).collect();
                let montant: i64 = idx.iter().map(|&i| lignes[i].debit_centimes).sum();
                propositions.push(PropositionLettrageDto {
                    compte_numero: lignes[0].compte_numero.clone(),
                    tiers_numero: lignes[0].tiers_numero.clone(),
                    regle: regle.into(),
                    ligne_ids: ids.clone(),
                    montant_centimes: montant,
                });
                if b.appliquer {
                    let lot = poser_lot(
                        &mut tx,
                        etab,
                        lignes[0].entite_id,
                        compte,
                        tiers,
                        &ids,
                        montant,
                        "automatique",
                        Some(regle),
                        actor,
                        maintenant,
                    )
                    .await?;
                    lettrages.push(lot);
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportLettrageAutoDto {
            appliquee: b.appliquer,
            propositions,
            lettrages,
        })
    }

    // ───────────────────────── Balance du cabinet ─────────────────────────

    /// Importe la balance du cabinet (`comptabilite.valider`) : équilibrée, comptes distincts, même fichier refusé deux fois.
    pub async fn cg_importer_balance_cabinet_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ImporterBalanceCabinetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BalanceCabinetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let source = b.source.trim();
        if source.is_empty() || source.chars().count() > 120 {
            return Err(refus("source de la balance de 1 à 120 caractères (par exemple « Cabinet, balance de septembre »)"));
        }
        let lignes = match (&b.csv, b.lignes.is_empty()) {
            (Some(_), false) => return Err(refus("fournir soit `csv`, soit `lignes`")),
            (Some(t), true) => lire_csv_balance(t).map_err(|_| {
                refus(
                    "fichier de balance illisible (compte;libellé;débit;crédit, montants en euros)",
                )
            })?,
            (None, _) => b.lignes.clone(),
        };
        if lignes.is_empty() || lignes.len() > 2000 {
            return Err(refus("une balance compte de 1 à 2 000 comptes"));
        }
        let mut vus = HashSet::new();
        for l in &lignes {
            if !(2..=10).contains(&l.compte_numero.len())
                || !l.compte_numero.bytes().all(|c| c.is_ascii_digit())
                || l.compte_numero.starts_with('0')
            {
                return Err(refus("numéro de compte invalide dans la balance"));
            }
            if l.debit_centimes < 0
                || l.credit_centimes < 0
                || (l.debit_centimes > 0 && l.credit_centimes > 0)
            {
                return Err(refus(
                    "un compte porte un solde débiteur ou créditeur, pas les deux",
                ));
            }
            if l.libelle
                .as_deref()
                .is_some_and(|x| x.chars().count() > 160)
            {
                return Err(refus("libellé de compte de 160 caractères au plus"));
            }
            if !vus.insert(l.compte_numero.clone()) {
                return Err(refus("un compte ne figure qu'une fois dans la balance"));
            }
        }
        let (d, c): (i64, i64) = lignes.iter().fold((0, 0), |a, l| {
            (a.0 + l.debit_centimes, a.1 + l.credit_centimes)
        });
        if d != c {
            return Err(refus(
                "balance du cabinet déséquilibrée : débits et crédits doivent être égaux",
            ));
        }
        let empreinte = empreinte_balance(b.date_balance, &lignes);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let ex: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT du FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.exercice_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ex.is_none() {
            return Err(refus("exercice inconnu"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_balance_cabinet (id, etablissement_id, entite_id, exercice_id, date_balance, source, empreinte, nb_comptes, \
                importee_par_user_id, importee_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(b.exercice_id)
        .bind(b.date_balance)
        .bind(source)
        .bind(&empreinte)
        .bind(lignes.len() as i32)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("cette balance est déjà importée pour cette date"),
            _ => db(e),
        })?;
        for l in &lignes {
            sqlx::query(
                "INSERT INTO ent_cg_balance_cabinet_ligne (id, etablissement_id, balance_id, compte_numero, libelle, debit_centimes, credit_centimes) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(&l.compte_numero)
            .bind(l.libelle.as_deref().map(str::trim).filter(|x| !x.is_empty()))
            .bind(l.debit_centimes)
            .bind(l.credit_centimes)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let r = balance_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Balances importées d'un exercice (`comptabilite.lire`), les annulées comprises.
    pub async fn cg_balances_cabinet_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<Vec<BalanceCabinetDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_balance_cabinet WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY date_balance DESC, importee_le DESC",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for id in ids {
            v.push(balance_dto(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Écarts compte par compte entre une balance du cabinet et celle de ScolIA à la même date (`comptabilite.lire`).
    pub async fn cg_rapprochement_cabinet_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        balance: Uuid,
    ) -> Result<RapprochementCabinetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = rapprochement(&mut tx, etab, balance).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Justifie un écart (`comptabilite.saisir`) : le texte remplace la justification précédente du compte.
    pub async fn cg_justifier_ecart_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        balance: Uuid,
        b: &JustifierEcartBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RapprochementCabinetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let t = b.justification.trim();
        if !(3..=500).contains(&t.chars().count()) {
            return Err(refus("justification de 3 à 500 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let avant = rapprochement(&mut tx, etab, balance).await?;
        if avant.balance.annulee_le.is_some() {
            return Err(conflit("balance annulée"));
        }
        match avant
            .comptes
            .iter()
            .find(|c| c.compte_numero == b.compte_numero)
        {
            Some(c) if c.statut != "concordant" => {}
            Some(_) => return Err(refus("ce compte concorde : rien à justifier")),
            None => return Err(refus("compte absent du rapprochement")),
        }
        sqlx::query(
            "INSERT INTO ent_cg_balance_cabinet_justification (id, etablissement_id, balance_id, compte_numero, texte, par_user_id, le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id, balance_id, compte_numero) DO UPDATE SET texte = EXCLUDED.texte, par_user_id = EXCLUDED.par_user_id, le = EXCLUDED.le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(balance)
        .bind(&b.compte_numero)
        .bind(t)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let r = rapprochement(&mut tx, etab, balance).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Annule un import (`comptabilite.valider`, motif obligatoire) : il reste tracé, hors des contrôles.
    pub async fn cg_annuler_balance_cabinet_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        balance: Uuid,
        b: &AnnulerBalanceCabinetBody,
        maintenant: DateTime<Utc>,
    ) -> Result<BalanceCabinetDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let m = b.motif.trim();
        if !(3..=300).contains(&m.chars().count()) {
            return Err(refus(
                "motif de l'annulation obligatoire (3 à 300 caractères)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cg_balance_cabinet SET annulee_le = $3, annulee_par_user_id = $4, annulee_motif = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND annulee_le IS NULL",
        )
        .bind(etab)
        .bind(balance)
        .bind(maintenant)
        .bind(actor)
        .bind(m)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("balance inconnue ou déjà annulée"));
        }
        let r = balance_dto(&mut tx, etab, balance).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    // ───────────────────────── Dossier de révision ─────────────────────────

    /// Dossier de révision d'un exercice (`comptabilite.lire`) : un compte par ligne, avec pièces, lettrage, écart et visa.
    pub async fn cg_dossier_revision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<DossierRevisionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Prépare un compte (`comptabilite.saisir`) : fige le solde au moment de la préparation.
    pub async fn cg_preparer_revision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerRevisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DossierRevisionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let com = b
            .commentaire
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if com.is_some_and(|c| c.chars().count() > 500) {
            return Err(refus("commentaire de 500 caractères au plus"));
        }
        let exercice = b.exercice_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let compte = compte_par_numero(&mut tx, etab, entite, &b.compte_numero).await?;
        let solde = solde_compte(&mut tx, etab, exercice, compte.0).await?;
        let deja_vise: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_revision_compte WHERE etablissement_id = $1 AND exercice_id = $2 AND compte_id = $3 \
                              AND statut = 'revu' AND solde_au_visa_centimes = $4)",
        )
        .bind(etab)
        .bind(exercice)
        .bind(compte.0)
        .bind(solde)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja_vise {
            return Err(conflit("compte déjà revu et inchangé depuis le visa"));
        }
        sqlx::query(
            "INSERT INTO ent_cg_revision_compte (id, etablissement_id, entite_id, exercice_id, compte_id, statut, commentaire, prepare_par_user_id, \
                prepare_le, solde_au_visa_centimes) VALUES ($1, $2, $3, $4, $5, 'prepare', $6, $7, $8, $9) \
             ON CONFLICT (etablissement_id, exercice_id, compte_id) DO UPDATE SET statut = 'prepare', commentaire = EXCLUDED.commentaire, \
                prepare_par_user_id = EXCLUDED.prepare_par_user_id, prepare_le = EXCLUDED.prepare_le, \
                solde_au_visa_centimes = EXCLUDED.solde_au_visa_centimes, revu_par_user_id = NULL, revu_le = NULL",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(compte.0)
        .bind(com)
        .bind(actor)
        .bind(maintenant)
        .bind(solde)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let d = dossier(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Revoit un compte préparé (`comptabilite.valider`) : une autre personne que le préparateur, compte inchangé depuis la préparation.
    pub async fn cg_viser_revision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &VisaRevisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DossierRevisionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let exercice = b.exercice_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let compte = compte_par_numero(&mut tx, etab, entite, &b.compte_numero).await?;
        let r: Option<(String, Option<Uuid>, Option<i64>)> = sqlx::query_as(
            "SELECT statut, prepare_par_user_id, solde_au_visa_centimes FROM ent_cg_revision_compte \
              WHERE etablissement_id = $1 AND exercice_id = $2 AND compte_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(exercice)
        .bind(compte.0)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((statut, preparateur, solde_prepare)) = r else {
            return Err(conflit("compte à préparer d'abord"));
        };
        if statut != "prepare" {
            return Err(conflit("compte déjà revu ou non préparé"));
        }
        if crate::individu::meme_individu_opt(&mut tx, etab, preparateur, actor).await? {
            return Err(conflit(
                "la revue est faite par une autre personne que le préparateur (R-CG23)",
            ));
        }
        let solde = solde_compte(&mut tx, etab, exercice, compte.0).await?;
        if Some(solde) != solde_prepare {
            return Err(conflit(
                "le compte a bougé depuis sa préparation : le préparer de nouveau",
            ));
        }
        sqlx::query(
            "UPDATE ent_cg_revision_compte SET statut = 'revu', revu_par_user_id = $4, revu_le = $5 \
              WHERE etablissement_id = $1 AND exercice_id = $2 AND compte_id = $3",
        )
        .bind(etab)
        .bind(exercice)
        .bind(compte.0)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let d = dossier(&mut tx, etab, exercice).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

// ───────────────────────── Aides internes ─────────────────────────

async fn balance_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<BalanceCabinetDto, EntDbError> {
    let r: Option<(Uuid, Uuid, NaiveDate, String, i32, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
        "SELECT id, exercice_id, date_balance, source, nb_comptes, importee_le, annulee_le FROM ent_cg_balance_cabinet \
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let r = r.ok_or_else(|| refus("balance du cabinet inconnue"))?;
    Ok(BalanceCabinetDto {
        id: r.0,
        exercice_id: r.1,
        date_balance: r.2,
        source: r.3,
        nb_comptes: r.4,
        importee_le: r.5,
        annulee_le: r.6,
    })
}

/// Soldes de ScolIA (débit − crédit) par numéro de compte, écritures validées de l'exercice jusqu'à `au` inclus.
async fn soldes_scolia(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    au: Option<NaiveDate>,
) -> Result<BTreeMap<String, (String, i64, i64)>, EntDbError> {
    let l: Vec<(String, String, i64, i64)> = sqlx::query_as(
        &format!("SELECT c.numero, c.libelle, COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT, count(*)::BIGINT \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND ($3::DATE IS NULL OR {d} <= $3) \
          GROUP BY c.numero, c.libelle ORDER BY c.numero", d = DATE_COMPTABLE),
    )
    .bind(etab)
    .bind(exercice)
    .bind(au)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(n, lib, s, nb)| (n, (lib, s, nb)))
        .collect())
}

async fn solde_compte(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
    compte: Uuid,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' AND l.compte_id = $3",
    )
    .bind(etab)
    .bind(exercice)
    .bind(compte)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn rapprochement(
    conn: &mut PgConnection,
    etab: Uuid,
    balance: Uuid,
) -> Result<RapprochementCabinetDto, EntDbError> {
    let b = balance_dto(conn, etab, balance).await?;
    let cab: Vec<(String, Option<String>, i64, i64)> = sqlx::query_as(
        "SELECT compte_numero, libelle, debit_centimes, credit_centimes FROM ent_cg_balance_cabinet_ligne \
          WHERE etablissement_id = $1 AND balance_id = $2 ORDER BY compte_numero",
    )
    .bind(etab)
    .bind(balance)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let justifs: HashMap<String, String> = sqlx::query_as::<_, (String, String)>(
        "SELECT compte_numero, texte FROM ent_cg_balance_cabinet_justification WHERE etablissement_id = $1 AND balance_id = $2",
    )
    .bind(etab)
    .bind(balance)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?
    .into_iter()
    .collect();
    let scolia = soldes_scolia(conn, etab, b.exercice_id, Some(b.date_balance)).await?;
    let mut numeros: BTreeMap<String, ()> = BTreeMap::new();
    cab.iter().for_each(|c| {
        numeros.insert(c.0.clone(), ());
    });
    scolia.keys().for_each(|k| {
        numeros.insert(k.clone(), ());
    });
    let cab: HashMap<String, (Option<String>, i64)> = cab
        .into_iter()
        .map(|(n, l, d, c)| (n, (l, d - c)))
        .collect();
    let mut comptes = Vec::new();
    for n in numeros.into_keys() {
        let (cs, ss) = (cab.get(&n), scolia.get(&n));
        let (statut, ecart) = statut_ecart(cs.map(|x| x.1), ss.map(|x| x.1));
        comptes.push(EcartCabinetDto {
            libelle: cs
                .and_then(|x| x.0.clone())
                .or_else(|| ss.map(|x| x.0.clone())),
            cabinet_solde_centimes: cs.map(|x| x.1).unwrap_or(0),
            scolia_solde_centimes: ss.map(|x| x.1).unwrap_or(0),
            ecart_centimes: ecart,
            statut: statut.into(),
            justification: justifs.get(&n).cloned(),
            compte_numero: n,
        });
    }
    let nb_ecarts = comptes.iter().filter(|c| c.statut != "concordant").count() as i64;
    let nb_non = comptes
        .iter()
        .filter(|c| c.statut != "concordant" && c.justification.is_none())
        .count() as i64;
    Ok(RapprochementCabinetDto {
        balance: b,
        comptes,
        nb_ecarts,
        nb_ecarts_non_justifies: nb_non,
    })
}

async fn dossier(
    conn: &mut PgConnection,
    etab: Uuid,
    exercice: Uuid,
) -> Result<DossierRevisionDto, EntDbError> {
    let ex: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if ex.is_none() {
        return Err(refus("exercice inconnu"));
    }
    #[allow(clippy::type_complexity)]
    let l: Vec<(String, String, i64, i64, i64, i64, Option<String>, Option<String>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<i64>)> = sqlx::query_as(
        "SELECT c.numero, c.libelle, count(*)::BIGINT, COALESCE(sum(l.debit_centimes - l.credit_centimes), 0)::BIGINT, \
                count(*) FILTER (WHERE (e.piece_ref IS NULL OR btrim(e.piece_ref) = '') AND e.origine_type IS DISTINCT FROM 'cg_a_nouveaux')::BIGINT, \
                count(*) FILTER (WHERE l.lettrage_code IS NULL AND (c.nature = 'tiers_collectif' OR c.classe = 4))::BIGINT, \
                r.statut, r.commentaire, r.prepare_le, r.revu_le, r.solde_au_visa_centimes \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
           LEFT JOIN ent_cg_revision_compte r ON r.etablissement_id = l.etablissement_id AND r.exercice_id = e.exercice_id AND r.compte_id = l.compte_id \
          WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' \
          GROUP BY c.numero, c.libelle, r.statut, r.commentaire, r.prepare_le, r.revu_le, r.solde_au_visa_centimes ORDER BY c.numero",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Écart avec la dernière balance du cabinet non annulée.
    let derniere: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_cg_balance_cabinet WHERE etablissement_id = $1 AND exercice_id = $2 AND annulee_le IS NULL \
          ORDER BY date_balance DESC, importee_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(exercice)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let ecarts: HashMap<String, i64> = match derniere {
        Some(b) => rapprochement(conn, etab, b)
            .await?
            .comptes
            .into_iter()
            .map(|c| (c.compte_numero, c.ecart_centimes))
            .collect(),
        None => HashMap::new(),
    };
    let comptes: Vec<RevisionCompteDto> = l
        .into_iter()
        .map(
            |(n, lib, nb, solde, sans, non, statut, com, prep, revu, solde_vise)| {
                RevisionCompteDto {
                    ecart_cabinet_centimes: derniere.map(|_| ecarts.get(&n).copied().unwrap_or(0)),
                    compte_numero: n,
                    compte_libelle: lib,
                    nb_lignes: nb,
                    solde_centimes: solde,
                    nb_lignes_sans_piece: sans,
                    nb_lignes_non_lettrees: non,
                    // Un visa ne vaut que pour le solde visé.
                    statut: match statut {
                        Some(s) if s == "revu" && solde_vise != Some(solde) => "a_revoir".into(),
                        Some(s) => s,
                        None => "a_revoir".into(),
                    },
                    commentaire: com,
                    prepare_le: prep,
                    revu_le: revu,
                }
            },
        )
        .collect();
    let nb_revus = comptes.iter().filter(|c| c.statut == "revu").count() as i64;
    Ok(DossierRevisionDto {
        exercice_id: exercice,
        nb_comptes: comptes.len() as i64,
        nb_revus,
        comptes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(piece: Option<&str>, debit: i64, credit: i64) -> Candidate {
        Candidate {
            piece: piece.map(str::to_string),
            debit,
            credit,
        }
    }

    #[test]
    fn codes_de_lettrage() {
        assert_eq!(code_lettrage(1), "A");
        assert_eq!(code_lettrage(26), "Z");
        assert_eq!(code_lettrage(27), "AA");
        assert_eq!(code_lettrage(52), "AZ");
        assert_eq!(code_lettrage(53), "BA");
        assert_eq!(code_lettrage(702), "ZZ");
        assert_eq!(code_lettrage(703), "AAA");
    }

    #[test]
    fn regle_de_la_piece_puis_du_montant() {
        // Pièce P1 : 100 débit + 60 + 40 crédit (équilibrée). Débit 50 et crédit 50 sans pièce commune : règle du montant.
        let l = vec![
            c(Some("P1"), 100, 0),
            c(Some("P1"), 0, 60),
            c(Some("P1"), 0, 40),
            c(Some("F2"), 50, 0),
            c(Some("R9"), 0, 50),
            c(None, 70, 0),
        ];
        let lots = proposer_lots(&l);
        assert_eq!(lots.len(), 2);
        assert_eq!(lots[0], ("piece", vec![0, 1, 2]));
        assert_eq!(lots[1], ("montant", vec![3, 4]));
    }

    #[test]
    fn pas_de_lot_desequilibre_ni_de_montant_ambigu_reutilise() {
        let l = vec![c(Some("P"), 100, 0), c(Some("P"), 0, 90)];
        assert!(proposer_lots(&l).is_empty());
        // Deux débits de 10 et un seul crédit de 10 : un seul lot, le plus ancien d'abord.
        let l = vec![c(None, 10, 0), c(None, 10, 0), c(None, 0, 10)];
        let lots = proposer_lots(&l);
        assert_eq!(lots, vec![("montant", vec![0, 2])]);
    }

    #[test]
    fn montants_texte() {
        assert_eq!(centimes_depuis_texte("1 234,56"), Some(123_456));
        assert_eq!(centimes_depuis_texte("12.5"), Some(1_250));
        assert_eq!(centimes_depuis_texte(""), Some(0));
        assert_eq!(centimes_depuis_texte("12,345"), None);
        assert_eq!(centimes_depuis_texte("-5"), None);
        assert_eq!(centimes_depuis_texte("a"), None);
    }

    #[test]
    fn lecture_du_csv_du_cabinet() {
        let t =
            "Compte;Libellé;Débit;Crédit\n411000;Clients;1 000,00;\n706100;Scolarité;;1000,00\n";
        let v = lire_csv_balance(t).unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(
            (
                v[0].compte_numero.as_str(),
                v[0].debit_centimes,
                v[0].credit_centimes
            ),
            ("411000", 100_000, 0)
        );
        assert_eq!(v[1].credit_centimes, 100_000);
        assert!(lire_csv_balance("411000;x;abc;").is_err());
        assert!(lire_csv_balance("411000;x").is_err());
    }

    #[test]
    fn statuts_d_ecart() {
        assert_eq!(statut_ecart(Some(100), Some(100)), ("concordant", 0));
        assert_eq!(statut_ecart(Some(100), Some(80)), ("ecart", -20));
        assert_eq!(statut_ecart(Some(100), None), ("absent_scolia", -100));
        assert_eq!(statut_ecart(None, Some(5)), ("absent_cabinet", 5));
        assert_eq!(statut_ecart(Some(0), None), ("concordant", 0));
    }

    #[test]
    fn empreinte_independante_de_l_ordre() {
        let d = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let a = LigneBalanceCabinetBody {
            compte_numero: "411000".into(),
            libelle: None,
            debit_centimes: 5,
            credit_centimes: 0,
        };
        let b = LigneBalanceCabinetBody {
            compte_numero: "706100".into(),
            libelle: Some("x".into()),
            debit_centimes: 0,
            credit_centimes: 5,
        };
        assert_eq!(
            empreinte_balance(d, &[a.clone(), b.clone()]),
            empreinte_balance(d, &[b, a])
        );
    }
}
