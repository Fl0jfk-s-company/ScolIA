//! Paiements, lot P4 : R-transactions SEPA (`docs/socles/25_PAIEMENTS.md` §7.5 ; R-P4, R-P7, Q-F21).
//!
//! * **reject** (avant règlement) : prélèvement rejeté, échéance rouverte, motif normalisé, avis expliqué au payeur ; retour au
//!   paiement manuel après 2 rejets sur 365 jours ou motif définitif ; re-présentation seulement par une **pré-notification
//!   spécifique** (`representer_rtransaction`).
//! * **return** (≤ 5 jours ouvrés après le règlement) : **contre-passation** de l'encaissement (écriture de sens contraire sur la
//!   même facture), quittance annulée par **pièce d'annulation**, lettrage défait.
//! * **refund** : 8 semaines (sans condition) ou 13 mois (non autorisé) ; mandat **suspendu**, **enquête** avec la preuve de
//!   signature, **aucune relance automatique pendant 10 jours**.
//! * **reversal** (erreur de l'établissement, N3, ≤ 5 jours ouvrés) et **revocation** (avant règlement, d'une ligne ou d'un lot).
//! * Frais de rejet : **0 par défaut** (Q-F21) ; jamais sur un motif imputable à l'établissement ; un seul point d'entrée
//!   (`finances_sepa::facturer_frais`, désactivé).
//! * Le motif vient d'un **référentiel versionné** (`REFERENTIEL_VERSION`), conservé avec chaque R-transaction.
//!
//! Aucun IBAN n'est lu ni écrit ici. Les événements `paiements.rtransaction_*` ne portent que des identifiants.

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::paiements_rtransactions::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_comptes_eleve::mandat_a_prelever;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, echeances_couvertes, euros, facture_row, introuvable, invalide,
    notifier_payeurs, params_tx, poser_mode, prochain_numero, publier_finance, verrou_foyer,
    FactureRow, SELECT_FACTURE,
};
use crate::outbox::Causalite;
use crate::paiements_creancier::{
    completer_preuve, evt, motif_valide, nom_foyer, DELAI_MIN_JOURS, EVT_PRENOTIFICATION,
    EVT_PRENOTIFICATION_PROUVEE,
};
use crate::paiements_pain008::{est_jour_ouvre, jour_ouvre_suivant_ou_egal};
use crate::service::{EntDbError, PgEnt};

/// Version du référentiel des motifs (liste ISO 20022 `ExternalReturnReason1Code` / `ExternalReversalReason1Code`, extraits utiles).
pub const REFERENTIEL_VERSION: &str = "iso20022-2026.12";
/// Un *return* se reçoit au plus 5 jours ouvrés après le règlement ; un *reversal* aussi.
pub const DELAI_RETURN_JOURS_OUVRES: u32 = 5;
/// Remboursement sans condition : 8 semaines après le débit ; non autorisé : 13 mois.
pub const REMBOURSEMENT_SEMAINES: i64 = 8;
pub const REMBOURSEMENT_MOIS_NON_AUTORISE: u32 = 13;
/// Aucune relance automatique pendant ce délai après un remboursement.
pub const PAUSE_RELANCES_JOURS: i64 = 10;
/// Fenêtre de décompte des rejets pour le retour au paiement manuel (R-P7).
pub const FENETRE_REJETS_JOURS: i64 = 365;

pub const EVT_RTRANSACTION: &str = "paiements.rtransaction_enregistree";
pub const EVT_ENQUETE: &str = "paiements.rtransaction_enquete";
pub const EVT_REPRESENTATION: &str = "paiements.rtransaction_representation";

pub const TYPES: [&str; 5] = ["reject", "return", "refund", "reversal", "revocation"];

pub struct Motif {
    pub code: &'static str,
    pub libelle: &'static str,
    /// La re-présentation n'a pas de sens (compte clos, décès, mandat absent…).
    pub definitif: bool,
    /// Imputable à l'établissement : jamais de frais, jamais compté contre la famille.
    pub cause_etablissement: bool,
    pub types: &'static [&'static str],
}

const BANQUE: &[&str] = &["reject", "return"];
const ETABLISSEMENT: &[&str] = &["reversal", "revocation"];

const fn m(
    code: &'static str,
    libelle: &'static str,
    definitif: bool,
    cause: bool,
    types: &'static [&'static str],
) -> Motif {
    Motif {
        code,
        libelle,
        definitif,
        cause_etablissement: cause,
        types,
    }
}

/// Référentiel versionné des motifs (remplace la liste « en dur » de `finances_calcul::motif_rejet`, dont il reprend les libellés).
pub const REFERENTIEL: &[Motif] = &[
    m("AC01", "Numéro de compte incorrect", true, false, BANQUE),
    m("AC04", "Compte clôturé", true, false, BANQUE),
    m("AC06", "Compte bloqué", true, false, BANQUE),
    m(
        "AG01",
        "Prélèvement interdit sur ce compte",
        true,
        false,
        BANQUE,
    ),
    m(
        "AG02",
        "Code opération bancaire invalide",
        false,
        true,
        BANQUE,
    ),
    m("AM04", "Provision insuffisante", false, false, BANQUE),
    m("AM05", "Opération en double", false, false, BANQUE),
    m(
        "BE05",
        "Identifiant du créancier non reconnu",
        false,
        true,
        BANQUE,
    ),
    m("DT01", "Date invalide", false, true, BANQUE),
    m("FF05", "Code de prélèvement incorrect", false, true, BANQUE),
    m(
        "MD01",
        "Absence de mandat",
        true,
        false,
        &["reject", "return", "refund"],
    ),
    m(
        "MD02",
        "Données du mandat incorrectes ou manquantes",
        true,
        true,
        BANQUE,
    ),
    m(
        "MD06",
        "Contestation du débiteur (remboursement)",
        false,
        false,
        &["return", "refund"],
    ),
    m("MD07", "Débiteur décédé", true, false, BANQUE),
    m(
        "MS02",
        "Refus du débiteur",
        false,
        false,
        &["reject", "return", "refund"],
    ),
    m("MS03", "Raison non communiquée", false, false, BANQUE),
    m("RC01", "BIC incorrect", false, false, BANQUE),
    m("RR01", "Raison réglementaire", true, false, BANQUE),
    m("RR02", "Raison réglementaire", true, false, BANQUE),
    m("RR03", "Raison réglementaire", true, false, BANQUE),
    m("RR04", "Raison réglementaire", true, false, BANQUE),
    m(
        "SL01",
        "Service spécifique de la banque du débiteur",
        false,
        false,
        BANQUE,
    ),
    m(
        "SP01",
        "Paiement arrêté par le débiteur",
        false,
        false,
        BANQUE,
    ),
    m("TM01", "Remise hors délai", false, true, BANQUE),
    // Gestes de l'établissement (pain.007).
    m("DUPL", "Prélèvement en double", false, true, ETABLISSEMENT),
    m("AM09", "Montant erroné", false, true, ETABLISSEMENT),
    m(
        "TECH",
        "Erreur technique de l'établissement",
        false,
        true,
        ETABLISSEMENT,
    ),
    m("CUST", "Demande du payeur", false, true, ETABLISSEMENT),
    m("FRAD", "Fraude", false, true, ETABLISSEMENT),
];

