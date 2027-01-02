//! Paiements, lots P6a et P7 (`docs/socles/25_PAIEMENTS.md` §9 et P7) : situations de recouvrement, crédits et remboursements.
//!
//! * **P6a** : la comptabilité pose une **situation** sur un foyer (jamais déduite par l'IA) ; toute situation autre que « oubli »
//!   **suspend les relances** (`ent_pay_relances_suspendues`, branchée sur la proposition et la confirmation). Un palier 3 ou 4
//!   exige le N3. Jamais de relance un vendredi ni la veille d'un jour non ouvré à partir du palier 2 (S-176). **Alerte de
//!   prescription** à 18 mois (R-P14). Aucun frais de relance.
//! * **P7** : un **crédit** naît une fois par source (trop-perçu, avoir, excédent, caution, départ) ; il se **consomme** par imputation
//!   sur une pièce du même foyer, **acceptée par le payeur**, ou par remboursement : virement vers l'IBAN d'un **mandat actif du
//!   même foyer** (jamais saisi ici) ou chèque ; N3 puis **seconde validation par une autre personne** au-delà du seuil du lot
//!   (même paramètre `lot_seuil_seconde_validation_centimes`). « Remis » seulement par un geste ; « exécuté » constaté.
//!
//! Aucun IBAN n'est lu en clair en dehors du masquage. Les événements `paiements.*` ne portent que des identifiants.

use std::collections::BTreeSet;

use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use ent_auth::Action;
use ent_types::paiements_recouvrement::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, echeances_couvertes, facture_row, introuvable, invalide,
    prochain_numero, verrou_foyer, FactureRow, SELECT_FACTURE,
};
use crate::paiements_creancier::{evt, motif_valide, nom_foyer};
use crate::paiements_pain008::est_jour_ouvre;
use crate::service::{EntDbError, PgEnt};

pub const EVT_SITUATION: &str = "paiements.situation";
pub const EVT_CREDIT: &str = "paiements.credit";
pub const EVT_REMBOURSEMENT: &str = "paiements.remboursement";

/// Alerte de prescription : échéance impayée depuis 18 mois (R-P14).
pub const ALERTE_PRESCRIPTION_MOIS: i32 = 18;
/// Seuil de la seconde validation si aucun paramètre n'est posé (50 000 €, comme les lots de prélèvements).
pub const SEUIL_SECONDE_VALIDATION_DEFAUT: i64 = 5_000_000;

pub const SITUATIONS: [(&str, &str, bool); 7] = [
    ("oubli", "Oubli", false),
    ("contestation", "Contestation", true),
    ("plan", "Plan d'apurement", true),
    ("difficulte", "Difficulté de la famille", true),
    ("deuil", "Deuil", true),
    ("conflit_parental", "Conflit parental", true),
    ("procedure", "Procédure en cours", true),
];

pub fn situation_connue(code: &str) -> Option<(&'static str, &'static str, bool)> {
    SITUATIONS.iter().copied().find(|s| s.0 == code)
}

pub const ORIGINES_MANUELLES: [&str; 4] =
    ["excedent_bourse", "excedent_voyage", "caution", "depart"];

pub fn libelle_origine(origine: &str) -> &'static str {
    match origine {
        "trop_percu" => "Trop-perçu",
        "trop_percu_prelevement" => "Prélèvement en trop",
        "avoir" => "Avoir non imputé",
        "excedent_bourse" => "Excédent de bourse",
        "excedent_voyage" => "Excédent de voyage",
        "caution" => "Caution",
        "depart" => "Départ de l'établissement",
        _ => "Crédit",
    }
}

/// Une relance de palier 2 ou plus ne part jamais un vendredi ni la veille d'un jour non ouvré (S-176). Palier 0 et 1 : tout jour.
pub fn jour_relance_autorise(palier: i16, jour: NaiveDate) -> bool {
    if palier < 2 {
        return true;
    }
    if jour.weekday() == Weekday::Fri {
        return false;
    }
    match jour.succ_opt() {
        Some(demain) => est_jour_ouvre(demain),
        None => true,
    }
}

/// Un palier 3 (mise en demeure) ou 4 (médiation, recouvrement) est une décision de la direction : N3.
pub fn palier_exige_n3(palier: i16) -> bool {
    palier >= 3
}

/// Mois entiers écoulés entre une échéance et un jour.
pub fn mois_ecoules(echeance: NaiveDate, jour: NaiveDate) -> i32 {
    let mut m =
        (jour.year() - echeance.year()) * 12 + jour.month() as i32 - echeance.month() as i32;
    if jour.day() < echeance.day() {
        m -= 1;
    }
    m.max(0)
}

/// Un remboursement dépasse-t-il le seuil de la seconde validation ?
pub fn seconde_validation_requise(montant: i64, seuil: i64) -> bool {
    montant > seuil
}

pub fn statut_apres_validation(seconde: bool, statut: &str) -> Option<&'static str> {
    match (statut, seconde) {
        ("a_valider", true) => Some("attente_seconde_validation"),
        ("a_valider", false) | ("attente_seconde_validation", _) => Some("valide"),
        _ => None,
    }
}

#[derive(sqlx::FromRow)]
struct LigneSituation {
    id: Uuid,
    numero: i64,
    foyer_id: Uuid,
    foyer: Option<String>,
    code: String,
    suspend_relances: bool,
    motif: String,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
    motif_cloture: Option<String>,
    ouverte_le: DateTime<Utc>,
}

const SELECT_SITUATION: &str = "SELECT s.id, s.numero, s.foyer_id, fo.libelle AS foyer, s.code, s.suspend_relances, s.motif, s.debut, s.fin,
        s.motif_cloture, s.ouverte_le
   FROM ent_pay_situation s LEFT JOIN ent_foyer fo ON fo.id = s.foyer_id AND fo.etablissement_id = s.etablissement_id";

fn dto_situation(l: LigneSituation) -> SituationDto {
    SituationDto {
        id: l.id,
        numero: l.numero,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        foyer_id: l.foyer_id,
        libelle: situation_connue(&l.code)
            .map(|s| s.1)
            .unwrap_or("Situation")
            .to_string(),
        code: l.code,
        suspend_relances: l.suspend_relances,
        motif: l.motif,
        debut: l.debut,
        fin: l.fin,
        motif_cloture: l.motif_cloture,
        ouverte_le: l.ouverte_le,
    }
}

#[derive(sqlx::FromRow)]
struct LigneCredit {
    id: Uuid,
    numero: i64,
    foyer_id: Uuid,
    foyer: Option<String>,
    origine: String,
    montant_centimes: i64,
    reste: i64,
    motif: Option<String>,
    cree_le: DateTime<Utc>,
    dormant_depuis: Option<NaiveDate>,
    attend_second_regard: bool,
}

const SELECT_CREDIT: &str = "SELECT c.id, c.numero, c.foyer_id, fo.libelle AS foyer, c.origine, c.montant_centimes,
        ent_pay_credit_reste(c.etablissement_id, c.id)::BIGINT AS reste, c.motif, c.cree_le, c.dormant_depuis,
        (c.second_regard_requis AND c.valide_le IS NULL) AS attend_second_regard
   FROM ent_pay_credit c LEFT JOIN ent_foyer fo ON fo.id = c.foyer_id AND fo.etablissement_id = c.etablissement_id";

#[derive(sqlx::FromRow)]
struct LigneRemb {
    id: Uuid,
    numero: i64,
    credit_id: Uuid,
    foyer_id: Uuid,
    montant_centimes: i64,
    mode: String,
    mandat_id: Option<Uuid>,
    iban_saisi_id: Option<Uuid>,
    lot_id: Option<Uuid>,
    statut: String,
    seuil_seconde_validation_centimes: i64,
    demande_le: DateTime<Utc>,
    valide_1_le: Option<DateTime<Utc>>,
    valide_2_le: Option<DateTime<Utc>>,
    remis_le: Option<DateTime<Utc>>,
    reference_remise: Option<String>,
    execute_le: Option<NaiveDate>,
    execute_mention: Option<String>,
    motif_annulation: Option<String>,
    rejete_le: Option<NaiveDate>,
    motif_rejet: Option<String>,
    second_regard_motif: Option<String>,
    remise_possible_le: Option<DateTime<Utc>>,
}

const SELECT_REMB: &str = "SELECT id, numero, credit_id, foyer_id, montant_centimes, mode, mandat_id, iban_saisi_id, lot_id, statut, seuil_seconde_validation_centimes,
        demande_le, valide_1_le, valide_2_le, remis_le, reference_remise, execute_le, execute_mention, motif_annulation, rejete_le, motif_rejet,
        second_regard_motif, remise_possible_le
   FROM ent_pay_remboursement";

