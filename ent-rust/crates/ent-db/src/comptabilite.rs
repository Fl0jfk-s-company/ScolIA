//! Socle 48 (comptabilité), lot CG1 (`docs/socles/48_COMPTABILITE.md` §8, §9, §22, §26 ; D-048) : le **moteur d'écritures**.
//!
//! * **entité, exercices, périodes** : une entité par établissement (R-CG4) ; exercices contigus et sans chevauchement ; une
//!   période close ne se rouvre pas (R-CG8) ;
//! * **plan unique ANC 2018-06** livré à la création de l'entité ; l'établissement n'ajoute que des sous-comptes (D-048) ;
//!   aucun numéro de compte n'est codé hors du plan et des schémas livrés (R-CG6) ;
//! * **schémas comptables** fixes et versionnés ; une écriture naît d'un **fait** par le schéma de son type, en brouillard, de
//!   façon idempotente par (type, identifiant, version) (R-CG1) ; le brouillard ne se recalcule que par ce moteur (R-CG9) ;
//! * **validation** : équilibre, période ouverte, pièce (R-CG13), numéro continu par journal et exercice (compteur verrouillé),
//!   empreinte chaînée à l'écriture précédente du même journal et exercice (§9.3) ; la validation d'une saisie sensible ou au
//!   dessus du seuil ne se fait jamais par son auteur (R-CG23) ; une écriture validée est **immuable** (déclencheur, R-CG10) ;
//! * **contrepassation** : écriture inverse, liée, datée dans la première période ouverte (R-CG11) ;
//! * **contrôle d'intégrité** : trous de numérotation, empreintes, chaînage, équilibre (§9.3, CGA-226, CGA-228) ;
//! * aucune opération diverse sur un tiers « famille » (R-CG12) ; aucun nom de famille dans le plan ni les tiers (R-CG21).
//!
//! Droits : `comptabilite.lire`, `.saisir`, `.valider`, `.parametrer` (§23.1), sans rôle par défaut (D-017). Chaque geste sensible
//! est journalisé en ajout seul (`ent_cg_geste`, R-CG37).
//!
//! Hors de ce lot (suites de CG1 et lots suivants) : routes HTTP et écrans, analytique (2965), branchement des faits des socles 24
//! et 25 sur `comptabiliser`, contrôles nocturnes planifiés, budget (CG2), export FEC (CG8), clôture d'exercice (CG13).

use crate::comptabilite_plan::{est_collectif, est_sensible, Source, JOURNAUX, PLAN_ANC, SCHEMAS};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::comptabilite::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