pub fn motif_du_referentiel(code: &str) -> Option<&'static Motif> {
    let c = code.trim().to_ascii_uppercase();
    REFERENTIEL.iter().find(|x| x.code == c)
}

pub fn referentiel_dto() -> ReferentielMotifsDto {
    ReferentielMotifsDto {
        version: REFERENTIEL_VERSION.to_string(),
        motifs: REFERENTIEL
            .iter()
            .map(|x| MotifReferentielDto {
                code: x.code.into(),
                libelle: x.libelle.into(),
                definitif: x.definitif,
                cause_etablissement: x.cause_etablissement,
                types: x.types.iter().map(|t| (*t).to_string()).collect(),
            })
            .collect(),
    }
}

// ── Règles pures ────────────────────────────────────────────────────────────────────────────────────────────────

/// Jours ouvrés TARGET écoulés après `depart`, jusqu'à `fin` inclus (0 si `fin` ≤ `depart`).
pub fn jours_ouvres_entre(depart: NaiveDate, fin: NaiveDate) -> u32 {
    let mut n = 0;
    let mut j = depart;
    while j < fin {
        j += Duration::days(1);
        if est_jour_ouvre(j) {
            n += 1;
        }
    }
    n
}

/// `date` + `mois` mois (le dernier jour du mois si le jour n'existe pas).
pub fn ajouter_mois(date: NaiveDate, mois: u32) -> NaiveDate {
    let total = date.year() * 12 + (date.month0() as i32) + mois as i32;
    let (a, m) = (total.div_euclid(12), total.rem_euclid(12) as u32 + 1);
    let mut jour = date.day();
    loop {
        if let Some(d) = NaiveDate::from_ymd_opt(a, m, jour) {
            return d;
        }
        jour -= 1;
    }
}

/// Dernier jour ouvré **avant** `date` : la banque reçoit une révocation au plus tard la veille ouvrée du règlement (D-1).
pub fn veille_ouvree(date: NaiveDate) -> NaiveDate {
    let mut j = date - Duration::days(1);
    while !est_jour_ouvre(j) {
        j -= Duration::days(1);
    }
    j
}

/// Libellé donné à la famille : un décès ne s'annonce pas dans un avis automatique ; la comptabilité lit le motif exact.
pub fn libelle_famille(code: &str, libelle: &str) -> String {
    match code {
        "MD07" => "motif communiqué par votre banque".to_string(),
        _ => libelle.to_string(),
    }
}

/// Fenêtre d'un remboursement : `8_semaines` (sans condition), `13_mois` (non autorisé), sinon refus.
pub fn fenetre_remboursement(
    date_reglement: NaiveDate,
    recue_le: NaiveDate,
) -> Result<&'static str, EntDbError> {
    if recue_le < date_reglement {
        return Err(invalide(
            "un remboursement ne précède pas le règlement du prélèvement",
        ));
    }
    if recue_le <= date_reglement + Duration::weeks(REMBOURSEMENT_SEMAINES) {
        Ok("8_semaines")
    } else if recue_le <= ajouter_mois(date_reglement, REMBOURSEMENT_MOIS_NON_AUTORISE) {
        Ok("13_mois")
    } else {
        Err(invalide("au-delà de 13 mois après le débit, la banque ne peut plus rembourser : aucune R-transaction à enregistrer"))
    }
}

/// Retour au paiement manuel (R-P7) : motif définitif ou deuxième rejet imputable à la famille sur 365 jours ; jamais pour une
/// cause imputable à l'établissement. `precedents` : rejets déjà comptés contre ce foyer sur la fenêtre.
pub fn raison_paiement_manuel(
    definitif: bool,
    cause_etablissement: bool,
    precedents: i64,
    seuil: i64,
    libelle: &str,
) -> Option<String> {
    if cause_etablissement {
        return None;
    }
    if definitif {
        return Some(format!(
            "{libelle} : ce motif est définitif, le prélèvement ne peut pas être représenté"
        ));
    }
    if precedents + 1 >= seuil.max(1) {
        return Some(format!(
            "{} rejet(s) en moins de 12 mois (dernier motif : {libelle}) : retour au paiement manuel",
            precedents + 1
        ));
    }
    None
}

/// Frais de rejet : 0 par défaut (Q-F21) ; jamais sur un motif imputable à l'établissement ni sur un geste de l'établissement.
pub fn frais_applicables(
    parametre_centimes: i64,
    cause_etablissement: bool,
    type_rtr: &str,
) -> i64 {
    if cause_etablissement || !matches!(type_rtr, "reject" | "return") {
        0
    } else {
        parametre_centimes.max(0)
    }
}

/// Le texte donné au payeur : ce qui s'est passé, pourquoi, et ce qui se passe maintenant.
pub fn explication_payeur(
    type_rtr: &str,
    montant: i64,
    libelle: &str,
    suite: &str,
    raison_manuel: Option<&str>,
    mandat_suspendu: bool,
    cause_etablissement: bool,
) -> String {
    let m = euros(montant);
    let debut = match type_rtr {
        "reject" => format!("Le prélèvement de {m} a été rejeté par votre banque ({libelle})."),
        "return" => format!("Le prélèvement de {m} a été retourné par votre banque ({libelle}) : la somme a été re-créditée sur votre compte."),
        "refund" => format!("Le prélèvement de {m} a été remboursé à votre demande ({libelle}). La somme est de nouveau due."),
        "reversal" => format!("Le prélèvement de {m} a été annulé par l'établissement ({libelle}) : la somme est re-créditée sur votre compte."),
        _ => format!("Le prélèvement de {m} annoncé a été retiré avant le règlement ({libelle}) : il ne sera pas débité."),
    };
    let fin = if let Some(r) = raison_manuel {
        format!("{r}. Merci de régler cette échéance par un autre moyen ; les prochaines échéances ne seront plus prélevées.")
    } else if mandat_suspendu {
        "Votre mandat est suspendu le temps de vérifier la signature : aucun prélèvement ne sera présenté d'ici là. Merci de régler cette échéance par un autre moyen. Aucune relance ne vous sera envoyée pendant 10 jours.".to_string()
    } else if suite == "representation" {
        if cause_etablissement {
            "Cette erreur est de notre fait : aucun frais ne vous est demandé. L'échéance sera annoncée de nouveau avant tout nouveau prélèvement.".to_string()
        } else {
            "L'échéance sera annoncée de nouveau (nouvelle pré-notification) avant tout nouveau prélèvement, ou vous pouvez la régler par un autre moyen.".to_string()
        }
    } else {
        "L'échéance est de nouveau à régler.".to_string()
    };
    format!("{debut} {fin}")
}

// ── Lignes SQL ──────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct LigneRtr {
    id: Uuid,
    numero: i64,
    r#type: String,
    prelevement_id: Uuid,
    lot_id: Option<Uuid>,
    foyer_id: Uuid,
    foyer: Option<String>,
    facture_id: Uuid,
    echeance_id: Option<Uuid>,
    montant_centimes: i64,
    date_reglement: NaiveDate,
    recue_le: NaiveDate,
    delai_ouvres: Option<i32>,
    fenetre: Option<String>,
    code_motif: String,
    libelle_motif: String,
    referentiel_version: String,
    definitif: bool,
    cause_etablissement: bool,
    motif_saisie: Option<String>,
    frais_centimes: i64,
    suite: String,
    raison_manuel: Option<String>,
    mandat_suspendu: bool,
    contrepassation_id: Option<Uuid>,
    pause_relances_jusqu: Option<NaiveDate>,
    explication: String,
    saisi_le: DateTime<Utc>,
    quittance_annulee: bool,
}