/// IBAN du mandat, **masqué** (le clair ne sort jamais de cette fonction).
async fn iban_masque(
    conn: &mut PgConnection,
    etab: Uuid,
    mandat: Uuid,
) -> Result<Option<String>, EntDbError> {
    let r: Option<(String,)> = sqlx::query_as(
        "SELECT iban FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(mandat)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((stocke,)) = r else { return Ok(None) };
    let champs = crate::champs_chiffres::ChampsSensibles::depuis_env();
    let clair = champs.ouvrir("ent_fac_sepa_mandat", "iban", mandat, &stocke)?;
    Ok(Some(domain_eleve::masquer_iban(&clair)))
}

/// Un remboursement vers l'IBAN d'un mandat ne se valide ni ne se remet si ce mandat n'est plus utilisable (révoqué,
/// suspendu, caduc ou remplacé depuis la demande) : l'IBAN du valideur doit être celui qui a été vérifié.
pub(crate) async fn exiger_mandat_utilisable(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(), EntDbError> {
    let r: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT mandat_id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((Some(mandat),)) = r {
        let (ok,): (bool,) = sqlx::query_as("SELECT ent_fin_mandat_utilisable($1, $2)")
            .bind(etab)
            .bind(mandat)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        if !ok {
            return Err(conflit("le mandat de ce remboursement n'est plus utilisable : refaire la demande avec un IBAN vérifié"));
        }
    }
    Ok(())
}

/// Un remboursement placé dans un lot de virements ne se remet ni ne s'annule seul : le lot décide (P7b).
pub(crate) async fn exiger_hors_lot(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<(), EntDbError> {
    let (en_lot,): (bool,) = sqlx::query_as("SELECT lot_id IS NOT NULL FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if en_lot {
        return Err(conflit("ce remboursement est dans un lot de virements : agir sur le lot"));
    }
    Ok(())
}

/// Mandat (donc IBAN) vers lequel rembourser un crédit : celui du **payeur bénéficiaire**, jamais simplement le dernier mandat
/// du foyer (parents séparés : un mandat par payeur). `famille` = le payeur qui demande ; `None` = la comptabilité, où le
/// bénéficiaire est le payeur du prélèvement à l'origine du crédit, sinon le titulaire du seul mandat utilisable, sinon le mandat
/// désigné sur le compte. `Err` = raison du refus.
async fn mandat_du_beneficiaire(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    credit: Uuid,
    famille: Option<Uuid>,
) -> Result<Result<Uuid, &'static str>, EntDbError> {
    const AUCUN: &str = "aucun mandat actif dans ce foyer : l'IBAN n'est pas vérifié, choisir le chèque ou signer un mandat";
    const INDETERMINE: &str = "plusieurs mandats actifs dans ce foyer et bénéficiaire non identifiable : désigner le mandat du compte ou rembourser par chèque";
    const AUTRE_PAYEUR: &str = "aucun mandat actif au nom du payeur bénéficiaire : signer un mandat à son nom ou choisir le chèque";
    let mandats: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, payeur_user_id FROM ent_fac_sepa_mandat
          WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'actif' AND ent_fin_mandat_utilisable(etablissement_id, id)
          ORDER BY signe_at DESC",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if mandats.is_empty() {
        return Ok(Err(AUCUN));
    }
    // Payeur identifié : le demandeur de la famille, ou celui dont le prélèvement a fait naître le crédit.
    let payeur: Option<Uuid> = match famille {
        Some(u) => Some(u),
        None => {
            let r: Option<(Option<Uuid>,)> = sqlx::query_as(
                "SELECT m.payeur_user_id FROM ent_pay_credit c
                   JOIN ent_fac_sepa_prelevement p ON p.etablissement_id = c.etablissement_id AND p.id = c.source_prelevement_id
                   JOIN ent_fac_sepa_mandat m ON m.etablissement_id = p.etablissement_id AND m.id = p.mandat_id
                  WHERE c.etablissement_id = $1 AND c.id = $2",
            )
            .bind(etab)
            .bind(credit)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
            r.and_then(|x| x.0)
        }
    };
    if let Some(u) = payeur {
        if let Some((m, _)) = mandats.iter().find(|m| m.1 == Some(u)) {
            return Ok(Ok(*m));
        }
        // Le seul mandat du foyer, sans payeur enregistré (mandat historique), reste utilisable.
        return Ok(match mandats.as_slice() {
            [(m, None)] => Ok(*m),
            _ => Err(AUTRE_PAYEUR),
        });
    }
    if let [(m, _)] = mandats.as_slice() {
        return Ok(Ok(*m));
    }
    let designe: Option<(Option<Uuid>,)> = sqlx::query_as(
        "SELECT mandat_id FROM ent_fin_compte_payeur WHERE etablissement_id = $1 AND foyer_id = $2",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(designe
        .and_then(|x| x.0)
        .filter(|d| mandats.iter().any(|m| m.0 == *d))
        .ok_or(INDETERMINE))
}

/// Fige (première validation) ou revérifie (seconde validation, remise) la version et l'empreinte de l'IBAN du mandat d'un
/// remboursement par virement : un IBAN changé depuis la validation bloque l'opération.
pub(crate) async fn figer_ou_verifier_mandat(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    figer: bool,
) -> Result<(), EntDbError> {
    let r: Option<(Option<Uuid>, Option<i32>, Option<String>)> = sqlx::query_as(
        "SELECT mandat_id, mandat_version, mandat_empreinte FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((Some(mandat), version, empreinte)) = r else { return Ok(()) };
    let (v, e): (i32, Option<String>) = sqlx::query_as(
        "SELECT version, iban_empreinte FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(mandat)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    match version {
        None if figer => {
            sqlx::query("UPDATE ent_pay_remboursement SET mandat_version = $3, mandat_empreinte = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(v)
                .bind(&e)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            Ok(())
        }
        None => Err(conflit("l'IBAN de ce remboursement n'a pas été figé à la validation : le valider de nouveau")),
        Some(figee) if figee != v || empreinte != e => Err(conflit(
            "l'IBAN du mandat a changé depuis la validation : refaire la demande avec un IBAN vérifié",
        )),
        Some(_) => Ok(()),
    }
}

/// Règle R-P28 : IBAN enregistré depuis moins de 30 jours, délai de 48 h après la validation.
pub const IBAN_RECENT_JOURS: i32 = 30;
pub const DELAI_IBAN_RECENT_HEURES: i64 = 48;
/// Remboursements additionnés pour comparer au seuil : une grosse somme découpée en petites demandes reste une grosse somme.
const FENETRE_CUMUL_JOURS: i32 = 30;

/// Pourquoi une seconde personne doit valider : `montant` (au-delà du seuil), `cumul` (avec les autres remboursements des
/// 30 derniers jours du même foyer ou vers le même IBAN) ou `iban_recent` (R-P28). `iban_recent` l'emporte : il ajoute un délai.
async fn raison_seconde_validation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Option<&'static str>, EntDbError> {
    let (montant, seuil, foyer, mandat, saisi): (i64, i64, Uuid, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT montant_centimes, seuil_seconde_validation_centimes, foyer_id, mandat_id, iban_saisi_id
           FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let mut empreinte: Option<String> = None;
    if let Some(m) = mandat {
        // Date du premier enregistrement de cet IBAN pour ce foyer : renouveler un mandat sans changer de compte ne le rajeunit pas.
        let (e, recent): (Option<String>, bool) = sqlx::query_as(
            "SELECT m.iban_empreinte,
                    COALESCE((SELECT min(v.cree_le) FROM ent_fin_mandat_version v
                                JOIN ent_fac_sepa_mandat a ON a.etablissement_id = v.etablissement_id AND a.id = v.mandat_id
                               WHERE v.etablissement_id = m.etablissement_id AND a.foyer_id = m.foyer_id
                                 AND v.etat = 'signee' AND v.iban_empreinte = m.iban_empreinte), m.created_at)
                      > now() - make_interval(days => $3)
               FROM ent_fac_sepa_mandat m WHERE m.etablissement_id = $1 AND m.id = $2",
        )
        .bind(etab)
        .bind(m)
        .bind(IBAN_RECENT_JOURS)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if recent {
            return Ok(Some("iban_recent"));
        }
        empreinte = e;
    } else if let Some(i) = saisi {
        // IBAN saisi : l'âge compte depuis sa **signature** (déclarer d'avance ne vieillit pas un compte), la première de ce payeur
        // pour ce compte ; un compte retiré ne compte plus.
        let (e, recent): (String, bool) = sqlx::query_as(
            "SELECT s.iban_empreinte,
                    COALESCE((SELECT min(x.signe_le) FROM ent_pay_iban_saisi x
                               WHERE x.etablissement_id = s.etablissement_id AND x.foyer_id = s.foyer_id
                                 AND x.payeur_user_id = s.payeur_user_id AND x.iban_empreinte = s.iban_empreinte
                                 AND x.revoque_le IS NULL), now())
                      > now() - make_interval(days => $3)
               FROM ent_pay_iban_saisi s WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(i)
        .bind(IBAN_RECENT_JOURS)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if recent {
            return Ok(Some("iban_recent"));
        }
        empreinte = Some(e);
    }
    if seconde_validation_requise(montant, seuil) {
        return Ok(Some("montant"));
    }
    let (autres,): (i64,) = sqlx::query_as(
        "SELECT COALESCE(sum(r.montant_centimes), 0)::BIGINT FROM ent_pay_remboursement r
          WHERE r.etablissement_id = $1 AND r.id <> $2 AND r.statut NOT IN ('a_valider', 'annule', 'rejete')
            AND r.valide_1_le > now() - make_interval(days => $3)
            AND (r.foyer_id = $4 OR ($5::TEXT IS NOT NULL AND (r.mandat_empreinte = $5 OR EXISTS (
                 SELECT 1 FROM ent_pay_iban_saisi s WHERE s.etablissement_id = r.etablissement_id AND s.id = r.iban_saisi_id
                    AND s.iban_empreinte = $5))))",
    )
    .bind(etab)
    .bind(id)
    .bind(FENETRE_CUMUL_JOURS)
    .bind(foyer)
    .bind(empreinte)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(seconde_validation_requise(montant.saturating_add(autres), seuil).then_some("cumul"))
}

/// Titulaire du compte du mandat, montré à celui qui valide le virement.
async fn titulaire_mandat(
    conn: &mut PgConnection,
    etab: Uuid,
    mandat: Uuid,
) -> Result<Option<String>, EntDbError> {
    let r: Option<(Option<String>,)> = sqlx::query_as(
        "SELECT titulaire FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(mandat)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((Some(stocke),)) = r else { return Ok(None) };
    let champs = crate::champs_chiffres::ChampsSensibles::depuis_env();
    Ok(Some(champs.ouvrir("ent_fac_sepa_mandat", "titulaire", mandat, &stocke)?))
}

async fn dto_remb(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneRemb,
) -> Result<RemboursementDto, EntDbError> {
    let (iban, titulaire) = match (l.mandat_id, l.iban_saisi_id) {
        (Some(m), _) => (iban_masque(conn, etab, m).await?, titulaire_mandat(conn, etab, m).await?),
        (None, Some(i)) => {
            let r: Option<(String, String)> = sqlx::query_as("SELECT iban_masque, titulaire FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(i)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
            match r {
                Some((m, t)) => {
                    let champs = crate::champs_chiffres::ChampsSensibles::depuis_env();
                    let t = champs.ouvrir(crate::paiements_virements::T_IBAN, "titulaire", i, &t)?;
                    (Some(m), Some(t))
                }
                None => (None, None),
            }
        }
        (None, None) => (None, None),
    };
    // Avant la première validation, la raison se calcule ; ensuite elle est celle retenue ce jour-là.
    let regard = if l.statut == "a_valider" {
        raison_seconde_validation(conn, etab, l.id).await?.map(str::to_string)
    } else {
        l.second_regard_motif
    };
    Ok(RemboursementDto {
        id: l.id,
        numero: l.numero,
        credit_id: l.credit_id,
        foyer_id: l.foyer_id,
        montant_centimes: l.montant_centimes,
        mode: l.mode,
        statut: l.statut,
        iban_masque: iban,
        en_lot: l.lot_id.is_some(),
        titulaire_mandat: titulaire,
        seconde_validation_requise: regard.is_some()
            || seconde_validation_requise(l.montant_centimes, l.seuil_seconde_validation_centimes),
        second_regard_motif: regard,
        remise_possible_le: l.remise_possible_le,
        demande_le: l.demande_le,
        valide_1_le: l.valide_1_le,
        valide_2_le: l.valide_2_le,
        remis_le: l.remis_le,
        reference_remise: l.reference_remise,
        execute_le: l.execute_le,
        execute_mention: l.execute_mention,
        motif_annulation: l.motif_annulation,
        rejete_le: l.rejete_le,
        motif_rejet: l.motif_rejet,
    })
}

async fn dto_credit(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneCredit,
) -> Result<CreditDto, EntDbError> {
    let rs: Vec<LigneRemb> = sqlx::query_as(&format!(
        "{SELECT_REMB} WHERE etablissement_id = $1 AND credit_id = $2 ORDER BY numero"
    ))
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut remboursements = Vec::new();
    for r in rs {
        remboursements.push(dto_remb(conn, etab, r).await?);
    }
    Ok(CreditDto {
        id: l.id,
        numero: l.numero,
        foyer: nom_foyer(&l.foyer, l.foyer_id),
        foyer_id: l.foyer_id,
        libelle_origine: libelle_origine(&l.origine).to_string(),
        origine: l.origine,
        montant_centimes: l.montant_centimes,
        reste_centimes: l.reste,
        motif: l.motif,
        cree_le: l.cree_le,
        dormant_depuis: l.dormant_depuis,
        attend_second_regard: l.attend_second_regard,
        remboursements,
    })
}

async fn charger_credit(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<CreditDto, EntDbError> {
    let l: LigneCredit = sqlx::query_as(&format!(
        "{SELECT_CREDIT} WHERE c.etablissement_id = $1 AND c.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    dto_credit(conn, etab, l).await
}

async fn seuil_seconde(conn: &mut PgConnection, etab: Uuid) -> Result<i64, EntDbError> {
    let r: Option<(i64,)> = sqlx::query_as("SELECT lot_seuil_seconde_validation_centimes FROM ent_fin_parametres WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    Ok(r.map(|x| x.0).unwrap_or(SEUIL_SECONDE_VALIDATION_DEFAUT))
}

async fn foyer_existe(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<(), EntDbError> {
    let r: Option<(Uuid,)> =
        sqlx::query_as("SELECT id FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(foyer)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    r.map(|_| ()).ok_or_else(introuvable)
}

pub(crate) fn est_famille(role: &str) -> bool {
    matches!(
        ent_auth::Role::parse(role),
        Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
    )
}

impl PgEnt {
    // ── P6a : situations ────────────────────────────────────────────────────────────────────────────────────────

    pub async fn ouvrir_situation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &OuvrirSituationBody,
    ) -> Result<SituationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let (code, _, suspend) =
            situation_connue(b.code.trim()).ok_or_else(|| invalide("situation inconnue"))?;
        let motif = motif_valide(&b.motif)?;
        let debut = b.debut.unwrap_or_else(aujourd_hui);
        if debut > aujourd_hui() {
            return Err(invalide("une situation ne commence pas dans le futur"));
        }
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, b.foyer_id).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let (deja,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_pay_situation WHERE etablissement_id = $1 AND foyer_id = $2 AND code = $3 AND fin IS NULL")
            .bind(etab)
            .bind(b.foyer_id)
            .bind(code)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja > 0 {
            return Err(conflit("cette situation est déjà ouverte pour ce foyer"));
        }
        let id = Uuid::new_v4();
        let numero = prochain_numero(&mut tx, etab, "pay_situation").await?;
        sqlx::query(
            "INSERT INTO ent_pay_situation (id, etablissement_id, numero, foyer_id, code, suspend_relances, motif, debut, ouverte_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(numero)
        .bind(b.foyer_id)
        .bind(code)
        .bind(suspend)
        .bind(&motif)
        .bind(debut)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_SITUATION}_ouverte"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "situation.ouvrir",
                "situation",
            )
            .objet(id)
            .foyer(b.foyer_id),
        )
        .await?;
        let l: LigneSituation = sqlx::query_as(&format!(
            "{SELECT_SITUATION} WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(dto_situation(l))
    }

    pub async fn clore_situation_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CloreSituationBody,
    ) -> Result<SituationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(Option<NaiveDate>, NaiveDate, Uuid)> =
            sqlx::query_as("SELECT fin, debut, foyer_id FROM ent_pay_situation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (fin, debut, foyer) = r.ok_or_else(introuvable)?;
        if fin.is_some() {
            return Err(conflit("situation déjà close"));
        }
        let jour = aujourd_hui().max(debut);
        sqlx::query("UPDATE ent_pay_situation SET fin = $3, close_par = $4, close_le = now(), motif_cloture = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(jour)
            .bind(actor)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_SITUATION}_close"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "situation.clore",
                "situation",
            )
            .objet(id)
            .foyer(foyer),
        )
        .await?;
        let l: LigneSituation = sqlx::query_as(&format!(
            "{SELECT_SITUATION} WHERE s.etablissement_id = $1 AND s.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(dto_situation(l))
    }

    pub async fn situations_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
        ouvertes: bool,
    ) -> Result<Vec<SituationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<LigneSituation> = sqlx::query_as(&format!(
            "{SELECT_SITUATION} WHERE s.etablissement_id = $1 AND ($2::uuid IS NULL OR s.foyer_id = $2) AND (NOT $3 OR s.fin IS NULL)
              ORDER BY s.debut DESC, s.numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(foyer)
        .bind(ouvertes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ls.into_iter().map(dto_situation).collect())
    }

    /// Échéances impayées depuis 18 mois ou plus (R-P14) : la comptabilité décide de la suite, rien ne part seul.
    pub async fn alertes_prescription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<AlertePrescriptionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let jour = aujourd_hui();
        let factures: Vec<FactureRow> = sqlx::query_as(&format!(
            "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture' ORDER BY f.emise_at LIMIT 2000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for f in factures {
            if f.reste() <= 0 {
                continue;
            }
            let mut plus_ancienne: Option<NaiveDate> = None;
            for (e, couvert) in echeances_couvertes(&mut tx, etab, &f).await? {
                if couvert < e.montant_centimes && plus_ancienne.is_none_or(|d| e.date_echeance < d)
                {
                    plus_ancienne = Some(e.date_echeance);
                }
            }
            let Some(ech) = plus_ancienne else { continue };
            let mois = mois_ecoules(ech, jour);
            if mois >= ALERTE_PRESCRIPTION_MOIS {
                out.push(AlertePrescriptionDto {
                    facture_id: f.id,
                    numero_facture: f.numero.clone(),
                    foyer_id: f.foyer_id,
                    foyer: nom_foyer(&f.foyer, f.foyer_id),
                    echeance: ech,
                    reste_centimes: f.reste(),
                    mois_ecoules: mois,
                });
            }
        }
        out.sort_by_key(|a| a.echeance);
        Ok(out)
    }

    // ── P7 : crédits ────────────────────────────────────────────────────────────────────────────────────────────

    /// Reprend dans le registre les trop-perçus et les avoirs non imputés (une fois chacun) : idempotent.
    pub async fn ouvrir_credits_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<RapportCreditsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        // Comptes verrouillés avant de lire les montants libres : une déduction en cours (finances) ne se croise pas avec la
        // reprise au registre, qui sinon ouvrirait un crédit pour une somme déjà déduite.
        let foyers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT r.foyer_id FROM ent_fin_reglement r WHERE r.etablissement_id = $1 AND r.non_impute_centimes > 0
                AND NOT EXISTS (SELECT 1 FROM ent_pay_credit c WHERE c.etablissement_id = r.etablissement_id AND c.source_reglement_id = r.id)
             UNION
             SELECT f.foyer_id FROM ent_fac_facture f WHERE f.etablissement_id = $1 AND f.type_piece = 'avoir' AND f.statut = 'emise'
                AND NOT EXISTS (SELECT 1 FROM ent_pay_credit c WHERE c.etablissement_id = f.etablissement_id AND c.source_avoir_id = f.id)
             ORDER BY 1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for foyer in foyers {
            verrou_foyer(&mut tx, etab, foyer).await?;
        }
        let mut ids = Vec::new();
        let regs: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
            "SELECT r.id, r.foyer_id, r.non_impute_centimes FROM ent_fin_reglement r
              WHERE r.etablissement_id = $1 AND r.non_impute_centimes > 0
                AND NOT EXISTS (SELECT 1 FROM ent_pay_credit c WHERE c.source_reglement_id = r.id)
                AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)
              ORDER BY r.created_at",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (reg, foyer, montant) in regs {
            ids.push(
                inserer_credit(
                    &mut tx,
                    etab,
                    actor,
                    foyer,
                    "trop_percu",
                    Some(reg),
                    None,
                    montant,
                    None,
                )
                .await?,
            );
        }
        let avoirs: Vec<(Uuid, Uuid, i64)> = sqlx::query_as(
            "SELECT f.id, f.foyer_id, (-f.total_centimes - coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x
                    WHERE x.etablissement_id = f.etablissement_id AND x.piece = 'avoir' AND x.piece_id = f.id), 0))::BIGINT
               FROM ent_fac_facture f
              WHERE f.etablissement_id = $1 AND f.type_piece = 'avoir' AND f.statut = 'emise'
                AND NOT EXISTS (SELECT 1 FROM ent_pay_credit c WHERE c.source_avoir_id = f.id) ORDER BY f.emise_at",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (avoir, foyer, libre) in avoirs {
            if libre > 0 {
                ids.push(
                    inserer_credit(
                        &mut tx,
                        etab,
                        actor,
                        foyer,
                        "avoir",
                        None,
                        Some(avoir),
                        libre,
                        None,
                    )
                    .await?,
                );
            }
        }
        let mut crees = Vec::new();
        for id in ids {
            crees.push(charger_credit(&mut tx, etab, id).await?);
        }
        if !crees.is_empty() {
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "credits.ouvrir",
                    "credit",
                )
                .detail(&format!("{} crédits repris dans le registre", crees.len())),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RapportCreditsDto { crees })
    }

    pub async fn creer_credit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerCreditBody,
    ) -> Result<CreditDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if !ORIGINES_MANUELLES.contains(&b.origine.as_str()) {
            return Err(invalide(
                "origine inconnue : excédent de bourse ou de voyage, caution, départ",
            ));
        }
        if b.montant_centimes <= 0 || b.montant_centimes > 100_000_000 {
            return Err(invalide("montant invalide"));
        }
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, b.foyer_id).await?;
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, b.foyer_id).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        if b.origine == "caution" {
            exiger_caution_disponible(&mut tx, etab, b.foyer_id, b.montant_centimes, None).await?;
        }
        let id = inserer_credit(
            &mut tx,
            etab,
            actor,
            b.foyer_id,
            &b.origine,
            None,
            None,
            b.montant_centimes,
            Some(&motif),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "credit.creer",
                "credit",
            )
            .objet(id)
            .foyer(b.foyer_id)
            .montant(b.montant_centimes),
        )
        .await?;
        let d = charger_credit(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Caution du foyer : encaissée, déclarée, déjà rendue, et ce qui peut encore l'être.
    pub async fn caution_foyer_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, foyer: Uuid) -> Result<CautionFoyerDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, foyer).await?;
        let c = caution_foyer(&mut tx, etab, foyer, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Déclare reçue une caution qui n'est pas passée par l'ENT (reprise, chèque conservé) : motif, trace, jamais effacée.
    pub async fn declarer_caution_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, b: &DeclarerCautionBody) -> Result<CautionFoyerDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter).await?;
        if b.montant_centimes <= 0 || b.montant_centimes > 100_000_000 {
            return Err(invalide("montant invalide"));
        }
        let motif = motif_valide(&b.motif)?;
        if motif.chars().count() < 3 {
            return Err(invalide("motif de 3 caractères au moins"));
        }
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, b.foyer_id).await?;
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, b.foyer_id).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_pay_caution_declaree (id, etablissement_id, foyer_id, montant_centimes, motif, declare_par)
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(b.montant_centimes)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "caution.declarer", "caution")
                .objet(id)
                .foyer(b.foyer_id)
                .montant(b.montant_centimes)
                .motif(&motif),
        )
        .await?;
        let c = caution_foyer(&mut tx, etab, b.foyer_id, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Annule une déclaration saisie à tort : la ligne reste, son annulation s'ajoute avec motif et trace. Refusé si la somme
    /// a déjà été rendue.
    pub async fn annuler_declaration_caution_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, b: &AnnulerCautionBody) -> Result<CautionFoyerDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter).await?;
        let motif = motif_valide(&b.motif)?;
        if motif.chars().count() < 3 {
            return Err(invalide("motif de 3 caractères au moins"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, montant): (Uuid, i64) = sqlx::query_as("SELECT foyer_id, montant_centimes FROM ent_pay_caution_declaree WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, foyer).await?;
        verrou_foyer(&mut tx, etab, foyer).await?;
        let (deja,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_pay_caution_annulation WHERE etablissement_id = $1 AND declaration_id = $2)")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja {
            return Err(conflit("cette déclaration est déjà annulée"));
        }
        let c = caution_foyer(&mut tx, etab, foyer, None).await?;
        if c.encaissee_centimes + c.declaree_centimes - c.rendue_centimes < montant {
            return Err(conflit(
                "cette somme a déjà été rendue à la famille, en tout ou partie : la déclaration ne peut plus être annulée",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_pay_caution_annulation (id, etablissement_id, declaration_id, motif, annule_par)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "caution.annuler_declaration", "caution")
                .objet(id)
                .foyer(foyer)
                .montant(montant)
                .motif(&motif),
        )
        .await?;
        let c = caution_foyer(&mut tx, etab, foyer, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Second regard sur un crédit saisi à la main : sans lui, il n'est ni imputable ni remboursable.
    pub async fn valider_credit_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CreditDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let r: Option<(Uuid, Option<Uuid>, i64, bool)> = sqlx::query_as(
            "SELECT foyer_id, cree_par, montant_centimes, second_regard_requis AND valide_le IS NULL
               FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (foyer, cree_par, montant, attend) = r.ok_or_else(introuvable)?;
        if !attend {
            return Err(conflit("ce crédit n'attend pas de second regard"));
        }
        if crate::individu::meme_individu_opt(&mut tx, etab, cree_par, actor).await? {
            return Err(conflit("le créateur d'un crédit ne le valide pas : une autre personne le fait"));
        }
        // Le chèque de caution a pu revenir impayé depuis la saisie.
        let (origine,): (String,) = sqlx::query_as("SELECT origine FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if origine == "caution" {
            verrou_foyer(&mut tx, etab, foyer).await?;
            exiger_caution_disponible(&mut tx, etab, foyer, montant, Some(id)).await?;
        }
        sqlx::query("UPDATE ent_pay_credit SET valide_par = $3, valide_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(&mut tx, etab, &format!("{EVT_CREDIT}_valide"), id, Some(actor), &[]).await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "credit.valider", "credit")
                .objet(id)
                .foyer(foyer)
                .montant(montant),
        )
        .await?;
        let d = charger_credit(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn credits_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
        avec_reste: bool,
    ) -> Result<Vec<CreditDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<LigneCredit> = sqlx::query_as(&format!(
            "{SELECT_CREDIT} WHERE c.etablissement_id = $1 AND ($2::uuid IS NULL OR c.foyer_id = $2)
               AND (NOT $3 OR ent_pay_credit_reste(c.etablissement_id, c.id) > 0) ORDER BY c.cree_le DESC, c.numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(foyer)
        .bind(avec_reste)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for l in ls {
            out.push(dto_credit(&mut tx, etab, l).await?);
        }
        Ok(out)
    }

    /// Crédits d'un foyer dont l'établissement n'a plus de nouvelles : dormants (le délai de restitution commence).
    pub async fn marquer_credits_dormants_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<Vec<CreditDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, foyer).await?;
        verrou_foyer(&mut tx, etab, foyer).await?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_pay_credit SET dormant_depuis = $3 WHERE etablissement_id = $1 AND foyer_id = $2 AND dormant_depuis IS NULL
                AND ent_pay_credit_reste(etablissement_id, id) > 0 RETURNING id",
        )
        .bind(etab)
        .bind(foyer)
        .bind(aujourd_hui())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(charger_credit(&mut tx, etab, id).await?);
        }
        if !out.is_empty() {
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "credits.dormants",
                    "credit",
                )
                .foyer(foyer),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Ce que la famille voit de ses crédits : les foyers dont elle est payeur, rien d'autre.
    pub async fn credits_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CreditFamilleDto>, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        if foyers.is_empty() {
            return Ok(Vec::new());
        }
        let mut tx = self.fin_tx(etab).await?;
        let ls: Vec<LigneCredit> = sqlx::query_as(&format!(
            "{SELECT_CREDIT} WHERE c.etablissement_id = $1 AND c.foyer_id = ANY($2)
               AND NOT (c.second_regard_requis AND c.valide_le IS NULL)
               AND (ent_pay_credit_reste(c.etablissement_id, c.id) > 0 OR EXISTS (SELECT 1 FROM ent_pay_remboursement r WHERE r.credit_id = c.id AND r.statut <> 'annule'))
             ORDER BY c.cree_le DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(&foyers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for l in ls {
            let iban = match mandat_du_beneficiaire(&mut tx, etab, l.foyer_id, l.id, Some(actor)).await? {
                Ok(m) => iban_masque(&mut tx, etab, m).await?,
                Err(_) => None,
            };
            let rs: Vec<LigneRemb> = sqlx::query_as(&format!(
                "{SELECT_REMB} WHERE etablissement_id = $1 AND credit_id = $2 ORDER BY numero"
            ))
            .bind(etab)
            .bind(l.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(CreditFamilleDto {
                id: l.id,
                foyer: nom_foyer(&l.foyer, l.foyer_id),
                foyer_id: l.foyer_id,
                libelle_origine: libelle_origine(&l.origine).to_string(),
                reste_centimes: l.reste,
                cree_le: l.cree_le,
                iban_masque: iban,
                remboursements: rs
                    .into_iter()
                    .map(|r| RemboursementFamilleDto {
                        id: r.id,
                        montant_centimes: r.montant_centimes,
                        mode: r.mode,
                        statut: r.statut,
                        demande_le: r.demande_le,
                        execute_le: r.execute_le,
                    })
                    .collect(),
            });
        }
        Ok(out)
    }

    /// Le payeur **accepte** d'imputer son crédit sur une pièce à venir de son foyer. Jamais sur un autre payeur.
    pub async fn imputer_credit_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        credit: Uuid,
        b: &ImputerCreditBody,
    ) -> Result<ImputationDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (foyer,): (Uuid,) = sqlx::query_as(
            "SELECT foyer_id FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(credit)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !foyers.contains(&foyer) {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, foyer).await?;
        exiger_credit_vu(&mut tx, etab, credit).await?;
        let f = facture_row(&mut tx, etab, b.facture_id).await?;
        if f.foyer_id != foyer || f.type_piece != "facture" || f.statut != "emise" {
            return Err(conflit(
                "le crédit ne s'impute que sur une facture émise de votre foyer",
            ));
        }
        let (reste_credit,): (i64,) = sqlx::query_as("SELECT ent_pay_credit_reste($1, $2)::BIGINT")
            .bind(etab)
            .bind(credit)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let montant = b
            .montant_centimes
            .unwrap_or_else(|| reste_credit.min(f.reste()));
        if montant <= 0 || montant > reste_credit || montant > f.reste() {
            return Err(invalide(
                "montant invalide : au plus le reste du crédit et le reste dû de la facture",
            ));
        }
        let (numero,): (i64,) = sqlx::query_as(
            "SELECT numero FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(credit)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (enc, code) = crate::finances_sepa::encaisser_tx(
            &mut tx,
            etab,
            f.id,
            montant,
            "autre",
            Some(&format!("credit:{numero}")),
            aujourd_hui(),
            None,
            Some(actor),
        )
        .await?;
        sqlx::query(
            "INSERT INTO ent_pay_credit_mouvement (id, etablissement_id, credit_id, type, montant_centimes, facture_id, encaissement_id, cree_par)
             VALUES ($1, $2, $3, 'imputation', $4, $5, $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(credit)
        .bind(montant)
        .bind(f.id)
        .bind(enc)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_CREDIT}_impute"),
            credit,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "credit.imputer",
                "credit",
            )
            .objet(credit)
            .foyer(foyer),
        )
        .await?;
        let d = charger_credit(&mut tx, etab, credit).await?;
        tx.commit().await.map_err(db)?;
        Ok(ImputationDto {
            credit: d,
            facture_id: f.id,
            montant_centimes: montant,
            facture_soldee: code.is_some(),
        })
    }

    // ── P7 : remboursements ─────────────────────────────────────────────────────────────────────────────────────

    /// Demande de remboursement par le payeur de son crédit.
    pub async fn demander_remboursement_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        credit: Uuid,
        b: &DemanderRemboursementBody,
    ) -> Result<RemboursementFamilleDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let (foyer,): (Uuid,) = sqlx::query_as(
            "SELECT foyer_id FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(credit)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !foyers.contains(&foyer) {
            return Err(introuvable());
        }
        let id = demander_tx(&mut tx, etab, actor, role, credit, foyer, true, b, None).await?;
        let r: LigneRemb = sqlx::query_as(&format!(
            "{SELECT_REMB} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RemboursementFamilleDto {
            id: r.id,
            montant_centimes: r.montant_centimes,
            mode: r.mode,
            statut: r.statut,
            demande_le: r.demande_le,
            execute_le: r.execute_le,
        })
    }

    pub async fn demander_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        credit: Uuid,
        b: &DemanderRemboursementBody,
    ) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (foyer,): (Uuid,) = sqlx::query_as(
            "SELECT foyer_id FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(credit)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, foyer).await?;
        let id = demander_tx(&mut tx, etab, actor, role, credit, foyer, false, b, None).await?;
        let d = charger_remb(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        statut: Option<&str>,
    ) -> Result<Vec<RemboursementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rs: Vec<LigneRemb> = sqlx::query_as(&format!(
            "{SELECT_REMB} WHERE etablissement_id = $1 AND ($2::text IS NULL OR statut = $2) ORDER BY demande_le DESC, numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(statut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for r in rs {
            out.push(dto_remb(&mut tx, etab, r).await?);
        }
        Ok(out)
    }

    /// N3 ; seconde validation par une autre personne au-delà du seuil. Le demandeur ne valide jamais sa propre demande.
    pub async fn valider_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        // Une seule validation à la fois par établissement : le cumul lu ci-dessous ne se contourne pas par deux gestes simultanés.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('ent_pay_remboursement:' || $1::TEXT, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (statut, montant, demande_par, v1, foyer): (String, i64, Uuid, Option<Uuid>, Uuid) = sqlx::query_as(
            "SELECT statut, montant_centimes, demande_par, valide_1_par, foyer_id
               FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        exiger_mandat_utilisable(&mut tx, etab, id).await?;
        crate::paiements_virements::exiger_payeur_iban_actuel(&mut tx, etab, id).await?;
        let regard = raison_seconde_validation(&mut tx, etab, id).await?;
        let Some(suite) = statut_apres_validation(regard.is_some(), &statut) else {
            return Err(conflit("ce remboursement n'attend plus de validation"));
        };
        // « Une autre personne » au sens de l'individu : un second compte (parent et comptable, par exemple) n'en fait pas une autre.
        if crate::individu::meme_individu(&mut tx, etab, demande_par, actor).await? {
            return Err(conflit("le demandeur ne valide pas sa propre demande"));
        }
        if crate::paiements_virements::est_beneficiaire(&mut tx, etab, id, actor).await? {
            return Err(conflit("personne ne valide un remboursement vers son propre compte bancaire"));
        }
        let (foyer_remb,): (Uuid,) = sqlx::query_as(
            "SELECT foyer_id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, foyer_remb).await?;
        // Séparation des rôles : un crédit saisi à la main (excédent, caution, départ) ne se valide pas par celui qui l'a créé,
        // même quand c'est la famille qui demande le remboursement.
        let (origine, cree_par): (String, Option<Uuid>) = sqlx::query_as(
            "SELECT c.origine, c.cree_par FROM ent_pay_credit c JOIN ent_pay_remboursement r
                ON r.etablissement_id = c.etablissement_id AND r.credit_id = c.id
              WHERE r.etablissement_id = $1 AND r.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ORIGINES_MANUELLES.contains(&origine.as_str())
            && crate::individu::meme_individu_opt(&mut tx, etab, cree_par, actor).await?
        {
            return Err(conflit(
                "le créateur du crédit ne valide pas son remboursement : une autre personne le valide",
            ));
        }
        // L'IBAN validé est celui du mandat à cet instant : il est figé, et revérifié à la seconde validation et à la remise.
        figer_ou_verifier_mandat(&mut tx, etab, id, true).await?;
        if statut == "attente_seconde_validation" {
            if crate::individu::meme_individu_opt(&mut tx, etab, v1, actor).await? {
                return Err(conflit(
                    "la seconde validation doit venir d'une autre personne",
                ));
            }
            sqlx::query("UPDATE ent_pay_remboursement SET valide_2_par = $3, valide_2_le = now(), statut = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(suite)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            let delai = (regard == Some("iban_recent")).then(|| Utc::now() + chrono::Duration::hours(DELAI_IBAN_RECENT_HEURES));
            sqlx::query("UPDATE ent_pay_remboursement SET valide_1_par = $3, valide_1_le = now(), statut = $4, second_regard_motif = $5, remise_possible_le = $6 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(suite)
                .bind(regard)
                .bind(delai)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            if delai.is_some() {
                crate::finances::notifier_payeurs(
                    &mut tx,
                    etab,
                    foyer,
                    id,
                    "paiements.remboursement_iban_recent",
                    "Remboursement vers un nouveau compte bancaire",
                    "Un remboursement est prévu dans 48 heures au plus tôt vers un compte bancaire enregistré récemment. Si vous n'avez pas enregistré ce compte, prévenez tout de suite la comptabilité.",
                )
                .await?;
            }
        }
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REMBOURSEMENT}_valide"),
            id,
            Some(actor),
            &[("statut", suite.to_string())],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "remboursement.valider",
                "remboursement",
            )
            .objet(id)
            .foyer(foyer)
            .montant(montant),
        )
        .await?;
        let d = charger_remb(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// « Remis » est posé par le geste de remise (dépôt au portail bancaire, chèque posté), pas par la validation.
    pub async fn remettre_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemettreRemboursementBody,
    ) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationExporter)
            .await?;
        let reference = motif_valide(&b.reference)?;
        if reference.len() > 120 {
            return Err(invalide("référence trop longue"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer, montant): (String, Uuid, i64) = sqlx::query_as("SELECT statut, foyer_id, montant_centimes FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "valide" {
            return Err(conflit("seul un remboursement validé se remet"));
        }
        crate::paiements_virements::exiger_delai_iban_recent(&mut tx, etab, id).await?;
        exiger_hors_lot(&mut tx, etab, id).await?;
        exiger_mandat_utilisable(&mut tx, etab, id).await?;
        crate::paiements_virements::exiger_payeur_iban_actuel(&mut tx, etab, id).await?;
        figer_ou_verifier_mandat(&mut tx, etab, id, false).await?;
        sqlx::query("UPDATE ent_pay_remboursement SET statut = 'remis', remis_par = $3, remis_le = now(), reference_remise = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(&reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REMBOURSEMENT}_remis"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "remboursement.remettre",
                "remboursement",
            )
            .objet(id)
            .foyer(foyer)
            .montant(montant),
        )
        .await?;
        let d = charger_remb(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Exécution constatée (relevé) ou, à défaut, à la main avec la mention « constaté sans relevé ».
    pub async fn executer_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ExecuterRemboursementBody,
    ) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.execute_le > aujourd_hui() {
            return Err(invalide("la date d'exécution n'est pas dans le futur"));
        }
        let mention = b
            .mention
            .clone()
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| "constaté sans relevé".to_string());
        if mention.len() > 200 {
            return Err(invalide("mention trop longue"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (statut, foyer, montant): (String, Uuid, i64) = sqlx::query_as("SELECT statut, foyer_id, montant_centimes FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if statut != "remis" {
            return Err(conflit("un remboursement non remis n'est pas exécuté"));
        }
        sqlx::query("UPDATE ent_pay_remboursement SET statut = 'execute', execute_le = $3, execute_mention = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(b.execute_le)
            .bind(&mention)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REMBOURSEMENT}_execute"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "remboursement.executer",
                "remboursement",
            )
            .objet(id)
            .foyer(foyer)
            .montant(montant)
            .detail(&mention),
        )
        .await?;
        let d = charger_remb(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annulation avant la remise : le montant revient au crédit (mouvement de restitution). Après la remise, c'est un retour bancaire.
    pub async fn annuler_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AnnulerRemboursementBody,
    ) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        annuler_remboursement_tx(&mut tx, etab, actor, role, id, &motif).await?;
        let d = charger_remb(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// La banque a rejeté le virement (compte clos, IBAN refusé) ou le chèque est revenu : le montant revient au crédit et le
    /// payeur est prévenu, pour qu'il vérifie son compte. Le lot, s'il y en a un, garde sa trace ; un nouvel envoi est une
    /// nouvelle demande, avec ses propres validations.
    pub async fn rejeter_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RejeterRemboursementBody,
    ) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(&b.motif)?;
        if b.rejete_le > aujourd_hui() {
            return Err(invalide("la date du rejet n'est pas dans le futur"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (statut, credit, montant, foyer, remis): (String, Uuid, i64, Uuid, Option<NaiveDate>) = sqlx::query_as(
            "SELECT statut, credit_id, montant_centimes, foyer_id, (remis_le AT TIME ZONE 'Europe/Paris')::date
               FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !matches!(statut.as_str(), "remis" | "execute") {
            return Err(conflit("seul un remboursement remis à la banque peut être rejeté par elle"));
        }
        if remis.is_some_and(|r| b.rejete_le < r) {
            return Err(invalide("le rejet ne précède pas la remise à la banque"));
        }
        let (sorti,): (i64,) = sqlx::query_as("SELECT public.ent_pay_credit_sorties($1, $2)")
            .bind(etab)
            .bind(credit)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if sorti < montant {
            return Err(conflit(
                "ce crédit a déjà été repris à la famille (paiement d'origine impayé) : régularisez d'abord sa facture",
            ));
        }
        sqlx::query("UPDATE ent_pay_remboursement SET statut = 'rejete', rejete_par = $3, rejete_le = $4, motif_rejet = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(b.rejete_le)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        restituer_au_credit(&mut tx, etab, actor, credit, montant, id).await?;
        crate::finances::notifier_payeurs(
            &mut tx,
            etab,
            foyer,
            id,
            "paiements.remboursement_rejete",
            "Remboursement non abouti",
            "La banque n'a pas pu exécuter votre remboursement. Le montant est de nouveau disponible dans vos crédits. Vérifiez votre compte bancaire, puis refaites votre demande.",
        )
        .await?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_REMBOURSEMENT}_rejete"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "remboursement.rejeter",
                "remboursement",
            )
            .objet(id)
            .foyer(foyer)
            .montant(montant)
            .motif(&motif),
        )
        .await?;
        let d = charger_remb(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

async fn restituer_au_credit(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    credit: Uuid,
    montant: i64,
    remboursement: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_pay_credit_mouvement (id, etablissement_id, credit_id, type, montant_centimes, remboursement_id, cree_par)
         VALUES ($1, $2, $3, 'restitution', $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(credit)
    .bind(montant)
    .bind(remboursement)
    .bind(actor)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Annule un remboursement pas encore remis : le montant revient au crédit.
async fn annuler_remboursement_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    id: Uuid,
    motif: &str,
) -> Result<(), EntDbError> {
    let (statut, credit, montant, foyer): (String, Uuid, i64, Uuid) = sqlx::query_as(
            "SELECT statut, credit_id, montant_centimes, foyer_id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
    if !matches!(
        statut.as_str(),
        "a_valider" | "attente_seconde_validation" | "valide"
    ) {
        return Err(conflit(
            "un remboursement remis ou exécuté ne s'annule plus : c'est un retour bancaire",
        ));
    }
    exiger_hors_lot(conn, etab, id).await?;
    sqlx::query("UPDATE ent_pay_remboursement SET statut = 'annule', annule_par = $3, annule_le = now(), motif_annulation = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(motif)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    restituer_au_credit(conn, etab, actor, credit, montant, id).await?;
    evt(
        conn,
        etab,
        &format!("{EVT_REMBOURSEMENT}_annule"),
        id,
        Some(actor),
        &[],
    )
    .await?;
    journaliser_tx(
        conn,
        &Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            "remboursement.annuler",
            "remboursement",
        )
        .objet(id)
        .foyer(foyer)
        .montant(montant),
    )
    .await?;
    Ok(())
}

/// Annulation d'un règlement (après sa contre-passation) : que deviennent les crédits **déjà sortis** (imputés ou remboursés) dont
/// l'argent n'est plus là ? Sont visés le trop-perçu du règlement et les crédits « prélèvement en trop » des pièces qu'il payait, quand
/// leurs sorties dépassent ce qui reste encaissé en trop.
///
/// * **Erreur de saisie** : refus, il faut d'abord rendre le crédit.
/// * **Chèque impayé** : la banque a tranché, rien ne bloque le constat. Les remboursements pas encore remis s'annulent ; ce qui est
///   vraiment sorti redevient dû par le foyer : encaissement négatif sur la pièce
///   que le crédit avait payée (à défaut, celle du chèque) et mouvement `reprise` du crédit (5510).
///
/// Rend le montant redevenu dû ; ajoute à `factures` les pièces qui le portent.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn reprendre_credits_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    reglement: Uuid,
    foyer: Uuid,
    factures: &mut BTreeSet<Uuid>,
    impaye: bool,
) -> Result<i64, EntDbError> {
    // D'abord le trop-perçu du règlement, puis chaque pièce qu'il payait.
    let groupes: Vec<Defaut> = std::iter::once(Defaut::Reglement(reglement))
        .chain(factures.iter().copied().map(Defaut::PiecePayee))
        .collect();
    reprendre_groupes_tx(
        conn,
        etab,
        actor,
        role,
        groupes,
        foyer,
        factures,
        impaye,
        "chèque impayé : le crédit n'existe plus",
    )
    .await
}

/// Prélèvement rejeté, retourné ou remboursé après son exécution (R-transaction) : la banque a tranché, ce qui est déjà sorti de son
/// « trop-perçu » (et des autres crédits de la pièce qui ne sont plus couverts) redevient dû. À appeler **après** le passage du
/// prélèvement à `rejete` et la contre-passation ; `factures` contient la pièce du prélèvement et reçoit les pièces touchées.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn reprendre_credits_prelevement_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    prelevement: Uuid,
    foyer: Uuid,
    factures: &mut BTreeSet<Uuid>,
) -> Result<i64, EntDbError> {
    let groupes: Vec<Defaut> = std::iter::once(Defaut::Prelevement(prelevement))
        .chain(factures.iter().copied().map(Defaut::PiecePayee))
        .collect();
    reprendre_groupes_tx(
        conn,
        etab,
        actor,
        role,
        groupes,
        foyer,
        factures,
        true,
        "prélèvement rejeté : le crédit n'existe plus",
    )
    .await
}

/// Origine d'un défaut de couverture des crédits.
#[derive(Clone, Copy)]
enum Defaut {
    /// Le trop-perçu d'un règlement annulé : plus rien ne le couvre.
    Reglement(Uuid),
    /// Les « prélèvement en trop » d'une pièce, couverts tant qu'elle reste encaissée en trop.
    PiecePayee(Uuid),
    /// Le « prélèvement en trop » d'un prélèvement rejeté : plus rien ne le couvre.
    Prelevement(Uuid),
}

#[allow(clippy::too_many_arguments)]
async fn reprendre_groupes_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    groupes: Vec<Defaut>,
    foyer: Uuid,
    factures: &mut BTreeSet<Uuid>,
    impaye: bool,
    motif: &str,
) -> Result<i64, EntDbError> {
    let mut total = 0_i64;
    // Les pièces que payait l'argent disparu, avant d'y ajouter celles que la reprise touche.
    let origine = factures.clone();
    for groupe in groupes {
        let mut sorties = sorties_en_defaut(conn, etab, groupe).await?;
        if sorties.is_empty() {
            continue;
        }
        if !impaye {
            return Err(conflit(
                "un crédit né de ce règlement a déjà été imputé ou remboursé : annuler d'abord cette imputation ou ce remboursement",
            ));
        }
        let credits: Vec<Uuid> = sorties.iter().map(|s| s.0).collect();
        let en_attente: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND credit_id = ANY($2)
                AND statut IN ('a_valider', 'attente_seconde_validation', 'valide') ORDER BY numero DESC FOR UPDATE",
        )
        .bind(etab)
        .bind(&credits)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (r,) in en_attente {
            if sorties.is_empty() {
                break;
            }
            annuler_remboursement_tx(conn, etab, actor, role, r, motif).await?;
            sorties = sorties_en_defaut(conn, etab, groupe).await?;
        }
        if sorties.is_empty() {
            continue;
        }
        // La part imputée se reprend sur la pièce qui en a profité (attestations et soldes par pièce restent justes) ; la part
        // remboursée, sur la pièce que payait le chèque.
        let mut parts: Vec<(Uuid, i64, Option<Uuid>, i64)> = Vec::new();
        for (credit, numero, montant) in sorties {
            let mut reste = montant;
            for (f, impute) in imputations_nettes(conn, etab, credit).await? {
                let part = impute.min(reste);
                if part > 0 {
                    parts.push((credit, numero, Some(f), part));
                    reste -= part;
                }
            }
            if reste > 0 {
                parts.push((credit, numero, None, reste));
            }
        }
        for (credit, numero, cible, montant) in parts {
            let payee = match groupe {
                Defaut::PiecePayee(f) => Some(f),
                _ => None,
            };
            let piece = match cible.or(payee).or_else(|| origine.iter().next().copied()) {
                Some(f) => f,
                None => sqlx::query_as::<_, (Uuid,)>(
                    "SELECT id FROM ent_fac_facture WHERE etablissement_id = $1 AND foyer_id = $2 AND type_piece = 'facture'
                        AND statut IN ('emise', 'soldee') ORDER BY emise_at DESC NULLS LAST, id LIMIT 1",
                )
                .bind(etab)
                .bind(foyer)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
                .ok_or(conflit(
                    "le trop-perçu de ce chèque a été remboursé et le compte n'a aucune facture : émettre d'abord la pièce qui portera ce montant",
                ))?
                .0,
            };
            let enc = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_fac_encaissement (id, etablissement_id, facture_id, montant_centimes, moyen, reference, encaisse_at,
                        created_by_user_id, reprise_credit_id)
                 VALUES ($1, $2, $3, $4, 'autre', $5, ($6::DATE)::TIMESTAMPTZ + interval '12 hours', $7, $8)",
            )
            .bind(enc)
            .bind(etab)
            .bind(piece)
            .bind(-montant)
            .bind(format!("reprise credit:{numero}"))
            .bind(aujourd_hui())
            .bind(actor)
            .bind(credit)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_pay_credit_mouvement (id, etablissement_id, credit_id, type, montant_centimes, facture_id, encaissement_id, cree_par)
                 VALUES ($1, $2, $3, 'reprise', $4, $5, $6, $7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(credit)
            .bind(montant)
            .bind(piece)
            .bind(enc)
            .bind(actor)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            evt(
                conn,
                etab,
                &format!("{EVT_CREDIT}_repris"),
                credit,
                Some(actor),
                &[],
            )
            .await?;
            total += montant;
            factures.insert(piece);
        }
    }
    Ok(total)
}

/// `(pièce, montant)` encore imputé par ce crédit, pièce par pièce, déduction faite de ce qui y a déjà été repris.
async fn imputations_nettes(
    conn: &mut PgConnection,
    etab: Uuid,
    credit: Uuid,
) -> Result<Vec<(Uuid, i64)>, EntDbError> {
    sqlx::query_as(
        "SELECT i.facture_id, (i.impute - COALESCE(r.repris, 0))::bigint
           FROM (SELECT facture_id, sum(montant_centimes) AS impute, min(cree_le) AS depuis FROM ent_pay_credit_mouvement
                  WHERE etablissement_id = $1 AND credit_id = $2 AND type = 'imputation' GROUP BY facture_id) i
           JOIN ent_fac_facture f ON f.etablissement_id = $1 AND f.id = i.facture_id AND f.statut IN ('emise', 'soldee')
           LEFT JOIN (SELECT facture_id, sum(montant_centimes) AS repris FROM ent_pay_credit_mouvement
                  WHERE etablissement_id = $1 AND credit_id = $2 AND type = 'reprise' GROUP BY facture_id) r ON r.facture_id = i.facture_id
          WHERE i.impute > COALESCE(r.repris, 0) ORDER BY i.depuis, i.facture_id",
    )
    .bind(etab)
    .bind(credit)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// `(crédit, numéro, sorti)` des crédits du groupe dont les sorties ne sont plus couvertes (voir [`Defaut`]).
async fn sorties_en_defaut(
    conn: &mut PgConnection,
    etab: Uuid,
    groupe: Defaut,
) -> Result<Vec<(Uuid, i64, i64)>, EntDbError> {
    let (reglement, piece, prelevement) = match groupe {
        Defaut::Reglement(r) => (Some(r), None, None),
        Defaut::PiecePayee(f) => (None, Some(f), None),
        Defaut::Prelevement(p) => (None, None, Some(p)),
    };
    sqlx::query_as(
        "WITH s AS (SELECT c.id, c.numero, ent_pay_credit_sorties(c.etablissement_id, c.id) AS sorti FROM ent_pay_credit c
                      LEFT JOIN ent_fac_sepa_prelevement p ON p.etablissement_id = c.etablissement_id AND p.id = c.source_prelevement_id
                     WHERE c.etablissement_id = $1
                       AND (c.source_reglement_id = $2 OR c.source_prelevement_id = $4 OR (p.facture_id = $3 AND p.statut <> 'rejete')))
         SELECT id, numero, sorti FROM s
          WHERE sorti > 0 AND ($3::uuid IS NULL OR (SELECT sum(sorti) FROM s) > GREATEST(0, ent_fac_facture_surplus($1, $3)))
          ORDER BY numero",
    )
    .bind(etab)
    .bind(reglement)
    .bind(piece)
    .bind(prelevement)
    .fetch_all(conn)
    .await
    .map_err(db)
}

pub(crate) async fn charger_remb(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<RemboursementDto, EntDbError> {
    let r: LigneRemb = sqlx::query_as(&format!(
        "{SELECT_REMB} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    dto_remb(conn, etab, r).await
}

/// Un crédit saisi à la main qui attend son second regard ne sort pas (la base le garde aussi, 8101).
async fn exiger_credit_vu(conn: &mut PgConnection, etab: Uuid, credit: Uuid) -> Result<(), EntDbError> {
    let (attend,): (bool,) = sqlx::query_as(
        "SELECT second_regard_requis AND valide_le IS NULL FROM ent_pay_credit WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(credit)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if attend {
        return Err(conflit("ce crédit saisi à la main attend la validation d'une seconde personne"));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn inserer_credit(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    origine: &str,
    reglement: Option<Uuid>,
    avoir: Option<Uuid>,
    montant: i64,
    motif: Option<&str>,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    let numero = prochain_numero(conn, etab, "pay_credit").await?;
    sqlx::query(
        "INSERT INTO ent_pay_credit (id, etablissement_id, numero, foyer_id, origine, source_reglement_id, source_avoir_id, montant_centimes, motif, cree_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
    )
    .bind(id)
    .bind(etab)
    .bind(numero)
    .bind(foyer)
    .bind(origine)
    .bind(reglement)
    .bind(avoir)
    .bind(montant)
    .bind(motif)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    evt(
        conn,
        etab,
        &format!("{EVT_CREDIT}_cree"),
        id,
        Some(actor),
        &[("origine", origine.to_string())],
    )
    .await?;
    Ok(id)
}

/// Prélèvement passé en banque alors que la pièce avait été réglée entre-temps : l'excédent devient un crédit du foyer.
pub(crate) async fn credit_prelevement_en_trop(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    foyer: Uuid,
    prelevement: Uuid,
    montant: i64,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    let numero = prochain_numero(conn, etab, "pay_credit").await?;
    sqlx::query(
        "INSERT INTO ent_pay_credit (id, etablissement_id, numero, foyer_id, origine, source_prelevement_id, montant_centimes, cree_par)
         VALUES ($1, $2, $3, $4, 'trop_percu_prelevement', $5, $6, $7)",
    )
    .bind(id)
    .bind(etab)
    .bind(numero)
    .bind(foyer)
    .bind(prelevement)
    .bind(montant)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    evt(
        conn,
        etab,
        &format!("{EVT_CREDIT}_cree"),
        id,
        Some(actor),
        &[("origine", "trop_percu_prelevement".to_string())],
    )
    .await?;
    Ok(id)
}

/// Création d'une demande (payeur ou comptabilité) : le montant est **réservé** tout de suite par un mouvement.
pub(crate) async fn demander_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    role: &str,
    credit: Uuid,
    foyer: Uuid,
    famille: bool,
    b: &DemanderRemboursementBody,
    iban_saisi: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    if !matches!(b.mode.as_str(), "virement" | "cheque") {
        return Err(invalide("mode inconnu : virement ou chèque"));
    }
    verrou_foyer(conn, etab, foyer).await?;
    exiger_credit_vu(conn, etab, credit).await?;
    let (reste,): (i64,) = sqlx::query_as("SELECT ent_pay_credit_reste($1, $2)::BIGINT")
        .bind(etab)
        .bind(credit)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let montant = b.montant_centimes.unwrap_or(reste);
    if montant <= 0 || montant > reste {
        return Err(invalide("montant invalide : au plus le reste du crédit"));
    }
    if iban_saisi.is_some() && b.mode != "virement" {
        return Err(invalide("un IBAN ne sert qu'à un virement"));
    }
    if let Some(i) = iban_saisi {
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND id = $2 AND foyer_id = $3 AND preuve_id IS NOT NULL AND revoque_le IS NULL AND payeur_user_id = $4)",
        )
        .bind(etab)
        .bind(i)
        .bind(foyer)
        .bind(actor)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if !ok {
            return Err(conflit("cet IBAN n'est pas un compte signé par vous pour ce foyer"));
        }
    }
    let mandat = if b.mode == "virement" && iban_saisi.is_none() {
        let famille = famille.then_some(actor);
        Some(
            mandat_du_beneficiaire(conn, etab, foyer, credit, famille)
                .await?
                .map_err(conflit)?,
        )
    } else {
        None
    };
    let seuil = seuil_seconde(conn, etab).await?;
    let id = Uuid::new_v4();
    let numero = prochain_numero(conn, etab, "pay_remboursement").await?;
    sqlx::query(
        "INSERT INTO ent_pay_remboursement (id, etablissement_id, numero, credit_id, foyer_id, montant_centimes, mode, mandat_id,
                seuil_seconde_validation_centimes, demande_par, iban_saisi_id)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id)
    .bind(etab)
    .bind(numero)
    .bind(credit)
    .bind(foyer)
    .bind(montant)
    .bind(&b.mode)
    .bind(mandat)
    .bind(seuil)
    .bind(actor)
    .bind(iban_saisi)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_pay_credit_mouvement (id, etablissement_id, credit_id, type, montant_centimes, remboursement_id, cree_par)
         VALUES ($1, $2, $3, 'remboursement', $4, $5, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(credit)
    .bind(montant)
    .bind(id)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    evt(
        conn,
        etab,
        &format!("{EVT_REMBOURSEMENT}_demande"),
        id,
        Some(actor),
        &[],
    )
    .await?;
    journaliser_tx(
        conn,
        &Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            "remboursement.demander",
            "remboursement",
        )
        .objet(id)
        .foyer(foyer)
        .montant(montant),
    )
    .await?;
    Ok(id)
}

/// Part caution des factures du foyer réellement réglée (le reste de la pièce est servi d'abord), plus les déclarations, moins
/// les restitutions déjà au registre (`exclure` : le crédit en cours de validation). Une caution : article du modèle `CAUTION`
/// ou tenu sur un compte de dépôts reçus (275).
async fn caution_foyer(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, exclure: Option<Uuid>) -> Result<CautionFoyerDto, EntDbError> {
    let (encaissee, declaree, rendue): (i64, i64, i64) = sqlx::query_as(
        "WITH pieces AS (
            SELECT f.total_centimes AS total,
                   sum(l.quantite::BIGINT * l.montant_unitaire_centimes)::BIGINT AS caution,
                   coalesce((SELECT sum(e.montant_centimes) FROM ent_fac_encaissement e
                              WHERE e.etablissement_id = f.etablissement_id AND e.facture_id = f.id), 0)::BIGINT AS encaisse,
                   coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x
                              WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id AND x.piece = 'avoir'), 0)::BIGINT AS avoirs
              FROM ent_fac_facture f
              JOIN ent_fac_ligne l ON l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
              JOIN ent_fin_article a ON a.etablissement_id = l.etablissement_id AND a.id = l.article_id
             WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.type_piece = 'facture' AND f.statut <> 'brouillon'
               AND (a.modele_code = 'CAUTION' OR a.compte_produit LIKE '275%')
             GROUP BY f.id, f.etablissement_id, f.total_centimes
         )
         SELECT coalesce((SELECT sum(greatest(0, least(
                    caution - greatest(0, avoirs - (total - caution)),
                    encaisse - greatest(0, total - caution - avoirs)))) FROM pieces), 0)::BIGINT,
                coalesce((SELECT sum(d.montant_centimes) FROM ent_pay_caution_declaree d WHERE d.etablissement_id = $1 AND d.foyer_id = $2
                            AND NOT EXISTS (SELECT 1 FROM ent_pay_caution_annulation a
                                             WHERE a.etablissement_id = d.etablissement_id AND a.declaration_id = d.id)), 0)::BIGINT,
                coalesce((SELECT sum(montant_centimes) FROM ent_pay_credit WHERE etablissement_id = $1 AND foyer_id = $2
                            AND origine = 'caution' AND id IS DISTINCT FROM $3), 0)::BIGINT",
    )
    .bind(etab)
    .bind(foyer)
    .bind(exclure)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let lues: Vec<(Uuid, i64, String, DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT d.id, d.montant_centimes, d.motif, d.declare_le, a.motif
           FROM ent_pay_caution_declaree d
           LEFT JOIN ent_pay_caution_annulation a ON a.etablissement_id = d.etablissement_id AND a.declaration_id = d.id
          WHERE d.etablissement_id = $1 AND d.foyer_id = $2 ORDER BY d.declare_le DESC LIMIT 100",
    )
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(CautionFoyerDto {
        declarations: lues
            .into_iter()
            .map(|l| DeclarationCautionDto { id: l.0, montant_centimes: l.1, motif: l.2, declaree_le: l.3, annulation_motif: l.4 })
            .collect(),
        encaissee_centimes: encaissee,
        declaree_centimes: declaree,
        rendue_centimes: rendue,
        disponible_centimes: (encaissee + declaree - rendue).max(0),
    })
}

/// R : on ne rend pas plus de caution qu'on n'en a reçu.
async fn exiger_caution_disponible(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, montant: i64, exclure: Option<Uuid>) -> Result<(), EntDbError> {
    let c = caution_foyer(conn, etab, foyer, exclure).await?;
    if montant > c.disponible_centimes {
        return Err(EntDbError::ConflitDossierDetail(format!(
            "la restitution dépasse la caution reçue : {} reçus et pas encore rendus. Si la caution a été reçue hors de l'ENT (ancien logiciel, chèque conservé), la déclarer reçue d'abord",
            crate::finances::euros(c.disponible_centimes)
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn seule_la_situation_oubli_ne_suspend_pas() {
        for (code, _, suspend) in SITUATIONS {
            assert_eq!(suspend, code != "oubli");
        }
        assert!(situation_connue("deuil").unwrap().2);
        assert!(situation_connue("inconnue").is_none());
    }

    #[test]
    fn pas_de_relance_le_vendredi_ni_la_veille_d_un_jour_non_ouvre() {
        // Vendredi 4 décembre 2026.
        assert!(!jour_relance_autorise(2, d(2026, 12, 4)));
        assert!(!jour_relance_autorise(3, d(2026, 12, 4)));
        assert!(jour_relance_autorise(1, d(2026, 12, 4)));
        // Jeudi 24 décembre : le lendemain est le 25 (non ouvré, TARGET).
        assert!(!jour_relance_autorise(2, d(2026, 12, 24)));
        // Mardi 8 décembre : tout va bien.
        assert!(jour_relance_autorise(2, d(2026, 12, 8)));
        assert!(jour_relance_autorise(0, d(2026, 12, 24)));
    }

    #[test]
    fn les_paliers_3_et_4_sont_n3() {
        assert!(!palier_exige_n3(2));
        assert!(palier_exige_n3(3));
        assert!(palier_exige_n3(4));
    }

    #[test]
    fn mois_ecoules_et_alerte_de_prescription() {
        assert_eq!(mois_ecoules(d(2025, 6, 15), d(2026, 12, 14)), 17);
        assert_eq!(mois_ecoules(d(2025, 6, 15), d(2026, 12, 15)), 18);
        assert_eq!(mois_ecoules(d(2026, 12, 20), d(2026, 12, 14)), 0);
    }

    #[test]
    fn seconde_validation_au_dela_du_seuil() {
        assert!(!seconde_validation_requise(5_000_000, 5_000_000));
        assert!(seconde_validation_requise(5_000_001, 5_000_000));
        assert_eq!(
            statut_apres_validation(false, "a_valider"),
            Some("valide")
        );
        assert_eq!(
            statut_apres_validation(true, "a_valider"),
            Some("attente_seconde_validation")
        );
        assert_eq!(
            statut_apres_validation(true, "attente_seconde_validation"),
            Some("valide")
        );
        assert_eq!(statut_apres_validation(false, "remis"), None);
    }

    #[test]
    fn origines_lisibles() {
        for o in ORIGINES_MANUELLES {
            assert_ne!(libelle_origine(o), "Crédit");
        }
    }
}