pub const REGIMES: [&str; 4] = [
    "prive_sous_contrat",
    "prive_hors_contrat",
    "public_eple",
    "autre",
];
pub const TYPES_TIERS: [&str; 6] = [
    "famille",
    "fournisseur",
    "client",
    "personnel",
    "financeur",
    "autre",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn unique(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23505"))
}

fn exclusion(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01"))
}

fn fin_de_mois(d: NaiveDate) -> NaiveDate {
    let premier = NaiveDate::from_ymd_opt(d.year(), d.month(), 1).expect("mois valide");
    premier
        .checked_add_months(Months::new(1))
        .and_then(|p| p.pred_opt())
        .expect("fin de mois")
}

/// Empreinte d'une écriture validée (§9.3) : SHA-256 d'une forme canonique de son contenu et de l'empreinte précédente du même
/// journal et exercice. Toute modification en base change le résultat : `cg_verifier_integrite` la détecte.
#[allow(clippy::too_many_arguments)]
pub(crate) fn empreinte(
    etab: Uuid,
    exercice: Uuid,
    journal_code: &str,
    numero: i64,
    date_ecriture: NaiveDate,
    date_piece: Option<NaiveDate>,
    piece_ref: Option<&str>,
    libelle: &str,
    lignes: &[(i16, String, String, i64, i64)],
    precedente: Option<&str>,
) -> String {
    let mut canon = format!(
        "scolia-cg-v1|{etab}|{exercice}|{journal_code}|{numero}|{date_ecriture}|{}|{}|{libelle}|",
        date_piece.map(|d| d.to_string()).unwrap_or_default(),
        piece_ref.unwrap_or_default()
    );
    for (ordre, compte, tiers, d, c) in lignes {
        canon.push_str(&format!("{ordre}:{compte}:{tiers}:{d}:{c};"));
    }
    canon.push('|');
    canon.push_str(precedente.unwrap_or_default());
    let mut h = Sha256::new();
    h.update(canon.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) async fn geste(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    action: &str,
    objet: Option<Uuid>,
    detail: Option<&str>,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_geste (id, etablissement_id, acteur_user_id, action, objet_id, detail, le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(acteur)
    .bind(action)
    .bind(objet)
    .bind(detail)
    .bind(le)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Exercice courant : l'exercice ouvert qui contient le jour de l'établissement, sinon le plus récent des ouverts (en juin,
/// l'exercice suivant est déjà ouvert sans avoir commencé).
pub(crate) async fn exercice_courant(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<Option<(Uuid, NaiveDate, NaiveDate)>, EntDbError> {
    sqlx::query_as(
        "SELECT id, du, au FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND etat = 'ouvert' \
          ORDER BY (($3::timestamptz AT TIME ZONE 'Europe/Paris')::date BETWEEN du AND au) DESC, du DESC LIMIT 1",
    )
    .bind(etab)
    .bind(entite)
    .bind(maintenant)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

pub(crate) async fn entite_id(conn: &mut PgConnection, etab: Uuid) -> Result<Uuid, EntDbError> {
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM ent_cg_entite WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    id.ok_or_else(|| conflit("aucune entité comptable : la créer d'abord"))
}

/// Numéro suivant d'un compteur (ligne verrouillée par l'`UPDATE` : deux transactions concurrentes se succèdent, aucun trou).
pub(crate) async fn compteur_suivant(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    cle: &str,
) -> Result<i64, EntDbError> {
    sqlx::query(
        "INSERT INTO ent_cg_compteur (etablissement_id, entite_id, cle, valeur) VALUES ($1, $2, $3, 0) ON CONFLICT DO NOTHING",
    )
    .bind(etab)
    .bind(entite)
    .bind(cle)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query_scalar(
        "UPDATE ent_cg_compteur SET valeur = valeur + 1 WHERE etablissement_id = $1 AND entite_id = $2 AND cle = $3 RETURNING valeur",
    )
    .bind(etab)
    .bind(entite)
    .bind(cle)
    .fetch_one(conn)
    .await
    .map_err(db)
}

pub(crate) async fn compte_par_numero(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    numero: &str,
) -> Result<(Uuid, bool, String), EntDbError> {
    let l: Option<(Uuid, bool, String)> = sqlx::query_as(
        "SELECT id, actif, nature FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(numero)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    l.ok_or_else(|| refus("compte inconnu du plan de l'entité"))
}

#[derive(sqlx::FromRow)]
struct EnteteEcriture {
    id: Uuid,
    entite_id: Uuid,
    exercice_id: Uuid,
    journal_id: Uuid,
    etat: String,
    numero: Option<i64>,
    date_ecriture: NaiveDate,
    date_piece: Option<NaiveDate>,
    piece_ref: Option<String>,
    libelle: String,
    origine_type: Option<String>,
    saisie_manuelle: bool,
    contrepasse_ecriture_id: Option<Uuid>,
    cree_par_user_id: Uuid,
    empreinte: Option<String>,
    valide_le: Option<DateTime<Utc>>,
}

const COLONNES_ENTETE: &str = "id, entite_id, exercice_id, journal_id, etat, numero, date_ecriture, date_piece, piece_ref, \
    libelle, origine_type, saisie_manuelle, contrepasse_ecriture_id, cree_par_user_id, empreinte, valide_le";

#[derive(sqlx::FromRow)]
struct LigneLue {
    id: Uuid,
    ordre: i16,
    compte_numero: String,
    compte_libelle: String,
    tiers_numero: Option<String>,
    libelle: Option<String>,
    debit_centimes: i64,
    credit_centimes: i64,
}

async fn lignes_de(
    conn: &mut PgConnection,
    etab: Uuid,
    ecriture: Uuid,
) -> Result<Vec<LigneLue>, EntDbError> {
    sqlx::query_as(
        "SELECT l.id, l.ordre, c.numero AS compte_numero, c.libelle AS compte_libelle, t.numero AS tiers_numero, l.libelle, \
                l.debit_centimes, l.credit_centimes \
           FROM ent_cg_ecriture_ligne l \
           JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
           LEFT JOIN ent_cg_tiers t ON t.etablissement_id = l.etablissement_id AND t.id = l.tiers_id \
          WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 ORDER BY l.ordre",
    )
    .bind(etab)
    .bind(ecriture)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn ecriture_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    h: EnteteEcriture,
) -> Result<EcritureDto, EntDbError> {
    let journal_code: String = sqlx::query_scalar(
        "SELECT code FROM ent_cg_journal WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(h.journal_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lignes = lignes_de(conn, etab, h.id).await?;
    let total: i64 = lignes.iter().map(|l| l.debit_centimes).sum();
    Ok(EcritureDto {
        id: h.id,
        journal_code,
        etat: h.etat,
        numero: h.numero,
        date_ecriture: h.date_ecriture,
        date_piece: h.date_piece,
        piece_ref: h.piece_ref,
        libelle: h.libelle,
        origine_type: h.origine_type,
        saisie_manuelle: h.saisie_manuelle,
        contrepasse_ecriture_id: h.contrepasse_ecriture_id,
        total_centimes: total,
        empreinte: h.empreinte,
        valide_le: h.valide_le,
        lignes: lignes
            .into_iter()
            .map(|l| LigneEcritureDto {
                id: l.id,
                ordre: l.ordre,
                compte_numero: l.compte_numero,
                compte_libelle: l.compte_libelle,
                tiers_numero: l.tiers_numero,
                libelle: l.libelle,
                debit_centimes: l.debit_centimes,
                credit_centimes: l.credit_centimes,
            })
            .collect(),
    })
}

async fn charger_ecriture(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<EcritureDto, EntDbError> {
    let h: Option<EnteteEcriture> = sqlx::query_as(&format!(
        "SELECT {COLONNES_ENTETE} FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    ecriture_dto(conn, etab, h.ok_or_else(introuvable)?).await
}

/// Jour (Europe/Paris, R-CG7) d'un instant.
async fn jour_paris(
    conn: &mut PgConnection,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE 'Europe/Paris')::date")
        .bind(instant)
        .fetch_one(conn)
        .await
        .map_err(db)
}

/// Date d'écriture d'une pièce de la date `jour` (R-CG8) : le jour même si sa période est ouverte, sinon le début de la première
/// période ouverte qui suit dans l'exercice ; renvoie aussi l'exercice. Refus si aucun exercice non clos ne contient `jour`, ou si
/// aucune période ouverte ne reste.
pub(crate) async fn date_et_exercice(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    jour: NaiveDate,
) -> Result<(NaiveDate, Uuid), EntDbError> {
    let ex: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT id, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2 AND du <= $3 AND au >= $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(jour)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((exercice, etat)) = ex else {
        return Err(refus("aucun exercice comptable à cette date"));
    };
    if etat == "clos" {
        return Err(conflit("exercice clos : aucune écriture"));
    }
    let debut: Option<NaiveDate> = sqlx::query_scalar(
        "SELECT debut FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'ouverte' AND fin >= $3 \
          ORDER BY debut LIMIT 1",
    )
    .bind(etab)
    .bind(exercice)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let debut = debut
        .ok_or_else(|| conflit("aucune période ouverte à cette date ou après dans l'exercice"))?;
    Ok((jour.max(debut), exercice))
}

/// `jour`, ou le début de la première période ouverte d'un exercice non clos postérieur si `jour` tombe dans un exercice clos.
async fn jour_hors_exercice_clos(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    jour: NaiveDate,
) -> Result<NaiveDate, EntDbError> {
    let reporte: Option<NaiveDate> = sqlx::query_scalar::<_, Option<NaiveDate>>(
        "SELECT (SELECT min(p.debut) FROM ent_cg_periode p JOIN ent_cg_exercice x ON x.etablissement_id = p.etablissement_id AND x.id = p.exercice_id \
                  WHERE x.etablissement_id = $1 AND x.entite_id = $2 AND x.du > c.au AND x.etat <> 'clos' AND p.etat = 'ouverte') \
           FROM ent_cg_exercice c WHERE c.etablissement_id = $1 AND c.entite_id = $2 AND c.du <= $3 AND c.au >= $3 AND c.etat = 'clos'",
    )
    .bind(etab)
    .bind(entite)
    .bind(jour)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .flatten();
    Ok(reporte.unwrap_or(jour))
}

async fn journal_par_code_ou_type(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    code: Option<&str>,
    type_: &str,
) -> Result<(Uuid, String, String), EntDbError> {
    let l: Option<(Uuid, String, String)> = match code {
        Some(c) => sqlx::query_as(
            "SELECT id, code, type FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2 AND code = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(c)
        .fetch_optional(conn)
        .await
        .map_err(db)?,
        None => sqlx::query_as(
            "SELECT id, code, type FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2 AND type = $3 \
              ORDER BY code LIMIT 1",
        )
        .bind(etab)
        .bind(entite)
        .bind(type_)
        .fetch_optional(conn)
        .await
        .map_err(db)?,
    };
    l.ok_or_else(|| refus("journal inconnu"))
}

#[derive(sqlx::FromRow)]
struct EntiteLue {
    id: Uuid,
    raison_sociale: String,
    siren: Option<String>,
    regime: String,
    tva_regime: String,
    seuil_double_validation_centimes: Option<i64>,
}

async fn entite_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    e: EntiteLue,
) -> Result<EntiteDto, EntDbError> {
    let (nb_comptes, nb_journaux, nb_schemas): (i64, i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2), \
                (SELECT count(*) FROM ent_cg_journal WHERE etablissement_id = $1 AND entite_id = $2), \
                (SELECT count(*) FROM ent_cg_schema WHERE etablissement_id = $1 AND entite_id = $2 AND au IS NULL)",
    )
    .bind(etab)
    .bind(e.id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(EntiteDto {
        id: e.id,
        raison_sociale: e.raison_sociale,
        siren: e.siren,
        regime: e.regime,
        tva_regime: e.tva_regime,
        seuil_double_validation_centimes: e.seuil_double_validation_centimes,
        nb_comptes,
        nb_journaux,
        nb_schemas,
    })
}

fn prefixe_significatif(numero: &str) -> &str {
    numero.trim_end_matches('0')
}

impl PgEnt {
    // ───────────────────────── Entité, exercices, plan, tiers ─────────────────────────

    /// Crée l'entité comptable de l'établissement avec son plan ANC, ses journaux et ses schémas livrés (`comptabilite.parametrer`).
    pub async fn cg_creer_entite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &CreerEntiteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EntiteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let raison = s.raison_sociale.trim();
        if raison.is_empty() || raison.chars().count() > 160 {
            return Err(refus("raison sociale de 1 à 160 caractères"));
        }
        if s.siren
            .as_deref()
            .is_some_and(|x| x.len() != 9 || !x.bytes().all(|b| b.is_ascii_digit()))
        {
            return Err(refus("SIREN de 9 chiffres"));
        }
        let regime = s.regime.as_deref().unwrap_or("prive_sous_contrat");
        if !REGIMES.contains(&regime) {
            return Err(refus("régime inconnu"));
        }
        if s.seuil_double_validation_centimes.is_some_and(|v| v <= 0) {
            return Err(refus("le seuil de double validation est positif"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let facturation: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_fin_entite_facturation WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cg_entite (id, etablissement_id, raison_sociale, siren, regime, seuil_double_validation_centimes, \
                    entite_facturation_id, cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(raison)
        .bind(s.siren.as_deref())
        .bind(regime)
        .bind(s.seuil_double_validation_centimes)
        .bind(facturation)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if unique(&e) {
                conflit("l'entité comptable de l'établissement existe déjà")
            } else {
                db(e)
            }
        })?;
        let mut comptes: HashMap<&str, Uuid> = HashMap::new();
        for (numero, libelle) in PLAN_ANC {
            let cid = Uuid::new_v4();
            let numero: &str = numero;
            sqlx::query(
                "INSERT INTO ent_cg_compte (id, etablissement_id, entite_id, numero, libelle, classe, nature, sensible, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            )
            .bind(cid)
            .bind(etab)
            .bind(id)
            .bind(numero)
            .bind(libelle)
            .bind(i16::from(numero.as_bytes()[0] - b'0'))
            .bind(if est_collectif(numero) { "tiers_collectif" } else { "general" })
            .bind(est_sensible(numero))
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            comptes.insert(numero, cid);
        }
        for (code, libelle, type_) in JOURNAUX {
            sqlx::query(
                "INSERT INTO ent_cg_journal (id, etablissement_id, entite_id, code, libelle, type, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(code)
            .bind(libelle)
            .bind(type_)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for def in SCHEMAS {
            let sid = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cg_schema (id, etablissement_id, entite_id, type_fait, libelle, journal_type, version, du, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, 1, DATE '2000-01-01', $7)",
            )
            .bind(sid)
            .bind(etab)
            .bind(id)
            .bind(def.type_fait)
            .bind(def.libelle)
            .bind(def.journal_type)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for (i, lg) in def.lignes.iter().enumerate() {
                let (source, compte) = match lg.source {
                    Source::Fixe(n) => (
                        "fixe",
                        Some(
                            *comptes
                                .get(n)
                                .ok_or_else(|| refus("schéma livré : compte absent du plan"))?,
                        ),
                    ),
                    Source::Fait => ("fait", None),
                    Source::Tiers => ("tiers", None),
                };
                sqlx::query(
                    "INSERT INTO ent_cg_schema_ligne (id, etablissement_id, schema_id, ordre, role_montant, sens, source_compte, \
                            compte_id, optionnel) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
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
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        crate::comptabilite_analytique::semer_axes(&mut tx, etab, id, maintenant).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "entite_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let e: EntiteLue = sqlx::query_as(
            "SELECT id, raison_sociale, siren, regime, tva_regime, seuil_double_validation_centimes FROM ent_cg_entite \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let dto = entite_dto(&mut tx, etab, e).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Lit l'entité comptable (`comptabilite.lire`).
    pub async fn cg_entite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<EntiteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<EntiteLue> = sqlx::query_as(
            "SELECT id, raison_sociale, siren, regime, tva_regime, seuil_double_validation_centimes FROM ent_cg_entite \
              WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let dto = entite_dto(&mut tx, etab, e.ok_or_else(introuvable)?).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Ouvre un exercice et ses périodes mensuelles (`comptabilite.parametrer`). Les exercices se suivent sans trou ni chevauchement ;
    /// un exercice dure 18 mois au plus (premier exercice ou exercice atypique, CCG-83).
    pub async fn cg_ouvrir_exercice_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &OuvrirExerciceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ExerciceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if s.au <= s.du {
            return Err(refus("la fin de l'exercice suit son début"));
        }
        if s.du
            .checked_add_months(Months::new(18))
            .is_none_or(|limite| s.au > limite)
        {
            return Err(refus("un exercice dure 18 mois au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let dernier: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT max(au) FROM ent_cg_exercice WHERE etablissement_id = $1 AND entite_id = $2",
        )
        .bind(etab)
        .bind(entite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(d) = dernier {
            if s.du != d.succ_opt().unwrap_or(d) {
                return Err(conflit(
                    "un exercice commence le lendemain de la fin du précédent",
                ));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_exercice (id, etablissement_id, entite_id, du, au, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(s.du)
        .bind(s.au)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if exclusion(&e) {
                conflit("cet exercice chevauche un autre exercice")
            } else {
                db(e)
            }
        })?;
        let mut debut = s.du;
        while debut <= s.au {
            let fin = fin_de_mois(debut).min(s.au);
            sqlx::query(
                "INSERT INTO ent_cg_periode (id, etablissement_id, exercice_id, debut, fin, cree_le) VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(debut)
            .bind(fin)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            debut = fin.succ_opt().ok_or_else(|| refus("date hors limites"))?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "exercice_ouvert",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = exercice_dto(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Liste les exercices avec leurs périodes (`comptabilite.lire`).
    /// CG1 : consultation des schémas comptables (versions et lignes), du plus récent au plus ancien pour chaque fait. Lecture seule :
    /// les schémas sont livrés par ScolIA et ne se modifient pas (nouvelle version).
    pub async fn cg_schemas_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<SchemaComptableDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let schemas: Vec<(
            Uuid,
            String,
            String,
            String,
            i32,
            NaiveDate,
            Option<NaiveDate>,
        )> = sqlx::query_as(
            "SELECT id, type_fait, libelle, journal_type, version, du, au FROM ent_cg_schema
              WHERE etablissement_id = $1 ORDER BY type_fait, version DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<(Uuid, i16, String, String, String, Option<String>, Option<String>, bool)> = sqlx::query_as(
            "SELECT l.schema_id, l.ordre, l.role_montant, l.sens, l.source_compte, c.numero, c.libelle, l.optionnel
               FROM ent_cg_schema_ligne l LEFT JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id
              WHERE l.etablissement_id = $1 ORDER BY l.schema_id, l.ordre",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut par_schema: HashMap<Uuid, Vec<SchemaLigneDto>> = HashMap::new();
        for (
            schema,
            ordre,
            role_montant,
            sens,
            source_compte,
            compte_numero,
            compte_libelle,
            optionnel,
        ) in lignes
        {
            par_schema.entry(schema).or_default().push(SchemaLigneDto {
                ordre,
                role_montant,
                sens,
                source_compte,
                compte_numero,
                compte_libelle,
                optionnel,
            });
        }
        Ok(schemas
            .into_iter()
            .map(
                |(id, type_fait, libelle, journal_type, version, du, au)| SchemaComptableDto {
                    id,
                    type_fait,
                    libelle,
                    journal_type,
                    version,
                    du,
                    au,
                    lignes: par_schema.remove(&id).unwrap_or_default(),
                },
            )
            .collect())
    }

    pub async fn cg_exercices_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ExerciceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_exercice WHERE etablissement_id = $1 ORDER BY du",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::with_capacity(ids.len());
        for id in ids {
            v.push(exercice_dto(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Ajoute un **sous-compte** à un compte du plan livré (`comptabilite.parametrer`, D-048) : le numéro prolonge le compte le
    /// plus proche (ses chiffres significatifs en sont le préfixe) ; nature et sensibilité sont héritées.
    pub async fn cg_ajouter_compte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &AjouterCompteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let numero = s.numero.trim();
        if !(4..=10).contains(&numero.len())
            || !numero.bytes().all(|b| b.is_ascii_digit())
            || numero.starts_with('0')
        {
            return Err(refus("numéro de compte de 4 à 10 chiffres"));
        }
        let libelle = s.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(refus("libellé de 1 à 160 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let existants: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT numero, nature, sensible FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if existants.iter().any(|(n, _, _)| n == numero) {
            return Err(conflit("ce compte existe déjà"));
        }
        let parent = existants
            .iter()
            .filter(|(n, _, _)| {
                n != numero
                    && numero.starts_with(prefixe_significatif(n))
                    && n.len() < numero.len() + 1
            })
            .max_by_key(|(n, _, _)| prefixe_significatif(n).len())
            .ok_or_else(|| {
                refus("un sous-compte prolonge un compte du plan (aucun compte parent)")
            })?;
        let id = Uuid::new_v4();
        let classe = i16::from(numero.as_bytes()[0] - b'0');
        sqlx::query(
            "INSERT INTO ent_cg_compte (id, etablissement_id, entite_id, numero, libelle, classe, nature, parent_numero, sensible, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(numero)
        .bind(libelle)
        .bind(classe)
        .bind(&parent.1)
        .bind(&parent.0)
        .bind(parent.2)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23514")) {
                refus("le sous-compte prolonge son compte parent")
            } else {
                db(e)
            }
        })?;
        geste(
            &mut tx,
            etab,
            actor,
            "compte_ajoute",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CompteDto {
            id,
            numero: numero.into(),
            libelle: libelle.into(),
            classe,
            nature: parent.1.clone(),
            parent_numero: Some(parent.0.clone()),
            actif: true,
            sensible: parent.2,
        })
    }

    /// Active ou masque un compte (`comptabilite.parametrer`). Un compte cité par un schéma en vigueur ne se masque pas.
    pub async fn cg_activer_compte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        numero: &str,
        actif: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (id, _, _) = compte_par_numero(&mut tx, etab, entite, numero).await?;
        if !actif {
            let cite: Option<bool> = sqlx::query_scalar(
                "SELECT true FROM ent_cg_schema_ligne l JOIN ent_cg_schema s ON s.etablissement_id = l.etablissement_id AND s.id = l.schema_id \
                  WHERE l.etablissement_id = $1 AND l.compte_id = $2 AND s.au IS NULL LIMIT 1",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if cite.is_some() {
                return Err(conflit(
                    "compte cité par un schéma comptable en vigueur : il ne se masque pas",
                ));
            }
        }
        sqlx::query("UPDATE ent_cg_compte SET actif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            if actif {
                "compte_active"
            } else {
                "compte_desactive"
            },
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Plan de comptes de l'entité (`comptabilite.lire`).
    pub async fn cg_plan_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CompteDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, i16, String, Option<String>, bool, bool)> = sqlx::query_as(
            "SELECT id, numero, libelle, classe, nature, parent_numero, actif, sensible FROM ent_cg_compte \
              WHERE etablissement_id = $1 ORDER BY numero",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, numero, libelle, classe, nature, parent_numero, actif, sensible)| CompteDto {
                    id,
                    numero,
                    libelle,
                    classe,
                    nature,
                    parent_numero,
                    actif,
                    sensible,
                },
            )
            .collect())
    }

    /// Crée un tiers (`comptabilite.parametrer`) : numéro lisible, jamais de nom (R-CG21). Une famille reprend le numéro `C000123`
    /// du compte payeur (KD-05).
    pub async fn cg_creer_tiers_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &CreerTiersBody,
        maintenant: DateTime<Utc>,
    ) -> Result<TiersDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if !TYPES_TIERS.contains(&s.type_tiers.as_str()) {
            return Err(refus("type de tiers inconnu"));
        }
        let famille = s.type_tiers == "famille";
        if famille != s.fin_compte_id.is_some() {
            return Err(refus(
                "un tiers « famille » exige son compte payeur, et lui seul",
            ));
        }
        let (lettre, defaut) = match s.type_tiers.as_str() {
            "famille" => ('C', "411000"),
            "fournisseur" => ('F', "401000"),
            "client" => ('L', "411000"),
            "personnel" => ('S', "421000"),
            "financeur" => ('K', "441000"),
            _ => ('A', "467000"),
        };
        let collectif = s.compte_collectif_numero.as_deref().unwrap_or(defaut);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (compte, actif, nature) = compte_par_numero(&mut tx, etab, entite, collectif).await?;
        if !actif || nature != "tiers_collectif" {
            return Err(refus(
                "le compte collectif d'un tiers est un compte actif de tiers",
            ));
        }
        let numero = if let Some(fin) = s.fin_compte_id {
            let ok: Option<bool> = sqlx::query_scalar(
                "SELECT true FROM ent_fin_compte WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(fin)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if ok.is_none() {
                return Err(introuvable());
            }
            crate::finances_sepa::tiers_tx(&mut tx, etab, fin).await?
        } else {
            let n = compteur_suivant(&mut tx, etab, entite, &format!("tiers:{lettre}")).await?;
            format!("{lettre}{n:06}")
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_tiers (id, etablissement_id, entite_id, numero, type, compte_collectif_id, fin_compte_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(&s.type_tiers)
        .bind(compte)
        .bind(s.fin_compte_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if unique(&e) {
                conflit("ce tiers existe déjà")
            } else {
                db(e)
            }
        })?;
        geste(
            &mut tx,
            etab,
            actor,
            "tiers_cree",
            Some(id),
            Some(&s.type_tiers),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(TiersDto {
            id,
            numero,
            type_tiers: s.type_tiers.clone(),
            compte_collectif_numero: collectif.into(),
        })
    }

    // ───────────────────────── Comptabiliser un fait (R-CG1) ─────────────────────────

    /// Port `comptabiliser` (§9.1) : appelé **dans la transaction du fait** par son domaine (socles 24 et 25). Crée l'écriture en
    /// brouillard selon le schéma en vigueur à la date du fait ; **idempotent** par (type, identifiant, version) : un second appel
    /// renvoie l'écriture existante sans la modifier. Avec `recalcul`, un brouillard existant est recalculé (changement de
    /// paramètre avant validation, R-CG9) ; une écriture validée ne se recalcule jamais (contrepasser).
    ///
    /// Port interne : aucune route HTTP ne l'expose ; le domaine appelant a déjà vérifié le droit de son propre geste.
    #[allow(dead_code)] // port consommé par les socles 24 et 25 (suites de CG1)
    pub(crate) async fn cg_comptabiliser_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        fait: &FaitComptable,
        recalcul: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        if fait.version < 1 || fait.imputations.is_empty() {
            return Err(refus(
                "fait comptable : version ≥ 1 et au moins une imputation",
            ));
        }
        let libelle = fait.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 200 {
            return Err(refus("libellé de l'écriture de 1 à 200 caractères"));
        }
        if fait.imputations.iter().any(|i| i.montant_centimes <= 0) {
            return Err(refus(
                "un montant d'imputation est strictement positif (en centimes)",
            ));
        }
        let entite = entite_id(conn, etab).await?;
        let existante: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, etat FROM ent_cg_ecriture WHERE etablissement_id = $1 AND origine_type = $2 AND origine_id = $3 \
                AND origine_version = $4",
        )
        .bind(etab)
        .bind(&fait.type_fait)
        .bind(fait.fait_id)
        .bind(fait.version)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some((id, etat)) = &existante {
            if !recalcul {
                return charger_ecriture(conn, etab, *id).await;
            }
            if etat != "brouillard" {
                return Err(conflit(
                    "écriture validée : elle se contrepasse, elle ne se recalcule pas (R-CG9)",
                ));
            }
        }
        let schema: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, journal_type FROM ent_cg_schema WHERE etablissement_id = $1 AND entite_id = $2 AND type_fait = $3 \
                AND du <= $4 AND (au IS NULL OR au >= $4)",
        )
        .bind(etab)
        .bind(entite)
        .bind(&fait.type_fait)
        .bind(fait.date_fait)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (schema_id, journal_type) = schema
            .ok_or_else(|| refus("aucun schéma comptable pour ce type de fait à cette date"))?;
        // Un fait daté d'un exercice clos entre dans la première période ouverte qui suit (sa date de pièce le garde).
        let jour = jour_hors_exercice_clos(conn, etab, entite, fait.date_fait).await?;
        let (date_ecriture, exercice) = date_et_exercice(conn, etab, entite, jour).await?;
        let (journal_id, _, _) = journal_par_code_ou_type(
            conn,
            etab,
            entite,
            fait.journal_code.as_deref(),
            &journal_type,
        )
        .await?;

        #[derive(sqlx::FromRow)]
        struct LigneSch {
            role_montant: String,
            sens: String,
            source_compte: String,
            compte_id: Option<Uuid>,
            optionnel: bool,
        }
        let lignes_schema: Vec<LigneSch> = sqlx::query_as(
            "SELECT role_montant, sens, source_compte, compte_id, optionnel FROM ent_cg_schema_ligne \
              WHERE etablissement_id = $1 AND schema_id = $2 ORDER BY ordre",
        )
        .bind(etab)
        .bind(schema_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let roles: Vec<&str> = lignes_schema
            .iter()
            .map(|l| l.role_montant.as_str())
            .collect();
        if fait
            .imputations
            .iter()
            .any(|i| !roles.contains(&i.role.as_str()))
        {
            return Err(refus("imputation d'un rôle que le schéma ne connaît pas"));
        }

        // (compte, tiers, débit, crédit, libellé de ligne)
        let mut a_inserer: Vec<(Uuid, Option<Uuid>, i64, i64)> = Vec::new();
        for lg in &lignes_schema {
            let imps: Vec<&ImputationFait> = fait
                .imputations
                .iter()
                .filter(|i| i.role == lg.role_montant)
                .collect();
            if imps.is_empty() {
                if lg.optionnel {
                    continue;
                }
                return Err(refus("montant manquant pour un rôle du schéma"));
            }
            let mut pousser = |compte: Uuid, tiers: Option<Uuid>, montant: i64| {
                if lg.sens == "D" {
                    a_inserer.push((compte, tiers, montant, 0));
                } else {
                    a_inserer.push((compte, tiers, 0, montant));
                }
            };
            match lg.source_compte.as_str() {
                "fixe" => {
                    let total: i64 = imps.iter().map(|i| i.montant_centimes).sum();
                    pousser(lg.compte_id.expect("compte fixe"), None, total);
                }
                "fait" => {
                    for i in imps {
                        let numero = i
                            .compte_numero
                            .as_deref()
                            .ok_or_else(|| refus("compte attendu pour ce rôle"))?;
                        let (cid, actif, nature) =
                            compte_par_numero(conn, etab, entite, numero).await?;
                        if !actif {
                            return Err(refus("compte inactif"));
                        }
                        if nature == "tiers_collectif" {
                            return Err(refus(
                                "un compte collectif ne vient pas du fait : il vient du tiers",
                            ));
                        }
                        pousser(cid, None, i.montant_centimes);
                    }
                }
                _ => {
                    for i in imps {
                        let tiers = i
                            .tiers_id
                            .ok_or_else(|| refus("tiers attendu pour ce rôle"))?;
                        let c: Option<Uuid> = sqlx::query_scalar(
                            "SELECT compte_collectif_id FROM ent_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
                        )
                        .bind(etab)
                        .bind(entite)
                        .bind(tiers)
                        .fetch_optional(&mut *conn)
                        .await
                        .map_err(db)?;
                        pousser(
                            c.ok_or_else(|| refus("tiers inconnu de l'entité"))?,
                            Some(tiers),
                            i.montant_centimes,
                        );
                    }
                }
            }
        }
        let d: i64 = a_inserer.iter().map(|l| l.2).sum();
        let c: i64 = a_inserer.iter().map(|l| l.3).sum();
        if d != c {
            return Err(refus(
                "fait déséquilibré : la somme des débits diffère de celle des crédits",
            ));
        }
        if a_inserer.len() < 2 {
            return Err(refus("une écriture a au moins deux lignes"));
        }

        let id = match existante {
            Some((id, _)) => {
                sqlx::query("DELETE FROM ent_cg_ecriture_ligne WHERE etablissement_id = $1 AND ecriture_id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *conn)
                    .await
                    .map_err(db)?;
                sqlx::query(
                    "UPDATE ent_cg_ecriture SET date_ecriture = $3, date_piece = $4, piece_ref = $5, libelle = $6, schema_id = $7, \
                            parallele = $8 WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(date_ecriture)
                .bind(fait.date_piece.unwrap_or(fait.date_fait))
                .bind(fait.piece_ref.as_deref())
                .bind(libelle)
                .bind(schema_id)
                .bind(fait.parallele)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
                geste(
                    conn,
                    etab,
                    actor,
                    "ecriture_recalculee",
                    Some(id),
                    None,
                    maintenant,
                )
                .await?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                let r = sqlx::query(
                    "INSERT INTO ent_cg_ecriture (id, etablissement_id, entite_id, exercice_id, journal_id, date_ecriture, date_piece, \
                            piece_ref, libelle, origine_type, origine_id, origine_version, schema_id, parallele, cree_par_user_id, cree_le) \
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16)",
                )
                .bind(id)
                .bind(etab)
                .bind(entite)
                .bind(exercice)
                .bind(journal_id)
                .bind(date_ecriture)
                .bind(fait.date_piece.unwrap_or(fait.date_fait))
                .bind(fait.piece_ref.as_deref())
                .bind(libelle)
                .bind(&fait.type_fait)
                .bind(fait.fait_id)
                .bind(fait.version)
                .bind(schema_id)
                .bind(fait.parallele)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *conn)
                .await;
                if let Err(e) = r {
                    if unique(&e) {
                        return Err(conflit("fait déjà comptabilisé en parallèle : relire"));
                    }
                    return Err(db(e));
                }
                id
            }
        };
        for (i, (compte, tiers, debit, credit)) in a_inserer.iter().enumerate() {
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
            .bind(debit)
            .bind(credit)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        charger_ecriture(conn, etab, id).await
    }

    /// Même port, dans sa propre transaction : pour les domaines qui comptabilisent après coup et pour les tests. Sans route HTTP.
    #[allow(dead_code)]
    pub(crate) async fn cg_comptabiliser(
        &self,
        etab: Uuid,
        actor: Uuid,
        fait: &FaitComptable,
        recalcul: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = self
            .cg_comptabiliser_conn(&mut tx, etab, actor, fait, recalcul, maintenant)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    // ───────────────────────── Saisie manuelle (§9.4) ─────────────────────────

    /// Saisit une opération diverse **en brouillard** (`comptabilite.saisir`) : pièce obligatoire hors à-nouveaux, équilibre
    /// contrôlé, jamais sur un tiers « famille » (R-CG12), jamais dans le journal des ventes ni de la paie.
    pub async fn cg_saisir_od_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &SaisirOdBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let dto = self
            .cg_saisir_od_tx(&mut tx, etab, actor, s, maintenant)
            .await?;
        let arretes: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture e JOIN ent_cg_arrete a ON a.etablissement_id = e.etablissement_id AND a.exercice_id = e.exercice_id AND a.leve_le IS NULL \
              WHERE e.etablissement_id = $1 AND e.id = $2)",
        )
        .bind(etab)
        .bind(dto.id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if arretes {
            return Err(conflit(
                "comptes arrêtés : saisir une écriture post-arrêté, avec son motif",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Corps de la saisie d'une opération diverse, dans la transaction de l'appelant (qui a vérifié le droit `comptabilite.saisir`).
    pub(crate) async fn cg_saisir_od_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        s: &SaisirOdBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        let libelle = s.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 200 {
            return Err(refus("libellé de l'écriture de 1 à 200 caractères"));
        }
        if s.lignes.len() < 2 || s.lignes.len() > 200 {
            return Err(refus("une écriture a de 2 à 200 lignes"));
        }
        for l in &s.lignes {
            if l.debit_centimes < 0
                || l.credit_centimes < 0
                || (l.debit_centimes == 0) == (l.credit_centimes == 0)
            {
                return Err(refus(
                    "chaque ligne porte un débit ou un crédit strictement positif, pas les deux",
                ));
            }
        }
        let d: i64 = s.lignes.iter().map(|l| l.debit_centimes).sum();
        let c: i64 = s.lignes.iter().map(|l| l.credit_centimes).sum();
        if d != c {
            return Err(refus("écriture déséquilibrée : débit et crédit diffèrent"));
        }
        let piece = s
            .piece_ref
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if piece.is_some_and(|p| p.chars().count() > 120) {
            return Err(refus("référence de pièce de 120 caractères au plus"));
        }
        let entite = entite_id(&mut *tx, etab).await?;
        let (journal_id, _, jtype) = journal_par_code_ou_type(
            &mut *tx,
            etab,
            entite,
            Some(s.journal_code.as_deref().unwrap_or("OD")),
            "od",
        )
        .await?;
        if matches!(jtype.as_str(), "ventes" | "paie") {
            return Err(refus(
                "aucune opération diverse dans le journal des ventes ni de la paie",
            ));
        }
        if piece.is_none() && jtype != "a_nouveaux" {
            return Err(refus(
                "pièce obligatoire (R-CG13), sauf pour les à-nouveaux",
            ));
        }
        // La saisie se date dans une période ouverte (la validation le recontrôle) : pas de report silencieux d'une saisie.
        let (date, exercice) = date_et_exercice(&mut *tx, etab, entite, s.date_ecriture).await?;
        if date != s.date_ecriture {
            return Err(conflit("la période de cette date est close"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_ecriture (id, etablissement_id, entite_id, exercice_id, journal_id, date_ecriture, date_piece, piece_ref, \
                    libelle, saisie_manuelle, cree_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, true, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(exercice)
        .bind(journal_id)
        .bind(s.date_ecriture)
        .bind(s.date_piece)
        .bind(piece)
        .bind(libelle)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, l) in s.lignes.iter().enumerate() {
            let (compte, actif, nature) =
                compte_par_numero(&mut *tx, etab, entite, l.compte_numero.trim()).await?;
            if !actif {
                return Err(refus("compte inactif"));
            }
            if l.libelle
                .as_deref()
                .is_some_and(|x| x.trim().is_empty() || x.chars().count() > 200)
            {
                return Err(refus("libellé de ligne de 1 à 200 caractères"));
            }
            match (l.tiers_id, nature.as_str()) {
                (None, "tiers_collectif") => {
                    return Err(refus("un compte collectif porte un tiers"))
                }
                (Some(t), _) => {
                    let r: Option<(Uuid, String)> = sqlx::query_as(
                        "SELECT compte_collectif_id, type FROM ent_cg_tiers WHERE etablissement_id = $1 AND entite_id = $2 AND id = $3",
                    )
                    .bind(etab)
                    .bind(entite)
                    .bind(t)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    let (collectif, type_) = r.ok_or_else(|| refus("tiers inconnu de l'entité"))?;
                    if collectif != compte {
                        return Err(refus("le tiers ne relève pas de ce compte"));
                    }
                    if type_ == "famille" {
                        return Err(refus(
                            "aucune opération diverse sur un compte de famille (R-CG12) : avoir du socle 24 ou opération du socle 25",
                        ));
                    }
                }
                _ => {}
            }
            let ligne_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_cg_ecriture_ligne (id, etablissement_id, ecriture_id, ordre, compte_id, tiers_id, libelle, \
                        debit_centimes, credit_centimes, echeance) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(ligne_id)
            .bind(etab)
            .bind(id)
            .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
            .bind(compte)
            .bind(l.tiers_id)
            .bind(l.libelle.as_deref().map(str::trim))
            .bind(l.debit_centimes)
            .bind(l.credit_centimes)
            .bind(l.echeance)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(section) = l.section_activite_id {
                if !matches!(l.compte_numero.trim().as_bytes().first(), Some(b'6' | b'7')) {
                    return Err(refus("seules les lignes de charge et de produit (classes 6 et 7) ont une section analytique"));
                }
                crate::comptabilite_analytique::poser_part(
                    &mut *tx,
                    etab,
                    ligne_id,
                    section,
                    l.debit_centimes + l.credit_centimes,
                    Some("activite"),
                    maintenant,
                )
                .await?;
            }
        }
        geste(
            &mut *tx,
            etab,
            actor,
            "ecriture_saisie",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let dto = charger_ecriture(&mut *tx, etab, id).await?;
        Ok(dto)
    }

    // ───────────────────────── Validation, contrepassation, clôture de période ─────────────────────────

    /// Valide des écritures en brouillard (`comptabilite.valider`), **tout ou rien**, dans l'ordre (journal, date, création).
    /// Attribue le numéro continu du journal sur l'exercice et l'empreinte chaînée (§9.3). Une saisie manuelle sur un compte
    /// sensible ou au dessus du seuil de l'entité ne se valide pas par son auteur (R-CG23).
    pub async fn cg_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ValiderBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<EcritureDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        if s.ecriture_ids.is_empty() || s.ecriture_ids.len() > 500 {
            return Err(refus("de 1 à 500 écritures par validation"));
        }
        let mut ids = s.ecriture_ids.clone();
        ids.sort();
        ids.dedup();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut ordre: Vec<(Uuid, Uuid, NaiveDate, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, journal_id, date_ecriture, cree_le FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if ordre.len() != ids.len() {
            return Err(introuvable());
        }
        ordre.sort_by_key(|(id, j, d, c)| (*j, *d, *c, *id));
        let mut out = Vec::with_capacity(ordre.len());
        for (id, _, _, _) in ordre {
            valider_une(&mut tx, etab, actor, id, maintenant).await?;
            out.push(charger_ecriture(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Contrepasse une écriture validée (`comptabilite.valider`, R-CG11) : écriture inverse, liée, validée aussitôt, datée du jour
    /// (Europe/Paris) ou de la première période ouverte qui suit. Une écriture ne se contrepasse qu'une fois ; une contrepassation
    /// ne se contrepasse pas.
    pub async fn cg_contrepasser_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ecriture: Uuid,
        s: &ContrepasserBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EcritureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let motif = s.motif.trim();
        if motif.chars().count() < 3 || motif.chars().count() > 120 {
            return Err(refus("motif de 3 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nouvelle =
            contrepasser_une(&mut tx, etab, actor, ecriture, s.date, motif, maintenant).await?;
        let dto = charger_ecriture(&mut tx, etab, nouvelle).await?;
        // Comme pour la saisie : sur un exercice arrêté, seule une écriture post-arrêté motivée est admise.
        let arretes: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture e JOIN ent_cg_arrete a ON a.etablissement_id = e.etablissement_id AND a.exercice_id = e.exercice_id AND a.leve_le IS NULL \
              WHERE e.etablissement_id = $1 AND e.id = $2)",
        )
        .bind(etab)
        .bind(nouvelle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if arretes {
            return Err(conflit(
                "comptes arrêtés : saisir une écriture post-arrêté, avec son motif",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Clôt une période (`comptabilite.valider`) : dans l'ordre des périodes, sans écriture en brouillard datée dedans. Une période
    /// close ne se rouvre pas (R-CG8).
    pub async fn cg_cloturer_periode_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PeriodeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p: Option<(Uuid, NaiveDate, NaiveDate, String)> = sqlx::query_as(
            "SELECT exercice_id, debut, fin, etat FROM ent_cg_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (exercice, debut, fin, etat) = p.ok_or_else(introuvable)?;
        if etat == "close" {
            return Err(conflit("période déjà close"));
        }
        let avant: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND debut < $3 AND etat <> 'close' LIMIT 1",
        )
        .bind(etab)
        .bind(exercice)
        .bind(debut)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if avant.is_some() {
            return Err(conflit("les périodes se closent dans l'ordre"));
        }
        let brouillards: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_ecriture WHERE etablissement_id = $1 AND exercice_id = $2 AND etat = 'brouillard' \
                AND date_ecriture BETWEEN $3 AND $4",
        )
        .bind(etab)
        .bind(exercice)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if brouillards > 0 {
            return Err(conflit("des écritures en brouillard sont datées dans cette période : les valider ou les supprimer"));
        }
        sqlx::query(
            "UPDATE ent_cg_periode SET etat = 'close', close_le = $3, close_par_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(periode)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "periode_close",
            Some(periode),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PeriodeDto {
            id: periode,
            debut,
            fin,
            etat: "close".into(),
        })
    }

    // ───────────────────────── Lectures et contrôle d'intégrité ─────────────────────────

    /// Écritures d'un exercice (`comptabilite.lire`), filtrées par état et par journal, les plus récentes d'abord
    /// (les brouillards, eux, du plus ancien au plus récent) : au-delà du plafond, jamais un journal entier.
    pub async fn cg_ecritures_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        etat: Option<&str>,
        journal_code: Option<&str>,
    ) -> Result<Vec<EcritureDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        if etat.is_some_and(|e| !matches!(e, "brouillard" | "validee")) {
            return Err(refus("état inconnu"));
        }
        // Les brouillards se listent du plus ancien au plus récent : on les valide dans l'ordre des dates (la numérotation suit la
        // validation) et le plafond coupe les plus récents, jamais les plus anciens.
        let ordre = if etat == Some("brouillard") {
            "e.date_ecriture, e.cree_le, e.id"
        } else {
            "e.date_ecriture DESC, e.cree_le DESC, e.numero DESC NULLS FIRST, e.id DESC"
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let hs: Vec<EnteteEcriture> = sqlx::query_as(&format!(
            "SELECT {COLONNES_ENTETE} FROM ent_cg_ecriture e WHERE e.etablissement_id = $1 AND e.exercice_id = $2 \
                AND ($3::TEXT IS NULL OR e.etat = $3) \
                AND ($4::TEXT IS NULL OR e.journal_id IN (SELECT id FROM ent_cg_journal j WHERE j.etablissement_id = $1 AND j.code = $4)) \
              ORDER BY {ordre} LIMIT 2000"
        ))
        .bind(etab)
        .bind(exercice)
        .bind(etat)
        .bind(journal_code)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::with_capacity(hs.len());
        for h in hs {
            v.push(ecriture_dto(&mut tx, etab, h).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Une écriture (`comptabilite.lire`).
    pub async fn cg_ecriture_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<EcritureDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e = charger_ecriture(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(e)
    }

    /// Balance des écritures **validées** d'un exercice (`comptabilite.lire`) : débit et crédit cumulés par compte.
    pub async fn cg_balance_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
    ) -> Result<Vec<BalanceLigneDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, i64, i64)> = sqlx::query_as(
            "SELECT c.numero, c.libelle, COALESCE(sum(l.debit_centimes), 0)::BIGINT, COALESCE(sum(l.credit_centimes), 0)::BIGINT \
               FROM ent_cg_ecriture_ligne l \
               JOIN ent_cg_ecriture e ON e.etablissement_id = l.etablissement_id AND e.id = l.ecriture_id \
               JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id AND c.id = l.compte_id \
              WHERE l.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' \
              GROUP BY c.numero, c.libelle ORDER BY c.numero",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(compte_numero, compte_libelle, debit_centimes, credit_centimes)| {
                    BalanceLigneDto {
                        compte_numero,
                        compte_libelle,
                        debit_centimes,
                        credit_centimes,
                    }
                },
            )
            .collect())
    }

    /// Contrôle d'intégrité d'un exercice (`comptabilite.lire`, §9.3, CGA-226 et CGA-228) : continuité de la numérotation, empreintes,
    /// chaînage, équilibre. Ne modifie rien ; le résultat est journalisé.
    pub async fn cg_verifier_integrite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        exercice: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<IntegriteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(exercice)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        let hs: Vec<(Uuid, String, Uuid, i64, NaiveDate, Option<NaiveDate>, Option<String>, String, Option<String>, Option<String>)> =
            sqlx::query_as(
                "SELECT e.id, j.code, e.journal_id, e.numero, e.date_ecriture, e.date_piece, e.piece_ref, e.libelle, e.empreinte, \
                        e.empreinte_precedente \
                   FROM ent_cg_ecriture e JOIN ent_cg_journal j ON j.etablissement_id = e.etablissement_id AND j.id = e.journal_id \
                  WHERE e.etablissement_id = $1 AND e.exercice_id = $2 AND e.etat = 'validee' ORDER BY e.journal_id, e.numero",
            )
            .bind(etab)
            .bind(exercice)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut anomalies = Vec::new();
        let mut dernier: BTreeMap<Uuid, (i64, Option<String>)> = BTreeMap::new();
        for (
            id,
            code,
            journal,
            numero,
            date_ecriture,
            date_piece,
            piece_ref,
            libelle,
            emp,
            emp_prec,
        ) in &hs
        {
            let attendu = dernier.get(journal).map(|(n, _)| n + 1).unwrap_or(1);
            if *numero != attendu {
                anomalies.push(AnomalieDto {
                    code: "trou_numerotation".into(),
                    journal_code: code.clone(),
                    numero: Some(*numero),
                });
            }
            let precedente = dernier.get(journal).and_then(|(_, e)| e.clone());
            if emp_prec != &precedente {
                anomalies.push(AnomalieDto {
                    code: "chainage_rompu".into(),
                    journal_code: code.clone(),
                    numero: Some(*numero),
                });
            }
            let lignes = lignes_de(&mut tx, etab, *id).await?;
            let d: i64 = lignes.iter().map(|l| l.debit_centimes).sum();
            let c: i64 = lignes.iter().map(|l| l.credit_centimes).sum();
            if d != c || lignes.len() < 2 {
                anomalies.push(AnomalieDto {
                    code: "desequilibre".into(),
                    journal_code: code.clone(),
                    numero: Some(*numero),
                });
            }
            let forme: Vec<(i16, String, String, i64, i64)> = lignes
                .iter()
                .map(|l| {
                    (
                        l.ordre,
                        l.compte_numero.clone(),
                        l.tiers_numero.clone().unwrap_or_default(),
                        l.debit_centimes,
                        l.credit_centimes,
                    )
                })
                .collect();
            let recalcul = empreinte(
                etab,
                exercice,
                code,
                *numero,
                *date_ecriture,
                *date_piece,
                piece_ref.as_deref(),
                libelle,
                &forme,
                emp_prec.as_deref(),
            );
            if emp.as_deref() != Some(recalcul.as_str()) {
                anomalies.push(AnomalieDto {
                    code: "empreinte_invalide".into(),
                    journal_code: code.clone(),
                    numero: Some(*numero),
                });
            }
            dernier.insert(*journal, (*numero, emp.clone()));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "integrite_controlee",
            Some(exercice),
            Some(if anomalies.is_empty() {
                "conforme"
            } else {
                "anomalies"
            }),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(IntegriteDto {
            exercice_id: exercice,
            ecritures_controlees: i64::try_from(hs.len()).unwrap_or(i64::MAX),
            anomalies,
        })
    }
}

async fn exercice_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<ExerciceDto, EntDbError> {
    let (du, au, etat): (NaiveDate, NaiveDate, String) = sqlx::query_as(
        "SELECT du, au, etat FROM ent_cg_exercice WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let p: Vec<(Uuid, NaiveDate, NaiveDate, String)> = sqlx::query_as(
        "SELECT id, debut, fin, etat FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 ORDER BY debut",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(ExerciceDto {
        id,
        du,
        au,
        etat,
        periodes: p
            .into_iter()
            .map(|(id, debut, fin, etat)| PeriodeDto {
                id,
                debut,
                fin,
                etat,
            })
            .collect(),
    })
}

/// Écriture inverse d'une écriture validée, validée aussitôt, dans la transaction de l'appelant (qui a vérifié les droits et le
/// motif). Rend l'identifiant de la contrepassation.
pub(crate) async fn contrepasser_une(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    ecriture: Uuid,
    date_voulue: Option<NaiveDate>,
    motif: &str,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    let h: Option<EnteteEcriture> = sqlx::query_as(&format!(
        "SELECT {COLONNES_ENTETE} FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(ecriture)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let h = h.ok_or_else(introuvable)?;
    if h.etat != "validee" {
        return Err(conflit("seule une écriture validée se contrepasse"));
    }
    if h.contrepasse_ecriture_id.is_some() {
        return Err(conflit(
            "une contrepassation ne se contrepasse pas : saisir l'écriture juste",
        ));
    }
    let deja: Option<bool> = sqlx::query_scalar(
        "SELECT true FROM ent_cg_ecriture WHERE etablissement_id = $1 AND contrepasse_ecriture_id = $2",
    )
    .bind(etab)
    .bind(ecriture)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if deja.is_some() {
        return Err(conflit("cette écriture est déjà contrepassée"));
    }
    let jour = match date_voulue {
        Some(d) => d,
        None => jour_paris(conn, maintenant).await?,
    };
    let (date, exercice) = date_et_exercice(conn, etab, h.entite_id, jour).await?;
    let nouvelle = Uuid::new_v4();
    let numero_origine = h.numero.unwrap_or_default();
    let code: String = sqlx::query_scalar(
        "SELECT code FROM ent_cg_journal WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(h.journal_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let libelle: String = format!("Contrepassation {code}-{numero_origine} : {motif}")
        .chars()
        .take(200)
        .collect();
    sqlx::query(
        "INSERT INTO ent_cg_ecriture (id, etablissement_id, entite_id, exercice_id, journal_id, date_ecriture, date_piece, libelle, \
                origine_type, origine_id, origine_version, contrepasse_ecriture_id, cree_par_user_id, cree_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'contrepassation', $9, 1, $9, $10, $11)",
    )
    .bind(nouvelle)
    .bind(etab)
    .bind(h.entite_id)
    .bind(exercice)
    .bind(h.journal_id)
    .bind(date)
    .bind(jour)
    .bind(&libelle)
    .bind(ecriture)
    .bind(actor)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_cg_ecriture_ligne (id, etablissement_id, ecriture_id, ordre, compte_id, tiers_id, libelle, \
                debit_centimes, credit_centimes, echeance) \
         SELECT gen_random_uuid(), etablissement_id, $3, ordre, compte_id, tiers_id, libelle, credit_centimes, debit_centimes, NULL \
           FROM ent_cg_ecriture_ligne WHERE etablissement_id = $1 AND ecriture_id = $2",
    )
    .bind(etab)
    .bind(ecriture)
    .bind(nouvelle)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    valider_une(conn, etab, actor, nouvelle, maintenant).await?;
    geste(
        conn,
        etab,
        actor,
        "ecriture_contrepassee",
        Some(ecriture),
        None,
        maintenant,
    )
    .await?;
    Ok(nouvelle)
}

/// Valide une écriture en brouillard : contrôles de service (messages clairs), puis numéro, empreinte, état. Les gardes de base
/// (déclencheurs de 2964) répètent les contrôles : aucune validation ne leur échappe.
pub(crate) async fn valider_une(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let h: Option<EnteteEcriture> = sqlx::query_as(&format!(
        "SELECT {COLONNES_ENTETE} FROM ent_cg_ecriture WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let h = h.ok_or_else(introuvable)?;
    if h.etat != "brouillard" {
        return Err(conflit("écriture déjà validée"));
    }
    let lignes = lignes_de(conn, etab, id).await?;
    let d: i64 = lignes.iter().map(|l| l.debit_centimes).sum();
    let c: i64 = lignes.iter().map(|l| l.credit_centimes).sum();
    if lignes.len() < 2 || d != c || d == 0 {
        return Err(refus("écriture déséquilibrée : elle ne se valide pas"));
    }
    let (jcode, jtype): (String, String) = sqlx::query_as(
        "SELECT code, type FROM ent_cg_journal WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(h.journal_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if jcode == crate::comptabilite_inventaire::JOURNAL
        && h.saisie_manuelle
        && h.cree_par_user_id == actor
        && crate::comptabilite_inventaire::reglages_cloture(conn, etab)
            .await?
            .inventaire_double_validation
    {
        return Err(conflit(
            "écriture d'inventaire : la validation revient à une autre personne que son auteur",
        ));
    }
    if h.piece_ref.is_none() && jtype != "a_nouveaux" && h.contrepasse_ecriture_id.is_none() {
        return Err(refus("écriture sans pièce (R-CG13)"));
    }
    let periode: Option<String> = sqlx::query_scalar(
        "SELECT etat FROM ent_cg_periode WHERE etablissement_id = $1 AND exercice_id = $2 AND $3 BETWEEN debut AND fin",
    )
    .bind(etab)
    .bind(h.exercice_id)
    .bind(h.date_ecriture)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if periode.as_deref() != Some("ouverte") {
        return Err(conflit("période comptable close : aucune écriture (R-CG8)"));
    }
    let incomplete: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM (SELECT l.id, s.axe_id, sum(a.montant_centimes) AS parts, max(l.debit_centimes + l.credit_centimes) AS montant \
                FROM ent_cg_ecriture_analytique a \
                JOIN ent_cg_section s ON s.etablissement_id = a.etablissement_id AND s.id = a.section_id \
                JOIN ent_cg_ecriture_ligne l ON l.etablissement_id = a.etablissement_id AND l.id = a.ligne_id \
               WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 GROUP BY l.id, s.axe_id) x WHERE x.parts <> x.montant)",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if incomplete {
        return Err(refus("répartition analytique incomplète : chaque axe renseigné couvre le montant de la ligne"));
    }
    if h.saisie_manuelle
        && crate::individu::meme_individu(conn, etab, h.cree_par_user_id, actor).await?
    {
        let seuil: Option<i64> =
            sqlx::query_scalar("SELECT seuil_double_validation_centimes FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(h.entite_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        let sensible: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_ecriture_ligne l JOIN ent_cg_compte c ON c.etablissement_id = l.etablissement_id \
                AND c.id = l.compte_id WHERE l.etablissement_id = $1 AND l.ecriture_id = $2 AND c.sensible)",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if sensible || seuil.is_some_and(|s| d >= s) {
            return Err(EntDbError::Refus(
                crate::service::RefusMetier::Interdit,
                "une saisie sensible ou au dessus du seuil ne se valide pas par son auteur (R-CG23)",
            ));
        }
    }
    // Numéro continu et chaînage : le compteur est verrouillé jusqu'à la fin de la transaction.
    let cle = format!("ecriture:{}:{}", h.journal_id, h.exercice_id);
    let numero = compteur_suivant(conn, etab, h.entite_id, &cle).await?;
    let precedente: Option<String> = if numero > 1 {
        sqlx::query_scalar(
            "SELECT empreinte FROM ent_cg_ecriture WHERE etablissement_id = $1 AND journal_id = $2 AND exercice_id = $3 \
                AND numero = $4 AND etat = 'validee'",
        )
        .bind(etab)
        .bind(h.journal_id)
        .bind(h.exercice_id)
        .bind(numero - 1)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .flatten()
    } else {
        None
    };
    if numero > 1 && precedente.is_none() {
        return Err(conflit(
            "chaînage impossible : l'écriture précédente du journal manque",
        ));
    }
    let forme: Vec<(i16, String, String, i64, i64)> = lignes
        .iter()
        .map(|l| {
            (
                l.ordre,
                l.compte_numero.clone(),
                l.tiers_numero.clone().unwrap_or_default(),
                l.debit_centimes,
                l.credit_centimes,
            )
        })
        .collect();
    let emp = empreinte(
        etab,
        h.exercice_id,
        &jcode,
        numero,
        h.date_ecriture,
        h.date_piece,
        h.piece_ref.as_deref(),
        &h.libelle,
        &forme,
        precedente.as_deref(),
    );
    sqlx::query(
        "UPDATE ent_cg_ecriture SET etat = 'validee', numero = $3, valide_le = $4, valide_par_user_id = $5, empreinte = $6, \
                empreinte_precedente = $7 WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .bind(numero)
    .bind(maintenant)
    .bind(actor)
    .bind(&emp)
    .bind(precedente.as_deref())
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    geste(
        conn,
        etab,
        actor,
        "ecriture_validee",
        Some(id),
        None,
        maintenant,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fin_de_mois_gere_les_annees_bissextiles_et_decembre() {
        let d = |y, m, j| NaiveDate::from_ymd_opt(y, m, j).unwrap();
        assert_eq!(fin_de_mois(d(2028, 2, 10)), d(2028, 2, 29));
        assert_eq!(fin_de_mois(d(2027, 2, 1)), d(2027, 2, 28));
        assert_eq!(fin_de_mois(d(2026, 12, 31)), d(2026, 12, 31));
        assert_eq!(fin_de_mois(d(2026, 9, 1)), d(2026, 9, 30));
    }

    #[test]
    fn prefixe_significatif_retire_les_zeros_de_fin() {
        assert_eq!(prefixe_significatif("706100"), "7061");
        assert_eq!(prefixe_significatif("512000"), "512");
    }

    #[test]
    fn empreinte_depend_du_contenu_et_de_la_precedente() {
        let etab = Uuid::nil();
        let ex = Uuid::nil();
        let d = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap();
        let l = vec![
            (
                1i16,
                "411000".to_string(),
                "C000001".to_string(),
                100i64,
                0i64,
            ),
            (2, "706000".into(), String::new(), 0, 100),
        ];
        let base = empreinte(
            etab,
            ex,
            "VT",
            1,
            d,
            Some(d),
            Some("F1"),
            "Facture",
            &l,
            None,
        );
        assert_eq!(base.len(), 64);
        assert_eq!(
            base,
            empreinte(
                etab,
                ex,
                "VT",
                1,
                d,
                Some(d),
                Some("F1"),
                "Facture",
                &l,
                None
            )
        );
        assert_ne!(
            base,
            empreinte(
                etab,
                ex,
                "VT",
                2,
                d,
                Some(d),
                Some("F1"),
                "Facture",
                &l,
                None
            )
        );
        assert_ne!(
            base,
            empreinte(
                etab,
                ex,
                "VT",
                1,
                d,
                Some(d),
                Some("F1"),
                "Facture",
                &l,
                Some(&base)
            )
        );
        let mut l2 = l.clone();
        l2[0].3 = 101;
        assert_ne!(
            base,
            empreinte(
                etab,
                ex,
                "VT",
                1,
                d,
                Some(d),
                Some("F1"),
                "Facture",
                &l2,
                None
            )
        );
    }
}