const SELECT_RTR: &str = "SELECT r.id, r.numero, r.type, r.prelevement_id, r.lot_id, r.foyer_id, fo.libelle AS foyer, r.facture_id, r.echeance_id,
        r.montant_centimes, r.date_reglement, r.recue_le, r.delai_ouvres, r.fenetre, r.code_motif, r.libelle_motif, r.referentiel_version,
        r.definitif, r.cause_etablissement, r.motif_saisie, r.frais_centimes, r.suite, r.raison_manuel, r.mandat_suspendu,
        r.contrepassation_id, r.pause_relances_jusqu, r.explication, r.saisi_le,
        EXISTS (SELECT 1 FROM ent_pay_quittance_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.rtransaction_id = r.id) AS quittance_annulee
   FROM ent_pay_rtransaction r
   LEFT JOIN ent_foyer fo ON fo.id = r.foyer_id AND fo.etablissement_id = r.etablissement_id";

#[derive(sqlx::FromRow)]
struct LigneEnquete {
    id: Uuid,
    statut: String,
    ouverte_le: DateTime<Utc>,
    preuve_mode: Option<String>,
    preuve_signe_le: Option<DateTime<Utc>>,
    preuve_texte_sha256: Option<String>,
    preuve_canal: Option<String>,
    conclusion: Option<String>,
    close_le: Option<DateTime<Utc>>,
}

async fn dto_rtr(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneRtr,
) -> Result<RtransactionDto, EntDbError> {
    let e: Option<LigneEnquete> = sqlx::query_as(
        "SELECT id, statut, ouverte_le, preuve_mode, preuve_signe_le, preuve_texte_sha256, preuve_canal, conclusion, close_le
           FROM ent_pay_rtr_enquete WHERE etablissement_id = $1 AND rtransaction_id = $2",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(RtransactionDto {
        id: l.id,
        numero: l.numero,
        type_rtransaction: l.r#type,
        prelevement_id: l.prelevement_id,
        lot_id: l.lot_id,
        foyer_id: l.foyer_id,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        facture_id: l.facture_id,
        echeance_id: l.echeance_id,
        montant_centimes: l.montant_centimes,
        date_reglement: l.date_reglement,
        recue_le: l.recue_le,
        delai_ouvres: l.delai_ouvres,
        fenetre: l.fenetre,
        code_motif: l.code_motif,
        libelle_motif: l.libelle_motif,
        referentiel_version: l.referentiel_version,
        definitif: l.definitif,
        cause_etablissement: l.cause_etablissement,
        motif_saisie: l.motif_saisie,
        frais_centimes: l.frais_centimes,
        suite: l.suite,
        raison_manuel: l.raison_manuel,
        mandat_suspendu: l.mandat_suspendu,
        encaissement_contrepasse: l.contrepassation_id.is_some(),
        quittance_annulee: l.quittance_annulee,
        pause_relances_jusqu: l.pause_relances_jusqu,
        explication: l.explication,
        saisi_le: l.saisi_le,
        enquete: e.map(|e| EnqueteDto {
            id: e.id,
            statut: e.statut,
            ouverte_le: e.ouverte_le,
            preuve_mode: e.preuve_mode,
            preuve_signe_le: e.preuve_signe_le,
            preuve_texte_sha256: e.preuve_texte_sha256,
            preuve_canal: e.preuve_canal,
            conclusion: e.conclusion,
            close_le: e.close_le,
        }),
    })
}

async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<RtransactionDto, EntDbError> {
    let l: LigneRtr = sqlx::query_as(&format!(
        "{SELECT_RTR} WHERE r.etablissement_id = $1 AND r.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    dto_rtr(conn, etab, l).await
}

/// Frais de rejet : voir `finances_sepa::facturer_frais` (désactivé, F0). Un seul point d'entrée.
type FraisFacture = Option<Uuid>;

#[derive(sqlx::FromRow)]
struct LignePrelevement {
    foyer_id: Uuid,
    facture_id: Uuid,
    echeance_id: Option<Uuid>,
    montant_centimes: i64,
    date_execution: NaiveDate,
    statut: String,
    mandat_id: Uuid,
    lot_id: Option<Uuid>,
    encaissement_id: Option<Uuid>,
}

// ── Cœur : une R-transaction, dans la transaction de l'appelant ─────────────────────────────────────────────────

impl PgEnt {
    /// Enregistre une R-transaction (toutes natures) et en applique les effets, dans la transaction `tx`. `jour` est injecté.
    pub(crate) async fn rtransaction_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EnregistrerRtransactionBody,
        jour: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let type_rtr = b.type_rtransaction.trim().to_ascii_lowercase();
        if !TYPES.contains(&type_rtr.as_str()) {
            return Err(invalide(
                "nature de R-transaction : reject, return, refund, reversal ou revocation",
            ));
        }
        let motif = motif_du_referentiel(&b.code)
            .ok_or(invalide("code de motif inconnu du référentiel"))?;
        if !motif.types.contains(&type_rtr.as_str()) {
            return Err(invalide(
                "ce code de motif ne s'applique pas à cette nature de R-transaction",
            ));
        }
        let geste_etab = ETABLISSEMENT.contains(&type_rtr.as_str());
        let motif_saisie = match (geste_etab, b.motif.as_deref()) {
            (true, m) => Some(motif_valide(m.unwrap_or(""))?),
            (false, Some(m)) if !m.trim().is_empty() => Some(motif_valide(m)?),
            _ => None,
        };
        let recue_le = b.recue_le.unwrap_or(jour);
        if recue_le > jour {
            return Err(invalide("la date de l'avis ne peut pas être dans le futur"));
        }
        let p: LignePrelevement = sqlx::query_as(
            "SELECT foyer_id, facture_id, echeance_id, montant_centimes, date_execution, statut, mandat_id, lot_id, encaissement_id
               FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(b.prelevement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        verrou_foyer(&mut *tx, etab, p.foyer_id).await?;
        let (deja,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_rtransaction WHERE etablissement_id = $1 AND prelevement_id = $2")
            .bind(etab)
            .bind(b.prelevement_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja > 0 {
            return Err(conflit(
                "une R-transaction est déjà enregistrée pour ce prélèvement",
            ));
        }
        // États et délais propres à chaque nature.
        let regle = p.statut == "execute"
            || (p.statut == "exporte"
                && p.date_execution <= recue_le
                && type_rtr != "reject"
                && type_rtr != "revocation");
        let mut delai_ouvres: Option<i32> = None;
        let mut fenetre: Option<&'static str> = None;
        match type_rtr.as_str() {
            "reject" => {
                if p.statut != "exporte" {
                    return Err(conflit(
                        "seul un prélèvement exporté (transmis à la banque) peut être rejeté",
                    ));
                }
            }
            "revocation" => {
                if p.statut != "exporte" {
                    return Err(conflit(
                        "seul un prélèvement transmis à la banque et pas encore réglé se révoque",
                    ));
                }
                if jour > veille_ouvree(p.date_execution) {
                    return Err(conflit("la révocation doit parvenir à la banque au plus tard la veille ouvrée du règlement"));
                }
            }
            "return" | "reversal" => {
                if !regle {
                    return Err(conflit("seul un prélèvement déjà réglé peut être retourné ou annulé après règlement"));
                }
                if recue_le < p.date_execution {
                    return Err(invalide("l'avis ne précède pas la date de règlement"));
                }
                let n = jours_ouvres_entre(p.date_execution, recue_le);
                if n > DELAI_RETURN_JOURS_OUVRES {
                    return Err(conflit(if type_rtr == "return" {
                        "plus de 5 jours ouvrés après le règlement : ce n'est plus un retour, c'est un remboursement (enregistrer « refund »)"
                    } else {
                        "une annulation par l'établissement n'est possible que dans les 5 jours ouvrés du règlement"
                    }));
                }
                delai_ouvres = Some(n as i32);
            }
            _ => {
                if !regle {
                    return Err(conflit(
                        "seul un prélèvement déjà réglé peut être remboursé",
                    ));
                }
                fenetre = Some(fenetre_remboursement(p.date_execution, recue_le)?);
            }
        }
        let prm = params_tx(&mut *tx, etab).await?;
        // Compte des rejets de la famille sur 365 jours (hors causes de l'établissement et gestes de l'établissement).
        let (precedents,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fin_rejet r
              WHERE r.etablissement_id = $1 AND r.foyer_id = $2 AND r.traite_le > now() - make_interval(days => $3::int)
                AND NOT EXISTS (SELECT 1 FROM ent_pay_rtransaction t WHERE t.etablissement_id = r.etablissement_id AND t.prelevement_id = r.prelevement_id
                                AND (t.cause_etablissement OR t.type IN ('reversal', 'revocation')))",
        )
        .bind(etab)
        .bind(p.foyer_id)
        .bind(FENETRE_REJETS_JOURS as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let raison_manuel = if geste_etab {
            None
        } else {
            // Raison lue par la famille aussi (mode de paiement, explication) : jamais le décès.
            let court = if motif.code == "MD07" {
                "Prélèvement impossible"
            } else {
                motif.libelle
            };
            raison_paiement_manuel(
                motif.definitif,
                motif.cause_etablissement,
                precedents,
                i64::from(prm.rejets_avant_manuel),
                court,
            )
        };
        let est_refund = type_rtr == "refund";
        let suite = if raison_manuel.is_some() {
            "paiement_manuel"
        } else if est_refund {
            "echeance_rouverte"
        } else {
            "representation"
        };
        let id = Uuid::new_v4();
        // Prélèvement : rejeté (jamais réglé ou re-crédité) ou annulé (révoqué avant règlement).
        sqlx::query("UPDATE ent_fac_sepa_prelevement SET statut = $3, motif_rejet = $4, rejete_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(b.prelevement_id)
            .bind(if type_rtr == "revocation" { "annule" } else { "rejete" })
            .bind(motif.code)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(raison) = &raison_manuel {
            poser_mode(
                &mut *tx,
                etab,
                p.foyer_id,
                "manuel",
                Some(raison),
                Some(actor),
            )
            .await?;
        }
        let frais = frais_applicables(
            prm.frais_rejet_centimes,
            motif.cause_etablissement,
            &type_rtr,
        );
        let frais_facture: FraisFacture = crate::finances_sepa::facturer_frais_rtr(
            &mut *tx,
            etab,
            p.foyer_id,
            frais,
            &format!("Frais de rejet de prélèvement ({})", motif.code),
            &format!("rtransaction:{}:frais", b.prelevement_id),
            actor,
        )
        .await?;
        // Contre-passation : l'argent avait été encaissé.
        let mut contrepassation: Option<Uuid> = None;
        let mut lettrage_defait: Option<String> = None;
        if let (Some(enc), true) = (
            p.encaissement_id,
            matches!(type_rtr.as_str(), "return" | "refund" | "reversal"),
        ) {
            let cid = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, reference, encaisse_at,
                        created_by_user_id, contrepasse_encaissement_id)
                 VALUES ($1, $2, $3, $4, 'prelevement', $5, ($6::DATE)::TIMESTAMPTZ + interval '12 hours', $7, $8)",
            )
            .bind(cid)
            .bind(etab)
            .bind(p.facture_id)
            .bind(-p.montant_centimes)
            .bind(format!("RTR-{id}"))
            .bind(recue_le)
            .bind(actor)
            .bind(enc)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            contrepassation = Some(cid);
            // La facture soldée se rouvre ; le lettrage posé à tort se défait (le code est gardé dans la R-transaction).
            let f = facture_row(&mut *tx, etab, p.facture_id).await?;
            if f.statut == "soldee" && f.reste() > 0 {
                lettrage_defait = sqlx::query_as::<_, (Option<String>,)>(
                    "SELECT max(code) FROM ent_fin_lettrage WHERE etablissement_id = $1 AND facture_id = $2 AND code IS NOT NULL",
                )
                .bind(etab)
                .bind(p.facture_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
                .0;
                sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', soldee_at = NULL WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(p.facture_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                sqlx::query("UPDATE ent_fin_lettrage SET code = NULL WHERE etablissement_id = $1 AND facture_id = $2 AND code IS NOT NULL")
                    .bind(etab)
                    .bind(p.facture_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        // Le trop-perçu né de ce prélèvement a pu servir sur une autre pièce (ou être remboursé) : il redevient dû, comme pour un
        // chèque impayé. Une révocation n'a rien encaissé, donc rien à reprendre.
        if type_rtr != "revocation" {
            let mut pieces = std::collections::BTreeSet::from([p.facture_id]);
            crate::paiements_recouvrement::reprendre_credits_prelevement_tx(
                &mut *tx,
                etab,
                actor,
                role,
                b.prelevement_id,
                p.foyer_id,
                &mut pieces,
            )
            .await?;
            for piece in pieces {
                let f = facture_row(&mut *tx, etab, piece).await?;
                if f.statut == "soldee" && f.reste() > 0 {
                    sqlx::query("UPDATE ent_fac_facture SET statut = 'emise', soldee_at = NULL WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(piece)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    sqlx::query("UPDATE ent_fin_lettrage SET code = NULL WHERE etablissement_id = $1 AND facture_id = $2 AND code IS NOT NULL")
                        .bind(etab)
                        .bind(piece)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                }
            }
        }
        // Mandat suspendu pendant l'enquête d'un remboursement.
        let mut mandat_suspendu = false;
        if est_refund {
            let r = sqlx::query(
                "UPDATE ent_fac_sepa_mandat SET statut = 'suspendu', motif_etat = $3, etat_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'actif'",
            )
            .bind(etab)
            .bind(p.mandat_id)
            .bind(format!("remboursement {} reçu : enquête ouverte", motif.code))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            mandat_suspendu = r.rows_affected() > 0
                || sqlx::query_as::<_, (String,)>("SELECT statut FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(p.mandat_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?
                    .0
                    == "suspendu";
        }
        let pause = est_refund.then(|| recue_le.max(jour) + Duration::days(PAUSE_RELANCES_JOURS));
        let pour_famille = libelle_famille(motif.code, motif.libelle);
        let explication = explication_payeur(
            &type_rtr,
            p.montant_centimes,
            &pour_famille,
            suite,
            raison_manuel.as_deref(),
            mandat_suspendu,
            motif.cause_etablissement,
        );
        // Trace historique (rejets) : alimente l'export comptable (contre-passation 411/512) et la liste des rejets.
        let rejet_id = if type_rtr == "revocation" {
            None
        } else {
            let rid = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_fin_rejet (id, etablissement_id, prelevement_id, foyer_id, facture_id, echeance_id, code_motif, libelle_motif,
                        montant_centimes, frais_centimes, facture_frais_id, suite, traite_par)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
            )
            .bind(rid)
            .bind(etab)
            .bind(b.prelevement_id)
            .bind(p.foyer_id)
            .bind(p.facture_id)
            .bind(p.echeance_id)
            .bind(motif.code)
            .bind(motif.libelle)
            .bind(p.montant_centimes)
            .bind(if frais_facture.is_some() { frais } else { 0 })
            .bind(frais_facture)
            .bind(if suite == "paiement_manuel" { "manuel" } else { "representation" })
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            Some(rid)
        };
        let numero = prochain_numero(&mut *tx, etab, "rtransaction").await?;
        sqlx::query(
            "INSERT INTO ent_pay_rtransaction (id, etablissement_id, numero, type, prelevement_id, lot_id, foyer_id, facture_id, echeance_id, mandat_id,
                    montant_centimes, date_reglement, recue_le, delai_ouvres, fenetre, code_motif, libelle_motif, referentiel_version, definitif,
                    cause_etablissement, motif_saisie, frais_centimes, facture_frais_id, suite, raison_manuel, mandat_suspendu, encaissement_id,
                    contrepassation_id, rejet_id, lettrage_defait, pause_relances_jusqu, explication, saisi_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32,$33)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(&type_rtr)
        .bind(b.prelevement_id)
        .bind(p.lot_id)
        .bind(p.foyer_id)
        .bind(p.facture_id)
        .bind(p.echeance_id)
        .bind(p.mandat_id)
        .bind(p.montant_centimes)
        .bind(p.date_execution)
        .bind(recue_le)
        .bind(delai_ouvres)
        .bind(fenetre)
        .bind(motif.code)
        .bind(motif.libelle)
        .bind(REFERENTIEL_VERSION)
        .bind(motif.definitif)
        .bind(motif.cause_etablissement)
        .bind(&motif_saisie)
        .bind(if frais_facture.is_some() { frais } else { 0 })
        .bind(frais_facture)
        .bind(suite)
        .bind(&raison_manuel)
        .bind(mandat_suspendu)
        .bind(p.encaissement_id)
        .bind(contrepassation)
        .bind(rejet_id)
        .bind(&lettrage_defait)
        .bind(pause)
        .bind(&explication)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Quittance annulée par une pièce d'annulation (la quittance ne se modifie jamais).
        if let (Some(enc), Some(_)) = (p.encaissement_id, contrepassation) {
            let q: Option<(Uuid, String)> = sqlx::query_as("SELECT id, numero FROM ent_fac_quittance WHERE etablissement_id = $1 AND encaissement_id = $2")
                .bind(etab)
                .bind(enc)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            if let Some((qid, qnum)) = q {
                sqlx::query("INSERT INTO ent_pay_quittance_annulation (id, etablissement_id, quittance_id, rtransaction_id, numero, montant_centimes) VALUES ($1,$2,$3,$4,$5,$6)")
                    .bind(Uuid::new_v4())
                    .bind(etab)
                    .bind(qid)
                    .bind(id)
                    .bind(format!("ANN-{qnum}"))
                    .bind(p.montant_centimes)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        if est_refund {
            sqlx::query("INSERT INTO ent_pay_rtr_enquete (id, etablissement_id, rtransaction_id, mandat_id) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(p.mandat_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        // Lot : plus aucun prélèvement en cours.
        if let Some(lot) = p.lot_id {
            self.solder_lot_apres_rtransaction(&mut *tx, etab, lot, actor)
                .await?;
        }
        // Événement (identifiants seulement), avis au payeur, journal.
        let evenement = if type_rtr == "reject" {
            publier_finance(
                &mut *tx,
                etab,
                types::FAC_SEPA_REJET,
                AggregateKind::Facture,
                p.facture_id,
                None,
                json!({ "prelevement_id": b.prelevement_id, "facture_id": p.facture_id, "foyer_id": p.foyer_id, "code": motif.code,
                        "suite": if suite == "paiement_manuel" { "manuel" } else { "representation" }, "frais_facture_id": frais_facture }),
                Some(actor),
                Causalite::default(),
            )
            .await?
            .id
        } else {
            evt(
                &mut *tx,
                etab,
                EVT_RTRANSACTION,
                id,
                Some(actor),
                &[
                    ("nature", type_rtr.clone()),
                    ("code", motif.code.to_string()),
                ],
            )
            .await?
        };
        notifier_payeurs(
            &mut *tx,
            etab,
            p.foyer_id,
            evenement,
            if type_rtr == "reject" {
                "fin.rejet"
            } else {
                "paiements.rtransaction"
            },
            match type_rtr.as_str() {
                "reject" => "Prélèvement rejeté",
                "return" => "Prélèvement retourné",
                "refund" => "Prélèvement remboursé",
                "reversal" => "Prélèvement annulé par l'établissement",
                _ => "Prélèvement retiré avant le règlement",
            },
            &explication,
        )
        .await?;
        let action = if type_rtr == "reject" {
            "prelevement.rejeter".to_string()
        } else {
            format!("rtransaction.{type_rtr}")
        };
        let mut acte = Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            &action,
            "rtransaction",
        )
        .objet(id)
        .foyer(p.foyer_id)
        .montant(p.montant_centimes)
        .detail(&format!(
            "{type_rtr} {} ({}), suite : {suite}",
            motif.code, REFERENTIEL_VERSION
        ));
        if let Some(m) = &motif_saisie {
            acte = acte.motif(m);
        }
        journaliser_tx(&mut *tx, &acte).await?;
        Ok(id)
    }

    /// Un lot remis dont plus aucun prélèvement n'est en cours : exécuté s'il en reste un de réglé, sinon annulé (tout rejeté ou révoqué).
    async fn solder_lot_apres_rtransaction(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        lot: Uuid,
        actor: Uuid,
    ) -> Result<(), EntDbError> {
        let (statut,): (String,) = sqlx::query_as(
            "SELECT statut FROM ent_pay_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if statut != "remis" {
            return Ok(());
        }
        let (en_cours, regles): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE statut IN ('prevu', 'exporte')), count(*) FILTER (WHERE statut = 'execute')
               FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND lot_id = $2",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours > 0 {
            return Ok(());
        }
        if regles > 0 {
            sqlx::query("UPDATE ent_pay_lot SET statut = 'execute', executee_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("UPDATE ent_pay_lot SET statut = 'annule', annule_par = $3, annule_le = now(), annule_motif = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(lot)
                .bind(actor)
                .bind("tous les prélèvements du lot sont rejetés ou révoqués")
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        Ok(())
    }

    // ── Gestes publics ──────────────────────────────────────────────────────────────────────────────────────────

    pub async fn enregistrer_rtransaction_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EnregistrerRtransactionBody,
    ) -> Result<RtransactionDto, EntDbError> {
        self.enregistrer_rtransaction(etab, actor, role, b, aujourd_hui())
            .await
    }

    /// Avis de la banque (reject, return, refund : `facturation.gerer`) ou geste de l'établissement (reversal, revocation :
    /// N3, `facturation.exporter`). Le jour est injecté.
    pub async fn enregistrer_rtransaction(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &EnregistrerRtransactionBody,
        jour: NaiveDate,
    ) -> Result<RtransactionDto, EntDbError> {
        let n3 = matches!(
            b.type_rtransaction.trim().to_ascii_lowercase().as_str(),
            "reversal" | "revocation"
        );
        self.fin_exiger(
            etab,
            actor,
            role,
            if n3 {
                Action::FacturationExporter
            } else {
                Action::FacturationGerer
            },
        )
        .await?;
        let mut tx = self.fin_tx(etab).await?;
        let id = self
            .rtransaction_tx(&mut tx, etab, actor, role, b, jour)
            .await?;
        let d = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn revoquer_lot_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RevoquerLotBody,
    ) -> Result<RapportRevocationLotDto, EntDbError> {
        self.revoquer_lot(etab, actor, role, b, aujourd_hui()).await
    }

    /// Révocation d'un lot remis : toutes ses lignes encore révocables (règlement au-delà de la veille ouvrée) ; les autres sont
    /// laissées en l'état avec leur raison. Un lot dont plus rien n'est en cours s'annule.
    pub async fn revoquer_lot(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RevoquerLotBody,
        jour: NaiveDate,
    ) -> Result<RapportRevocationLotDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let code = b.code.clone().unwrap_or_else(|| "CUST".into());
        let mut tx = self.fin_tx(etab).await?;
        let (statut,): (String,) = sqlx::query_as(
            "SELECT statut FROM ent_pay_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(b.lot_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if statut != "remis" {
            return Err(conflit(
                "seul un lot remis à la banque se révoque (avant la remise, il s'annule)",
            ));
        }
        let lignes: Vec<(Uuid, NaiveDate, String)> = sqlx::query_as(
            "SELECT id, date_execution, end_to_end_id FROM ent_fac_sepa_prelevement
              WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'exporte' ORDER BY created_at, id",
        )
        .bind(etab)
        .bind(b.lot_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut rap = RapportRevocationLotDto::default();
        let mut ids = Vec::new();
        for (pid, date, e2e) in lignes {
            if jour > veille_ouvree(date) {
                rap.laissees.push(format!(
                    "{e2e} : règlement du {} trop proche pour une révocation",
                    date.format("%d/%m/%Y")
                ));
                continue;
            }
            let id = self
                .rtransaction_tx(
                    &mut tx,
                    etab,
                    actor,
                    role,
                    &EnregistrerRtransactionBody {
                        type_rtransaction: "revocation".into(),
                        prelevement_id: pid,
                        code: code.clone(),
                        recue_le: None,
                        motif: Some(motif.clone()),
                    },
                    jour,
                )
                .await?;
            ids.push(id);
        }
        if ids.is_empty() {
            return Err(conflit("aucune ligne de ce lot n'est encore révocable"));
        }
        for id in ids {
            rap.revoquees.push(charger(&mut tx, etab, id).await?);
        }
        let (st,): (String,) = sqlx::query_as(
            "SELECT statut FROM ent_pay_lot WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(b.lot_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        rap.lot_annule = st == "annule";
        tx.commit().await.map_err(db)?;
        Ok(rap)
    }

    pub async fn rtransactions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
        nature: Option<&str>,
    ) -> Result<Vec<RtransactionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LigneRtr> = sqlx::query_as(&format!(
            "{SELECT_RTR} WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.foyer_id = $2) AND ($3::text IS NULL OR r.type = $3)
              ORDER BY r.saisi_le DESC, r.numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(foyer)
        .bind(nature)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for l in lignes {
            out.push(dto_rtr(&mut tx, etab, l).await?);
        }
        Ok(out)
    }

    pub async fn rtransaction_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<RtransactionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        charger(&mut tx, etab, id).await
    }

    /// Ce que la famille voit : les incidents des foyers dont elle est payeur, expliqués. Ni IBAN, ni motif interne.
    pub async fn incidents_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<IncidentFamilleDto>, EntDbError> {
        if !matches!(
            ent_auth::Role::parse(role),
            Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
        ) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        if foyers.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LigneRtr> = sqlx::query_as(&format!(
            "{SELECT_RTR} WHERE r.etablissement_id = $1 AND r.foyer_id = ANY($2) ORDER BY r.saisi_le DESC, r.numero DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(&foyers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|l| IncidentFamilleDto {
                id: l.id,
                numero: l.numero,
                type_rtransaction: l.r#type,
                foyer_id: l.foyer_id,
                foyer: nom_foyer(&l.foyer, l.foyer_id),
                montant_centimes: l.montant_centimes,
                date_reglement: l.date_reglement,
                libelle_motif: if l.cause_etablissement {
                    "Erreur de l'établissement".to_string()
                } else {
                    libelle_famille(&l.code_motif, &l.libelle_motif)
                },
                explication: l.explication,
                suite: l.suite,
                mandat_suspendu: l.mandat_suspendu,
                saisi_le: l.saisi_le,
            })
            .collect())
    }

    // ── Enquête d'un remboursement ──────────────────────────────────────────────────────────────────────────────

    /// Joint à l'enquête la **preuve de signature** du mandat (mode, instant, empreinte du texte signé). Sans preuve conservée
    /// (mandat historique), l'enquête ne peut conclure que « fondée ».
    pub async fn joindre_preuve_enquete_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        rtr: Uuid,
    ) -> Result<RtransactionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, mandat): (String, Uuid) = sqlx::query_as(
            "SELECT statut, mandat_id FROM ent_pay_rtr_enquete WHERE etablissement_id = $1 AND rtransaction_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(rtr)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if statut != "ouverte" {
            return Err(conflit("la preuve est déjà jointe ou l'enquête est close"));
        }
        let preuve: Option<(String, DateTime<Utc>, String, Option<String>)> = sqlx::query_as(
            "SELECT mode, signe_le, texte_sha256, canal FROM ent_fin_mandat_preuve WHERE etablissement_id = $1 AND mandat_id = $2 ORDER BY signe_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(mandat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((mode, signe_le, sha, canal)) = preuve else {
            return Err(conflit("aucune preuve de signature conservée pour ce mandat : l'enquête ne peut conclure que « fondée »"));
        };
        sqlx::query(
            "UPDATE ent_pay_rtr_enquete SET statut = 'preuve_jointe', preuve_mode = $3, preuve_signe_le = $4, preuve_texte_sha256 = $5, preuve_canal = $6,
                    preuve_jointe_par = $7, preuve_jointe_le = now() WHERE etablissement_id = $1 AND rtransaction_id = $2",
        )
        .bind(etab)
        .bind(rtr)
        .bind(mode)
        .bind(signe_le)
        .bind(sha)
        .bind(canal)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            EVT_ENQUETE,
            rtr,
            Some(actor),
            &[("etape", "preuve_jointe".to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "rtransaction.enquete_preuve",
                "rtransaction",
            )
            .objet(rtr),
        )
        .await?;
        let d = charger(&mut tx, etab, rtr).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Conclusion (N3) : fondée → mandat révoqué ; non fondée (preuve jointe obligatoire) → mandat réactivé.
    pub async fn conclure_enquete_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        rtr: Uuid,
        b: &ConclureEnqueteBody,
    ) -> Result<RtransactionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let conclusion = motif_valide(&b.conclusion)?;
        let mut tx = self.fin_tx(etab).await?;
        let (statut, mandat): (String, Uuid) = sqlx::query_as(
            "SELECT statut, mandat_id FROM ent_pay_rtr_enquete WHERE etablissement_id = $1 AND rtransaction_id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(rtr)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if statut.starts_with("close") {
            return Err(conflit("l'enquête est déjà close"));
        }
        if !b.fondee && statut != "preuve_jointe" {
            return Err(conflit("sans preuve de signature jointe, la réclamation ne peut pas être conclue « non fondée »"));
        }
        let (foyer,): (Uuid,) = sqlx::query_as(
            "SELECT foyer_id FROM ent_pay_rtransaction WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(rtr)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        verrou_foyer(&mut tx, etab, foyer).await?;
        sqlx::query("UPDATE ent_pay_rtr_enquete SET statut = $3, conclusion = $4, close_par = $5, close_le = now() WHERE etablissement_id = $1 AND rtransaction_id = $2")
            .bind(etab)
            .bind(rtr)
            .bind(if b.fondee { "close_fondee" } else { "close_non_fondee" })
            .bind(&conclusion)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (etat, texte) = if b.fondee {
            ("revoke", "réclamation fondée : le mandat est révoqué ; l'échéance se règle par un autre moyen ou sur un nouveau mandat signé")
        } else {
            (
                "actif",
                "réclamation non fondée (signature prouvée) : le mandat est réactivé",
            )
        };
        sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = $3, motif_etat = $4, etat_le = now() WHERE etablissement_id = $1 AND id = $2 AND statut = 'suspendu'")
            .bind(etab)
            .bind(mandat)
            .bind(etat)
            .bind(&conclusion)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let e = evt(
            &mut tx,
            etab,
            EVT_ENQUETE,
            rtr,
            Some(actor),
            &[(
                "etape",
                if b.fondee {
                    "close_fondee"
                } else {
                    "close_non_fondee"
                }
                .to_string(),
            )],
        )
        .await?;
        notifier_payeurs(
            &mut tx,
            etab,
            foyer,
            e,
            "paiements.rtransaction_enquete",
            "Votre demande de remboursement a été examinée",
            texte,
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "rtransaction.enquete_conclure",
                "rtransaction",
            )
            .objet(rtr)
            .foyer(foyer)
            .motif(&conclusion),
        )
        .await?;
        let d = charger(&mut tx, etab, rtr).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Re-présentation par pré-notification spécifique ─────────────────────────────────────────────────────────

    pub async fn representer_rtransaction_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        rtr: Uuid,
        b: &RepresentationBody,
    ) -> Result<RtransactionDto, EntDbError> {
        self.representer_rtransaction(etab, actor, role, rtr, b, aujourd_hui(), Utc::now())
            .await
    }

    /// Annonce de nouveau l'échéance rouverte par une pré-notification **spécifique** (jour choisi, délai respecté). Refusée si la
    /// famille est repassée au paiement manuel, si le mandat n'est plus utilisable ou si l'échéance est déjà couverte.
    pub async fn representer_rtransaction(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        rtr: Uuid,
        b: &RepresentationBody,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<RtransactionDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = charger(&mut tx, etab, rtr).await?;
        if r.suite != "representation" {
            return Err(conflit("cette R-transaction ne se représente pas : la famille règle l'échéance par un autre moyen"));
        }
        let Some(echeance) = r.echeance_id else {
            return Err(conflit("prélèvement sans échéance : rien à représenter"));
        };
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if crate::finances::mode_paiement(&mut tx, etab, r.foyer_id).await? == "manuel" {
            return Err(conflit("la famille est repassée au paiement manuel"));
        }
        let (mandat_id, rum) = match mandat_a_prelever(&mut tx, etab, r.foyer_id).await? {
            Ok(m) => m,
            Err(m) if m.starts_with("plusieurs") => return Err(conflit(m)),
            Err(_) => return Err(conflit(
                "aucun mandat utilisable : le mandat est suspendu, révoqué ou le payeur a changé",
            )),
        };
        let prm = params_tx(&mut tx, etab).await?;
        let delai = prm.jours_prenotification.max(DELAI_MIN_JOURS);
        let date_prevue = jour_ouvre_suivant_ou_egal(b.date);
        if (date_prevue - jour).num_days() < i64::from(delai) {
            return Err(conflit(
                "le jour choisi ne laisse pas le délai de pré-notification avant le prélèvement",
            ));
        }
        let f: FactureRow = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.id = $2"
        ))
        .bind(etab)
        .bind(r.facture_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if f.statut != "emise" {
            return Err(conflit("la facture n'est plus à régler"));
        }
        let mut reste = 0;
        for (e, couvert) in echeances_couvertes(&mut tx, etab, &f).await? {
            if e.id == echeance {
                if e.prelevement.is_some() {
                    return Err(conflit("un prélèvement est déjà prévu pour cette échéance"));
                }
                reste = e.montant_centimes - couvert;
            }
        }
        if reste <= 0 {
            return Err(conflit("l'échéance est déjà réglée"));
        }
        let (dej,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_pay_prenotification_echeance l JOIN ent_pay_prenotification p ON p.etablissement_id = l.etablissement_id AND p.id = l.prenotification_id
              WHERE l.etablissement_id = $1 AND l.echeance_id = $2 AND l.date_prevue = $3 AND p.annulee_le IS NULL AND l.cree_le > $4",
        )
        .bind(etab)
        .bind(echeance)
        .bind(date_prevue)
        .bind(r.saisi_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if dej > 0 {
            return Err(conflit(
                "cette échéance a déjà été annoncée de nouveau pour ce jour",
            ));
        }
        let pid = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_pay_prenotification (id, etablissement_id, foyer_id, mandat_id, nature, delai_jours, cree_par, cree_le) VALUES ($1,$2,$3,$4,'specifique',$5,$6,$7)")
            .bind(pid)
            .bind(etab)
            .bind(r.foyer_id)
            .bind(mandat_id)
            .bind(delai)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_pay_prenotification_echeance (id, etablissement_id, prenotification_id, echeance_id, facture_id, montant_centimes, date_prevue, cree_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(pid)
            .bind(echeance)
            .bind(r.facture_id)
            .bind(reste)
            .bind(date_prevue)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let corps = format!(
            "Prélèvements annoncés sur le mandat {rum} :\n- le {} : {} (facture {})\nCette annonce fait suite à l'incident de prélèvement du {}.",
            date_prevue.format("%d/%m/%Y"),
            euros(reste),
            f.numero,
            r.date_reglement.format("%d/%m/%Y")
        );
        let objet = "Prélèvement modifié : nouvelle annonce";
        let e = evt(
            &mut tx,
            etab,
            EVT_PRENOTIFICATION,
            pid,
            Some(actor),
            &[("nature", "specifique".to_string())],
        )
        .await?;
        let n = notifier_payeurs(
            &mut tx,
            etab,
            r.foyer_id,
            e,
            "paiements.prenotification",
            objet,
            &corps,
        )
        .await?;
        if n > 0 {
            sqlx::query("UPDATE ent_pay_prenotification SET remise_in_app_le = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(pid)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        evt(
            &mut tx,
            etab,
            EVT_REPRESENTATION,
            rtr,
            Some(actor),
            &[("prenotification", pid.to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "rtransaction.representer",
                "rtransaction",
            )
            .objet(rtr)
            .foyer(r.foyer_id)
            .detail(&format!(
                "pré-notification spécifique pour le {}",
                date_prevue.format("%d/%m/%Y")
            )),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let email = self
            .mail_pre_notification(etab, actor, r.foyer_id, pid, objet, &corps)
            .await;
        let mut tx = self.fin_tx(etab).await?;
        if email {
            sqlx::query("UPDATE ent_pay_prenotification SET remise_email_le = $3 WHERE etablissement_id = $1 AND id = $2 AND remise_email_le IS NULL")
                .bind(etab)
                .bind(pid)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        if completer_preuve(&mut tx, etab, pid, maintenant).await? {
            evt(
                &mut tx,
                etab,
                EVT_PRENOTIFICATION_PROUVEE,
                pid,
                Some(actor),
                &[],
            )
            .await?;
        }
        let d = charger(&mut tx, etab, rtr).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

/// Les foyers dont les relances sont suspendues à `jour` (remboursement récent).
pub(crate) async fn relances_suspendues(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    let (b,): (bool,) = sqlx::query_as("SELECT ent_pay_relances_suspendues($1, $2, $3)")
        .bind(etab)
        .bind(foyer)
        .bind(jour)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn referentiel_codes_uniques_et_types_connus() {
        let mut vus = std::collections::BTreeSet::new();
        for x in REFERENTIEL {
            assert!(vus.insert(x.code), "code en double : {}", x.code);
            assert!(
                x.code.len() >= 2
                    && x.code.len() <= 8
                    && x.code
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            );
            assert!(x.types.iter().all(|t| TYPES.contains(t)));
            assert!(!x.libelle.is_empty());
        }
        // Les libellés historiques sont conservés.
        assert_eq!(
            motif_du_referentiel("am04").unwrap().libelle,
            "Provision insuffisante"
        );
        assert!(motif_du_referentiel("ZZ99").is_none());
        // Un geste de l'établissement est toujours imputable à l'établissement.
        assert!(REFERENTIEL
            .iter()
            .filter(|x| x.types.contains(&"reversal"))
            .all(|x| x.cause_etablissement));
    }

    #[test]
    fn jours_ouvres_et_fenetres() {
        // Vendredi 5 mars 2100 → lundi 8 : 1 jour ouvré ; samedi/dimanche ne comptent pas.
        assert_eq!(jours_ouvres_entre(d(2100, 3, 5), d(2100, 3, 8)), 1);
        assert_eq!(jours_ouvres_entre(d(2100, 3, 5), d(2100, 3, 5)), 0);
        assert_eq!(jours_ouvres_entre(d(2100, 3, 8), d(2100, 3, 15)), 5);
        assert_eq!(jours_ouvres_entre(d(2100, 3, 8), d(2100, 3, 16)), 6);
        assert_eq!(ajouter_mois(d(2030, 1, 31), 1), d(2030, 2, 28));
        assert_eq!(ajouter_mois(d(2030, 11, 15), 13), d(2031, 12, 15));
        // Veille ouvrée : la veille d'un lundi est le vendredi.
        assert_eq!(veille_ouvree(d(2100, 3, 8)), d(2100, 3, 5));
        assert_eq!(veille_ouvree(d(2100, 3, 9)), d(2100, 3, 8));
        let r = d(2030, 3, 5);
        assert_eq!(fenetre_remboursement(r, r).unwrap(), "8_semaines");
        assert_eq!(
            fenetre_remboursement(r, r + Duration::weeks(8)).unwrap(),
            "8_semaines"
        );
        assert_eq!(
            fenetre_remboursement(r, r + Duration::weeks(8) + Duration::days(1)).unwrap(),
            "13_mois"
        );
        assert_eq!(fenetre_remboursement(r, d(2031, 4, 5)).unwrap(), "13_mois");
        assert!(fenetre_remboursement(r, d(2031, 4, 6)).is_err());
        assert!(fenetre_remboursement(r, r - Duration::days(1)).is_err());
    }

    #[test]
    fn retour_au_paiement_manuel() {
        // Motif définitif : dès le premier rejet.
        assert!(raison_paiement_manuel(true, false, 0, 2, "Compte clôturé")
            .unwrap()
            .contains("définitif"));
        // Deuxième rejet sur 365 jours.
        assert!(raison_paiement_manuel(false, false, 0, 2, "Provision insuffisante").is_none());
        assert!(raison_paiement_manuel(false, false, 1, 2, "Provision insuffisante").is_some());
        // Jamais sur une cause de l'établissement, même définitive.
        assert!(
            raison_paiement_manuel(true, true, 5, 2, "Identifiant du créancier non reconnu")
                .is_none()
        );
    }

    #[test]
    fn frais_zero_par_defaut_et_jamais_pour_l_etablissement() {
        assert_eq!(frais_applicables(0, false, "reject"), 0);
        assert_eq!(frais_applicables(500, false, "reject"), 500);
        assert_eq!(frais_applicables(500, true, "reject"), 0);
        assert_eq!(frais_applicables(500, false, "refund"), 0);
        assert_eq!(frais_applicables(500, false, "reversal"), 0);
    }

    #[test]
    fn explication_dit_pourquoi_et_la_suite() {
        let t = explication_payeur(
            "reject",
            12_000,
            "Provision insuffisante",
            "representation",
            None,
            false,
            false,
        );
        assert!(
            t.contains("120,00 €")
                && t.contains("Provision insuffisante")
                && t.contains("nouvelle pré-notification")
        );
        let t = explication_payeur(
            "reject",
            12_000,
            "Compte clôturé",
            "paiement_manuel",
            Some("Compte clôturé : ce motif est définitif"),
            false,
            false,
        );
        assert!(t.contains("autre moyen") && t.contains("ne seront plus prélevées"));
        let t = explication_payeur(
            "refund",
            5_000,
            "Contestation du débiteur (remboursement)",
            "echeance_rouverte",
            None,
            true,
            false,
        );
        assert!(t.contains("suspendu") && t.contains("10 jours"));
        let t = explication_payeur(
            "reversal",
            5_000,
            "Prélèvement en double",
            "representation",
            None,
            false,
            true,
        );
        assert!(t.contains("notre fait") && t.contains("aucun frais"));
    }
}
