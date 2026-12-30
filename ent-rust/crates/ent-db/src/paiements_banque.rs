//! Paiements, lots P5a et P5b : relevés bancaires et rapprochement (`25_PAIEMENTS.md` §9, §15.7 ; PAY-175 à PAY-179 ;
//! R-P12, R-P13, R-P23 ; migration 5508).
//!
//! | Commande / lecture                | Qui          | Effet                                                                              |
//! |-----------------------------------|--------------|------------------------------------------------------------------------------------|
//! | `creer_profil_import_for_actor`   | comptabilité | profil d'import CSV (colonnes, séparateur, date, décimale)                        |
//! | `importer_releve_for_actor`       | comptabilité | camt.053 / 054 ou CSV ; **idempotent** (empreinte du contenu, compte + numéro) ; fichier conservé |
//! | `rapprocher_for_actor`            | comptabilité | rapproche ce qui est **certain** (e2e, référence de pièce, montant + date) ; rien d'autre |
//! | `exceptions_for_actor`            | comptabilité | file d'exceptions, avec **suggestions** jamais appliquées seules                  |
//! | `affecter_ligne_for_actor`        | comptabilité | choix humain pour une ligne de la file                                             |
//! | `annuler_rapprochement_for_actor` | comptabilité | défait un lien (motif, trace)                                                      |
//!
//! Garanties : un relevé est un **fait en ajout seul** (déclencheur) ; un relevé réimporté ne produit **aucune** ligne
//! (R-P23) ; un fichier tronqué ou incohérent est refusé en entier (`ent-bank`) ; l'IBAN du compte porteur n'est jamais
//! stocké (empreinte HMAC et masque) ; **aucune imputation sans certitude** (R-P13) : deux règlements de même montant le même
//! jour ne se rapprochent pas seuls ; un virement n'est imputé que s'il cite **une seule** pièce ouverte pour son **montant
//! exact** ; les frais bancaires vont au 48 (port `comptabiliser`), jamais sur une famille ; les événements `paiements.*`
//! n'ont ni montant ni IBAN. Droits : `facturation.gerer` / `facturation.lire`, comme P1a et P2 (bascule vers
//! `paiements.banque` au lot P1d, une seule fois, règle 21). Le simulateur `ent-bank` historique reste réservé au labo.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_bank::releve::{
    self, csv::FormatDate, csv::ProfilCsv, regles, ErreurReleve, FormatReleve, ReleveLu,
};
use ent_events::AggregateKind;
use ent_types::comptabilite::{FaitComptable, ImputationFait};
use ent_types::paiements_banque::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::documents_signature::sha256_hex;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, introuvable, invalide, publier, verrou_foyer, FactureRow,
    SELECT_FACTURE,
};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

pub const EVT_RELEVE_IMPORTE: &str = "paiements.releve_importe";
pub const EVT_RAPPROCHEMENT: &str = "paiements.rapprochement";
pub const EVT_RAPPROCHEMENT_ANNULE: &str = "paiements.rapprochement_annule";

const USAGE_EMPREINTE: &str = "iban-empreinte:v1";
/// Un chèque ou des espèces saisis au guichet sont crédités par la banque dans les 10 jours qui suivent.
const FENETRE_JOURS: i64 = 10;
const LIGNES_PAR_PASSE: i64 = 20_000;
const SUGGESTIONS_MAX: usize = 5;

fn erreur_releve(e: ErreurReleve) -> EntDbError {
    match e {
        ErreurReleve::Taille => invalide("fichier trop volumineux (12 Mo au plus)"),
        ErreurReleve::Xml(m)
        | ErreurReleve::Format(m)
        | ErreurReleve::Incoherent(m)
        | ErreurReleve::Profil(m) => invalide(m),
        ErreurReleve::Ligne(n, m) => {
            EntDbError::ConflitDossierDetail(format!("relevé refusé en entier, ligne {n} : {m}"))
        }
        ErreurReleve::Vide => invalide("relevé vide"),
    }
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let t = m.trim();
    if t.chars().count() < 3 {
        return Err(invalide(
            "un motif d'au moins trois caractères est obligatoire",
        ));
    }
    if t.chars().count() > 300 {
        return Err(invalide("motif trop long"));
    }
    Ok(t.to_string())
}

// ── Profils d'import ─────────────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct ProfilRow {
    id: Uuid,
    nom: String,
    separateur: String,
    entete: bool,
    format_date: String,
    decimal: String,
    col_date: i32,
    col_valeur: Option<i32>,
    col_libelle: i32,
    col_montant: Option<i32>,
    col_debit: Option<i32>,
    col_credit: Option<i32>,
    col_reference: Option<i32>,
    col_e2e: Option<i32>,
    col_contrepartie: Option<i32>,
}

const SELECT_PROFIL: &str = "SELECT id, nom, separateur, entete, format_date, decimal, col_date, col_valeur, col_libelle, col_montant, \
    col_debit, col_credit, col_reference, col_e2e, col_contrepartie FROM ent_fin_releve_profil";

impl ProfilRow {
    fn dto(self) -> ProfilImportDto {
        ProfilImportDto {
            id: self.id,
            nom: self.nom,
            separateur: self.separateur,
            entete: self.entete,
            format_date: self.format_date,
            decimal: self.decimal,
            col_date: self.col_date,
            col_valeur: self.col_valeur,
            col_libelle: self.col_libelle,
            col_montant: self.col_montant,
            col_debit: self.col_debit,
            col_credit: self.col_credit,
            col_reference: self.col_reference,
            col_e2e: self.col_e2e,
            col_contrepartie: self.col_contrepartie,
        }
    }

    fn profil_csv(&self) -> Result<ProfilCsv, EntDbError> {
        let col = |c: Option<i32>| {
            c.map(|v| usize::try_from(v).map_err(|_| invalide("colonne négative")))
        };
        let un = |s: &str| s.chars().next().ok_or(invalide("séparateur vide"));
        let p = ProfilCsv {
            separateur: un(&self.separateur)?,
            entete: self.entete,
            format_date: FormatDate::parse_code(&self.format_date)
                .ok_or(invalide("format de date inconnu"))?,
            decimal: un(&self.decimal)?,
            col_date: usize::try_from(self.col_date).map_err(|_| invalide("colonne négative"))?,
            col_valeur: col(self.col_valeur).transpose()?,
            col_libelle: usize::try_from(self.col_libelle)
                .map_err(|_| invalide("colonne négative"))?,
            col_montant: col(self.col_montant).transpose()?,
            col_debit: col(self.col_debit).transpose()?,
            col_credit: col(self.col_credit).transpose()?,
            col_reference: col(self.col_reference).transpose()?,
            col_e2e: col(self.col_e2e).transpose()?,
            col_contrepartie: col(self.col_contrepartie).transpose()?,
        };
        p.valider().map_err(erreur_releve)?;
        Ok(p)
    }
}

// ── Lignes et rapprochements (lignes SQL) ────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow, Clone)]
struct LigneRow {
    id: Uuid,
    releve_id: Uuid,
    rang: i32,
    date_operation: NaiveDate,
    date_valeur: Option<NaiveDate>,
    montant_centimes: i64,
    libelle: String,
    reference: Option<String>,
    end_to_end_id: Option<String>,
    contrepartie_nom: Option<String>,
    code_banque: Option<String>,
    retour: bool,
    motif_retour: Option<String>,
}

const COLS_LIGNE: &str = "l.id, l.releve_id, l.rang, l.date_operation, l.date_valeur, l.montant_centimes, l.libelle, l.reference, \
    l.end_to_end_id, l.contrepartie_nom, l.code_banque, l.retour, l.motif_retour";

#[derive(sqlx::FromRow)]
struct RapprochementRow {
    id: Uuid,
    ligne_id: Uuid,
    objet_type: String,
    objet_id: Option<Uuid>,
    foyer_id: Option<Uuid>,
    mode: String,
    regle: String,
    ecriture_id: Option<Uuid>,
    motif: Option<String>,
    cree_le: DateTime<Utc>,
    annule_le: Option<DateTime<Utc>>,
}

const COLS_RAPPROCHEMENT: &str = "id, ligne_id, objet_type, objet_id, foyer_id, mode, regle, ecriture_id, motif, cree_le, annule_le";

impl RapprochementRow {
    fn dto(self) -> RapprochementDto {
        RapprochementDto {
            id: self.id,
            ligne_id: self.ligne_id,
            objet_type: self.objet_type,
            objet_id: self.objet_id,
            foyer_id: self.foyer_id,
            mode: self.mode,
            regle: self.regle,
            ecriture_id: self.ecriture_id,
            motif: self.motif,
            cree_le: self.cree_le,
            annule_le: self.annule_le,
        }
    }
}

impl LigneRow {
    fn dto(&self, rapprochement: Option<RapprochementDto>) -> LigneReleveDto {
        LigneReleveDto {
            id: self.id,
            releve_id: self.releve_id,
            rang: self.rang,
            date_operation: self.date_operation,
            date_valeur: self.date_valeur,
            montant_centimes: self.montant_centimes,
            libelle: self.libelle.clone(),
            reference: self.reference.clone(),
            end_to_end_id: self.end_to_end_id.clone(),
            contrepartie_nom: self.contrepartie_nom.clone(),
            code_banque: self.code_banque.clone(),
            retour: self.retour,
            motif_retour: self.motif_retour.clone(),
            etat: if rapprochement.is_some() {
                "rapprochee"
            } else {
                "exception"
            }
            .to_string(),
            rapprochement,
        }
    }

    /// Jour qui sert aux fenêtres de rapprochement : la valeur bancaire si elle existe.
    fn jour(&self) -> NaiveDate {
        self.date_valeur.unwrap_or(self.date_operation)
    }

    /// Texte où chercher une référence de pièce.
    fn texte(&self) -> String {
        format!(
            "{} {}",
            self.libelle,
            self.reference.as_deref().unwrap_or("")
        )
    }
}

// ── Analyse : décision certaine ou exception ─────────────────────────────────────────────────────────────────────

enum ActionPrelevement {
    Executer,
    DejaExecute,
    Rejeter(String),
    DejaRejete,
}

enum Decision {
    Prelevement {
        id: Uuid,
        foyer_id: Uuid,
        action: ActionPrelevement,
    },
    Reglement {
        id: Uuid,
        foyer_id: Uuid,
        regle: &'static str,
    },
    Virement {
        facture_id: Uuid,
        foyer_id: Uuid,
    },
    /// Un seul crédit pour tout un bordereau de chèques.
    Remise {
        id: Uuid,
    },
    Frais,
    Exception {
        raison: &'static str,
        explication: String,
        suggestions: Vec<SuggestionDto>,
    },
}

fn exception(
    raison: &'static str,
    explication: impl Into<String>,
    suggestions: Vec<SuggestionDto>,
) -> Decision {
    Decision::Exception {
        raison,
        explication: explication.into(),
        suggestions,
    }
}

fn euros(c: i64) -> String {
    let (e, r) = (c.abs() / 100, c.abs() % 100);
    format!("{}{e},{r:02} €", if c < 0 { "-" } else { "" })
}

struct Ouverte {
    id: Uuid,
    numero: String,
    foyer_id: Uuid,
    foyer: String,
    reste: i64,
}

/// Lignes d'un relevé à insérer : celles qui ne sont pas déjà connues (même compte, même date, même montant, même libellé,
/// même référence, même identifiant de bout en bout, même sens), en comparant les effectifs.
async fn lignes_a_inserer<'a>(
    conn: &mut PgConnection,
    etab: Uuid,
    compte_empreinte: Option<&str>,
    releve_id: Uuid,
    lignes: &'a [ent_bank::releve::LigneReleve],
) -> Result<Vec<&'a ent_bank::releve::LigneReleve>, EntDbError> {
    let (Some(min), Some(max)) = (
        lignes.iter().map(|l| l.date_operation).min(),
        lignes.iter().map(|l| l.date_operation).max(),
    ) else {
        return Ok(Vec::new());
    };
    let connues: Vec<(NaiveDate, i64, String, String, String, bool, i64)> = sqlx::query_as(
        "SELECT l.date_operation, l.montant_centimes, l.libelle, coalesce(l.reference, ''), coalesce(l.end_to_end_id, ''), l.retour, count(*)::BIGINT
           FROM ent_fin_releve_ligne l
           JOIN ent_fin_releve r ON r.etablissement_id = l.etablissement_id AND r.id = l.releve_id
          WHERE l.etablissement_id = $1 AND l.releve_id <> $2 AND r.compte_empreinte IS NOT DISTINCT FROM $3
            AND l.date_operation BETWEEN $4 AND $5
          GROUP BY 1, 2, 3, 4, 5, 6",
    )
    .bind(etab)
    .bind(releve_id)
    .bind(compte_empreinte)
    .bind(min)
    .bind(max)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut restant: std::collections::HashMap<
        (NaiveDate, i64, String, String, String, bool),
        i64,
    > = connues
        .into_iter()
        .map(|(d, m, l, r, e, ret, n)| ((d, m, l, r, e, ret), n))
        .collect();
    let mut a_inserer = Vec::new();
    for l in lignes {
        let cle = (
            l.date_operation,
            l.montant_centimes,
            l.libelle.clone(),
            l.reference.clone().unwrap_or_default(),
            l.end_to_end_id.clone().unwrap_or_default(),
            l.retour,
        );
        match restant.get_mut(&cle) {
            Some(n) if *n > 0 => *n -= 1,
            _ => a_inserer.push(l),
        }
    }
    Ok(a_inserer)
}

async fn factures_ouvertes(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<Ouverte>, EntDbError> {
    let rows: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture' ORDER BY f.emise_at, f.numero"
    ))
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .filter(|f| f.reste() > 0)
        .map(|f| Ouverte {
            id: f.id,
            numero: f.numero.clone(),
            foyer_id: f.foyer_id,
            foyer: f.libelle_foyer(),
            reste: f.reste(),
        })
        .collect())
}

#[derive(sqlx::FromRow)]
struct ReglementCandidat {
    id: Uuid,
    foyer_id: Uuid,
    montant_centimes: i64,
    moyen: String,
    recu_le: NaiveDate,
    reference: Option<String>,
}

/// Règlements saisis (guichet, virement identifié) pas encore adossés à une ligne de relevé, de ce montant, reçus dans les
/// `FENETRE_JOURS` qui précèdent le crédit bancaire.
async fn reglements_candidats(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneRow,
) -> Result<Vec<ReglementCandidat>, EntDbError> {
    let jour = l.jour();
    sqlx::query_as(
        "SELECT r.id, r.foyer_id, r.montant_centimes, r.moyen, r.recu_le, r.reference FROM ent_fin_reglement r
          WHERE r.etablissement_id = $1 AND r.montant_centimes = $2 AND r.recu_le BETWEEN $3 AND $4
            AND NOT EXISTS (SELECT 1 FROM ent_fin_rapprochement x WHERE x.etablissement_id = r.etablissement_id
                             AND x.objet_type = 'reglement' AND x.objet_id = r.id AND x.annule_le IS NULL)
            AND NOT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)
            AND NOT EXISTS (SELECT 1 FROM ent_fin_remise_ligne rl JOIN ent_fin_rapprochement x
                              ON x.etablissement_id = rl.etablissement_id AND x.objet_type = 'remise' AND x.objet_id = rl.remise_id AND x.annule_le IS NULL
                             WHERE rl.etablissement_id = r.etablissement_id AND rl.reglement_id = r.id)
          ORDER BY r.recu_le, r.id",
    )
    .bind(etab)
    .bind(l.montant_centimes)
    .bind(jour - Duration::days(FENETRE_JOURS))
    .bind(jour + Duration::days(1))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Bordereaux de ce total, établis dans les `FENETRE_JOURS` qui précèdent le crédit, dont aucun chèque n'est annulé ni déjà
/// adossé à une ligne.
async fn remises_candidates(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneRow,
) -> Result<Vec<(Uuid, i32, i32)>, EntDbError> {
    let jour = l.jour();
    sqlx::query_as(
        "SELECT m.id, m.numero, m.nombre FROM ent_fin_remise m
          WHERE m.etablissement_id = $1 AND m.total_centimes = $2 AND m.cree_le::date BETWEEN $3 AND $4
            AND NOT EXISTS (SELECT 1 FROM ent_fin_rapprochement x WHERE x.etablissement_id = m.etablissement_id
                             AND x.objet_type = 'remise' AND x.objet_id = m.id AND x.annule_le IS NULL)
            AND NOT EXISTS (SELECT 1 FROM ent_fin_remise_ligne rl JOIN ent_fin_rapprochement x
                              ON x.etablissement_id = rl.etablissement_id AND x.objet_type = 'reglement' AND x.objet_id = rl.reglement_id AND x.annule_le IS NULL
                             WHERE rl.etablissement_id = m.etablissement_id AND rl.remise_id = m.id)
            AND NOT EXISTS (SELECT 1 FROM ent_fin_remise_ligne rl JOIN ent_fin_reglement_annulation a
                              ON a.etablissement_id = rl.etablissement_id AND a.reglement_id = rl.reglement_id
                             WHERE rl.etablissement_id = m.etablissement_id AND rl.remise_id = m.id)
          ORDER BY m.numero",
    )
    .bind(etab)
    .bind(l.montant_centimes)
    .bind(jour - Duration::days(FENETRE_JOURS))
    .bind(jour + Duration::days(1))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Combien de lignes de crédit **non rapprochées**, de ce montant, rivalisent pour les mêmes règlements ?
async fn lignes_concurrentes(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneRow,
) -> Result<i64, EntDbError> {
    let jour = l.jour();
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_fin_releve_ligne x
          WHERE x.etablissement_id = $1 AND x.montant_centimes = $2
            AND coalesce(x.date_valeur, x.date_operation) BETWEEN $3 AND $4
            AND NOT EXISTS (SELECT 1 FROM ent_fin_rapprochement r WHERE r.etablissement_id = x.etablissement_id
                             AND r.ligne_id = x.id AND r.annule_le IS NULL)",
    )
    .bind(etab)
    .bind(l.montant_centimes)
    .bind(jour - Duration::days(FENETRE_JOURS))
    .bind(jour + Duration::days(FENETRE_JOURS))
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(n)
}

fn suggestions_factures(l: &LigneRow, ouvertes: &[Ouverte]) -> Vec<SuggestionDto> {
    let mut out: Vec<SuggestionDto> = Vec::new();
    let credit = l.montant_centimes;
    let nom = l.contrepartie_nom.as_deref().unwrap_or("");
    for f in ouvertes {
        let exact = f.reste == credit;
        let proche = !nom.is_empty() && regles::nom_proche(nom, &f.foyer);
        let raison = match (exact, proche) {
            (true, true) => "montant exact du reste dû et nom proche",
            (true, false) => "montant exact du reste dû",
            (false, true) => "nom proche du payeur",
            (false, false) => continue,
        };
        out.push(SuggestionDto {
            cible: "facture".into(),
            objet_id: f.id,
            foyer_id: Some(f.foyer_id),
            libelle: format!("{} — {} (reste {})", f.numero, f.foyer, euros(f.reste)),
            montant_centimes: f.reste,
            raison: raison.into(),
        });
        if out.len() >= SUGGESTIONS_MAX {
            break;
        }
    }
    out
}

fn suggestions_reglements(cands: &[ReglementCandidat]) -> Vec<SuggestionDto> {
    cands
        .iter()
        .take(SUGGESTIONS_MAX)
        .map(|r| SuggestionDto {
            cible: "reglement".into(),
            objet_id: r.id,
            foyer_id: Some(r.foyer_id),
            libelle: format!(
                "Règlement {} du {} ({})",
                r.moyen,
                r.recu_le,
                euros(r.montant_centimes)
            ),
            montant_centimes: r.montant_centimes,
            raison: "même montant, reçu quelques jours avant le crédit".into(),
        })
        .collect()
}

#[derive(sqlx::FromRow)]
struct PrelevementLu {
    id: Uuid,
    facture_id: Uuid,
    foyer_id: Uuid,
    montant_centimes: i64,
    statut: String,
}

async fn analyser(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneRow,
    ouvertes: &[Ouverte],
) -> Result<Decision, EntDbError> {
    // 1. Prélèvement émis par l'établissement : l'identifiant de bout en bout est une certitude.
    if let Some(e2e) = &l.end_to_end_id {
        let p: Option<PrelevementLu> = sqlx::query_as(
            "SELECT id, facture_id, foyer_id, montant_centimes, statut FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND end_to_end_id = $2",
        )
        .bind(etab)
        .bind(e2e)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(p) = p {
            if p.montant_centimes != l.montant_centimes.abs() {
                return Ok(exception(
                    "montant_different",
                    format!(
                        "la banque porte {} pour un prélèvement de {}",
                        euros(l.montant_centimes.abs()),
                        euros(p.montant_centimes)
                    ),
                    vec![],
                ));
            }
            let (id, foyer_id) = (p.id, p.foyer_id);
            let encaissement = l.montant_centimes > 0 && !l.retour;
            // La famille a payé entre-temps : la pièce n'accepte plus tout le prélèvement.
            if encaissement && p.statut == "exporte" {
                let reste = crate::finances::facture_row(conn, etab, p.facture_id)
                    .await?
                    .reste();
                if reste < p.montant_centimes {
                    return Ok(exception(
                        "trop_percu",
                        format!(
                            "prélèvement de {} passé alors que la pièce ne doit plus que {} : constater le lot, l'excédent devient un crédit du foyer",
                            euros(p.montant_centimes),
                            euros(reste)
                        ),
                        vec![],
                    ));
                }
            }
            return Ok(match (encaissement, p.statut.as_str()) {
                (true, "exporte") => Decision::Prelevement { id, foyer_id, action: ActionPrelevement::Executer },
                (true, "execute") => Decision::Prelevement { id, foyer_id, action: ActionPrelevement::DejaExecute },
                (true, "rejete") => exception("prelevement_inexploitable", "crédit reçu pour un prélèvement déjà rejeté : à traiter comme R-transaction (lot P4)", vec![]),
                (false, "exporte") => {
                    let motif = l.motif_retour.clone().unwrap_or_else(|| "REJET_BANQUE".to_string());
                    Decision::Prelevement { id, foyer_id, action: ActionPrelevement::Rejeter(motif) }
                }
                (false, "rejete") => Decision::Prelevement { id, foyer_id, action: ActionPrelevement::DejaRejete },
                (false, "execute") => exception("retour_apres_execution", "retour d'un prélèvement déjà encaissé : R-transaction à traiter (lot P4), rien n'est contre-passé ici", vec![]),
                _ => exception("prelevement_inexploitable", "le prélèvement n'a pas été remis à la banque", vec![]),
            });
        }
    }
    // 2. Débits : frais bancaires (certains par leur code ou leur libellé), sinon file.
    if l.montant_centimes < 0 {
        if regles::est_frais_bancaires(l.code_banque.as_deref(), &l.libelle) {
            return Ok(Decision::Frais);
        }
        return Ok(exception(
            "debit_inconnu",
            "débit sans prélèvement ni nature connue : à affecter (frais, remboursement, achat)",
            vec![],
        ));
    }
    // 3. Crédits : référence de pièce, puis règlement déjà saisi.
    let texte = l.texte();
    let citees: Vec<&Ouverte> = ouvertes
        .iter()
        .filter(|f| regles::cite_numero(&texte, &f.numero))
        .collect();
    let candidats = reglements_candidats(conn, etab, l).await?;
    if citees.len() > 1 {
        let sugg = citees
            .iter()
            .take(SUGGESTIONS_MAX)
            .map(|f| SuggestionDto {
                cible: "facture".into(),
                objet_id: f.id,
                foyer_id: Some(f.foyer_id),
                libelle: format!("{} — {} (reste {})", f.numero, f.foyer, euros(f.reste)),
                montant_centimes: f.reste,
                raison: "citée dans la référence du virement".into(),
            })
            .collect();
        return Ok(exception(
            "ambigu",
            "le virement cite plusieurs pièces : à ventiler par la comptabilité",
            sugg,
        ));
    }
    if let [f] = citees.as_slice() {
        // Un règlement déjà saisi pour ce foyer, de ce montant, relie la ligne sans rien créer.
        let memes: Vec<&ReglementCandidat> = candidats
            .iter()
            .filter(|r| r.foyer_id == f.foyer_id)
            .collect();
        if let [r] = memes.as_slice() {
            return Ok(Decision::Reglement {
                id: r.id,
                foyer_id: r.foyer_id,
                regle: "reference_facture",
            });
        }
        if memes.len() > 1 {
            return Ok(exception(
                "ambigu",
                "plusieurs règlements saisis de même montant pour ce foyer",
                suggestions_reglements(&candidats),
            ));
        }
        if f.reste == l.montant_centimes {
            return Ok(Decision::Virement {
                facture_id: f.id,
                foyer_id: f.foyer_id,
            });
        }
        return Ok(exception(
            "montant_different",
            format!(
                "le virement cite {} dont le reste dû est {} ; reçu {}",
                f.numero,
                euros(f.reste),
                euros(l.montant_centimes)
            ),
            suggestions_factures(l, ouvertes)
                .into_iter()
                .chain(suggestions_reglements(&candidats))
                .take(SUGGESTIONS_MAX)
                .collect(),
        ));
    }
    // Pas de pièce citée : référence identique à celle d'un règlement saisi, sinon montant + date (chèques, espèces).
    if let Some(r) = l
        .reference
        .as_deref()
        .map(regles::forme)
        .filter(|r| !r.is_empty())
    {
        let memes: Vec<&ReglementCandidat> = candidats
            .iter()
            .filter(|c| c.reference.as_deref().map(regles::forme).as_deref() == Some(r.as_str()))
            .collect();
        if let [c] = memes.as_slice() {
            return Ok(Decision::Reglement {
                id: c.id,
                foyer_id: c.foyer_id,
                regle: "reference",
            });
        }
    }
    let bordereaux = remises_candidates(conn, etab, l).await?;
    // Un bordereau, une seule ligne de ce montant, aucun règlement isolé du même montant : le crédit est certain.
    if let [(id, ..)] = bordereaux.as_slice() {
        if candidats.is_empty() && lignes_concurrentes(conn, etab, l).await? == 1 {
            return Ok(Decision::Remise { id: *id });
        }
    }
    let remises: Vec<&ReglementCandidat> = candidats
        .iter()
        .filter(|c| c.moyen == "cheque" || c.moyen == "especes")
        .collect();
    if let [c] = remises.as_slice() {
        // Un seul règlement, une seule ligne : sinon c'est ambigu (deux chèques de même montant le même jour).
        if candidats.len() == 1
            && bordereaux.is_empty()
            && lignes_concurrentes(conn, etab, l).await? == 1
        {
            return Ok(Decision::Reglement {
                id: c.id,
                foyer_id: c.foyer_id,
                regle: "montant_date",
            });
        }
    }
    let mut sugg: Vec<SuggestionDto> = bordereaux
        .iter()
        .map(|(id, numero, nombre)| SuggestionDto {
            cible: "remise".into(),
            objet_id: *id,
            foyer_id: None,
            libelle: format!(
                "Bordereau de chèques n° {numero} ({nombre} chèques, {})",
                euros(l.montant_centimes)
            ),
            montant_centimes: l.montant_centimes,
            raison: "total du bordereau égal au crédit".into(),
        })
        .collect();
    sugg.extend(suggestions_reglements(&candidats));
    sugg.extend(suggestions_factures(l, ouvertes));
    sugg.truncate(SUGGESTIONS_MAX);
    if candidats.len() + bordereaux.len() > 1
        || (candidats.len() + bordereaux.len() == 1
            && lignes_concurrentes(conn, etab, l).await? > 1)
    {
        return Ok(exception("ambigu", "plusieurs règlements ou plusieurs lignes se ressemblent : aucun rapprochement automatique", sugg));
    }
    Ok(exception(
        "credit_inconnu",
        "crédit non identifié : à affecter à une pièce, à un règlement ou à un tiers",
        sugg,
    ))
}

impl PgEnt {
    // ── Profils ────────────────────────────────────────────────────────────────────────────────────────────────────

    /// PAY-108 — profil d'import d'un CSV de la banque.
    pub async fn creer_profil_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ProfilImportBody,
    ) -> Result<ProfilImportDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let nom = b.nom.trim();
        if nom.is_empty() || nom.chars().count() > 80 {
            return Err(invalide("nom du profil de 1 à 80 caractères"));
        }
        let col = |c: Option<i32>| -> Result<Option<usize>, EntDbError> {
            c.map(|v| {
                usize::try_from(v)
                    .ok()
                    .filter(|v| *v <= 60)
                    .ok_or(invalide("numéro de colonne de 0 à 60"))
            })
            .transpose()
        };
        let un = |s: &str| -> Result<char, EntDbError> {
            let mut it = s.chars();
            match (it.next(), it.next()) {
                (Some(c), None) => Ok(c),
                _ => Err(invalide("un seul caractère attendu")),
            }
        };
        let p = ProfilCsv {
            separateur: un(&b.separateur)?,
            entete: b.entete,
            format_date: FormatDate::parse_code(&b.format_date).ok_or(invalide(
                "format de date : jj/mm/aaaa, aaaa-mm-jj ou jj/mm/aa",
            ))?,
            decimal: un(&b.decimal)?,
            col_date: col(Some(b.col_date))?.unwrap_or(0),
            col_valeur: col(b.col_valeur)?,
            col_libelle: col(Some(b.col_libelle))?.unwrap_or(0),
            col_montant: col(b.col_montant)?,
            col_debit: col(b.col_debit)?,
            col_credit: col(b.col_credit)?,
            col_reference: col(b.col_reference)?,
            col_e2e: col(b.col_e2e)?,
            col_contrepartie: col(b.col_contrepartie)?,
        };
        p.valider().map_err(erreur_releve)?;
        let mut tx = self.fin_tx(etab).await?;
        let id = Uuid::new_v4();
        let r = sqlx::query(
            "INSERT INTO ent_fin_releve_profil (id, etablissement_id, nom, separateur, entete, format_date, decimal, col_date, col_valeur,
                    col_libelle, col_montant, col_debit, col_credit, col_reference, col_e2e, col_contrepartie, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17)",
        )
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(&b.separateur)
        .bind(b.entete)
        .bind(&b.format_date)
        .bind(&b.decimal)
        .bind(b.col_date)
        .bind(b.col_valeur)
        .bind(b.col_libelle)
        .bind(b.col_montant)
        .bind(b.col_debit)
        .bind(b.col_credit)
        .bind(b.col_reference)
        .bind(b.col_e2e)
        .bind(b.col_contrepartie)
        .bind(actor)
        .execute(&mut *tx)
        .await;
        if let Err(e) = r {
            return Err(if crate::finances::est_doublon(&e) {
                conflit("un profil de ce nom existe déjà")
            } else {
                db(e)
            });
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "releve.profil_creer",
                "releve_profil",
            )
            .objet(id)
            .detail("profil d'import CSV"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let row: ProfilRow = {
            let mut tx = self.fin_tx(etab).await?;
            sqlx::query_as(&format!(
                "{SELECT_PROFIL} WHERE etablissement_id = $1 AND id = $2"
            ))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        };
        Ok(row.dto())
    }

    pub async fn profils_import_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ProfilImportDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<ProfilRow> = sqlx::query_as(&format!(
            "{SELECT_PROFIL} WHERE etablissement_id = $1 AND actif ORDER BY nom"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(ProfilRow::dto).collect())
    }

    // ── Import (P5a) ─────────────────────────────────────────────────────────────────────────────────────────────

    /// PAY-175 — importe un relevé. Un relevé déjà importé (même contenu) est **ignoré** : aucune ligne nouvelle.
    pub async fn importer_releve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ImporterReleveBody,
    ) -> Result<ImportReleveDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.contenu.len() > releve::TAILLE_MAX {
            return Err(erreur_releve(ErreurReleve::Taille));
        }
        let (lus, profil_id): (Vec<ReleveLu>, Option<Uuid>) = match b.format.as_str() {
            "camt" => (releve::lire_camt(&b.contenu).map_err(erreur_releve)?, None),
            "csv" => {
                let pid = b
                    .profil_id
                    .ok_or(invalide("un profil d'import est obligatoire pour un CSV"))?;
                let row: Option<ProfilRow> = {
                    let mut tx = self.fin_tx(etab).await?;
                    sqlx::query_as(&format!(
                        "{SELECT_PROFIL} WHERE etablissement_id = $1 AND id = $2 AND actif"
                    ))
                    .bind(etab)
                    .bind(pid)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
                };
                let profil = row.ok_or_else(introuvable)?.profil_csv()?;
                (
                    vec![releve::csv::lire(&b.contenu, &profil).map_err(erreur_releve)?],
                    Some(pid),
                )
            }
            _ => return Err(invalide("format : camt ou csv")),
        };
        let champs = ChampsSensibles::depuis_env();
        let fichier_sha = sha256_hex(b.contenu.as_bytes());
        // Empreinte du contenu canonique, du compte porteur (HMAC) et masque : jamais l'IBAN.
        let mut prets: Vec<(ReleveLu, String, Option<String>, Option<String>)> = Vec::new();
        for r in lus {
            let empreinte = sha256_hex(r.contenu_canonique().as_bytes());
            let (emp, masque) = match &r.compte_iban {
                Some(iban) => (
                    Some(champs.empreinte(USAGE_EMPREINTE, iban)?),
                    Some(domain_eleve::masquer_iban(iban)),
                ),
                None => (None, None),
            };
            prets.push((r, empreinte, emp, masque));
        }

        // Une opération passée ne porte pas une date à venir : fichier faux, ou jour et mois inversés dans le profil CSV.
        let jour = crate::finances::aujourd_hui();
        if prets
            .iter()
            .any(|(r, ..)| r.lignes.iter().any(|l| l.date_operation > jour))
        {
            return Err(invalide("une opération du relevé porte une date à venir : vérifier le fichier et le format de date"));
        }
        // Le fichier est déposé **avant** la transaction : un stockage lent ne retient ni le verrou ni une connexion. Déposé pour
        // rien (relevé déjà connu, import refusé), il est retiré.
        let fichier_connu = {
            let mut tx = self.fin_tx(etab).await?;
            let r: Option<(String,)> = sqlx::query_as("SELECT fichier_cle FROM ent_fin_releve WHERE etablissement_id = $1 AND fichier_sha256 = $2 LIMIT 1")
                .bind(etab)
                .bind(&fichier_sha)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            r.map(|x| x.0)
        };
        let depose = match fichier_connu {
            Some(_) => None,
            None => {
                let cle = ent_object::ObjectStore::key_for(
                    etab,
                    "releves-bancaires",
                    Uuid::new_v4(),
                    "txt",
                );
                Some(self.objet_put(&cle, b.contenu.as_bytes()).await?)
            }
        };
        let r = self
            .enregistrer_releves(
                etab,
                actor,
                role,
                b.compte_confirme,
                &prets,
                &fichier_sha,
                fichier_connu,
                depose.as_ref(),
                profil_id,
            )
            .await;
        if let (Some(info), Ok((_, _, false)) | Err(_)) = (&depose, &r) {
            let _ = self.objet_supprimer(&info.key).await;
        }
        let (sorties, nouvelles, _) = r?;
        let mut releves = Vec::new();
        for (id, deja) in sorties {
            let mut d = self
                .releves_filtre(etab, Some(id))
                .await?
                .into_iter()
                .next()
                .ok_or_else(introuvable)?;
            d.deja_importe = deja;
            releves.push(d);
        }
        Ok(ImportReleveDto {
            releves,
            lignes_nouvelles: nouvelles,
        })
    }

    /// Le compte du relevé est-il connu : compte d'un créancier de l'établissement, ou compte d'un relevé déjà importé ?
    /// Sans créancier enregistré, il n'y a rien à comparer.
    async fn compte_releve_connu(
        conn: &mut PgConnection,
        etab: Uuid,
        empreinte: &str,
    ) -> Result<bool, EntDbError> {
        let (connu,): (bool,) = sqlx::query_as(
            "SELECT NOT EXISTS (SELECT 1 FROM ent_pay_creancier WHERE etablissement_id = $1)
                 OR EXISTS (SELECT 1 FROM ent_pay_creancier WHERE etablissement_id = $1 AND iban_empreinte = $2)
                 OR EXISTS (SELECT 1 FROM ent_fin_releve WHERE etablissement_id = $1 AND compte_empreinte = $2)",
        )
        .bind(etab)
        .bind(empreinte)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        Ok(connu)
    }

    /// Écritures d'un import, dans une transaction courte. Rend les relevés (et s'ils étaient déjà connus), le nombre de lignes
    /// nouvelles, et si le fichier déposé est utilisé.
    #[allow(clippy::too_many_arguments)]
    async fn enregistrer_releves(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        compte_confirme: bool,
        prets: &[(ReleveLu, String, Option<String>, Option<String>)],
        fichier_sha: &str,
        fichier_connu: Option<String>,
        depose: Option<&ent_object::ObjectInfo>,
        profil_id: Option<Uuid>,
    ) -> Result<(Vec<(Uuid, bool)>, i64, bool), EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('ent_fin_releve:' || $1::TEXT, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let mut sorties: Vec<(Uuid, bool)> = Vec::new();
        let mut cle_fichier = fichier_connu;
        let mut fichier_utilise = false;
        let mut nouvelles = 0i64;
        // Tous les comptes inconnus du fichier, masqués : la personne qui confirme voit ce qu'elle confirme.
        let mut inconnus: Vec<String> = Vec::new();
        for (r, empreinte, compte_emp, masque) in prets {
            let existant: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_fin_releve WHERE etablissement_id = $1 AND empreinte = $2",
            )
            .bind(etab)
            .bind(empreinte)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some((id,)) = existant {
                sorties.push((id, true));
                continue;
            }
            if let (Some(emp), Some(num)) = (compte_emp, &r.numero) {
                let (n,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_fin_releve WHERE etablissement_id = $1 AND compte_empreinte = $2 AND numero = $3 AND au = $4 AND format = $5",
                )
                .bind(etab)
                .bind(emp)
                .bind(num)
                .bind(r.au)
                .bind(r.format.code())
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if n > 0 {
                    return Err(conflit("un relevé de même numéro existe déjà avec un contenu différent : à arbitrer par la comptabilité"));
                }
            }
            if let Some(emp) = compte_emp {
                if !compte_confirme && !Self::compte_releve_connu(&mut tx, etab, emp).await? {
                    let compte = masque.as_deref().unwrap_or("numéro illisible");
                    if !inconnus.iter().any(|c| c == compte) {
                        inconnus.push(compte.to_string());
                    }
                    continue;
                }
            }
            if cle_fichier.is_none() {
                let info = depose.ok_or_else(|| conflit("import interrompu : recommencer"))?;
                crate::objets::enregistrer_objet(&mut *tx, etab, info, Some("text/plain")).await?;
                cle_fichier = Some(info.key.clone());
                fichier_utilise = true;
            }
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_fin_releve (id, etablissement_id, format, numero, compte_empreinte, compte_masque, du, au, nb_lignes,
                        total_credits_centimes, total_debits_centimes, solde_ouverture_centimes, solde_cloture_centimes, empreinte,
                        fichier_cle, fichier_sha256, profil_id, importe_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18)",
            )
            .bind(id)
            .bind(etab)
            .bind(r.format.code())
            .bind(&r.numero)
            .bind(compte_emp)
            .bind(masque)
            .bind(r.du)
            .bind(r.au)
            .bind(r.lignes.len() as i32)
            .bind(r.total_credits())
            .bind(r.total_debits())
            .bind(r.solde_ouverture_centimes)
            .bind(r.solde_cloture_centimes)
            .bind(empreinte)
            .bind(cle_fichier.as_deref())
            .bind(fichier_sha)
            .bind(if r.format == FormatReleve::Csv { profil_id } else { None })
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // Relevés qui se chevauchent (1-15 puis 1-31, 053 puis 054 du même jour) : une ligne déjà connue du même compte n'est
            // pas reprise une seconde fois (sinon un prélèvement serait exécuté deux fois et les frais comptabilisés deux fois).
            // Deux lignes identiques légitimes le même jour restent possibles : on compare des effectifs, pas des présences.
            let nouvelles_lignes =
                lignes_a_inserer(&mut tx, etab, compte_emp.as_deref(), id, &r.lignes).await?;
            for lot in nouvelles_lignes.chunks(5000) {
                sqlx::query(
                    "INSERT INTO ent_fin_releve_ligne (id, etablissement_id, releve_id, rang, date_operation, date_valeur, montant_centimes,
                            libelle, reference, end_to_end_id, contrepartie_nom, code_banque, retour, motif_retour)
                     SELECT * FROM UNNEST($1::uuid[], $2::uuid[], $3::uuid[], $4::int[], $5::date[], $6::date[], $7::bigint[], $8::text[],
                            $9::text[], $10::text[], $11::text[], $12::text[], $13::bool[], $14::text[])",
                )
                .bind(lot.iter().map(|_| Uuid::new_v4()).collect::<Vec<_>>())
                .bind(lot.iter().map(|_| etab).collect::<Vec<_>>())
                .bind(lot.iter().map(|_| id).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.rang).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.date_operation).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.date_valeur).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.montant_centimes).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.libelle.clone()).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.reference.clone()).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.end_to_end_id.clone()).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.contrepartie_nom.clone()).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.code_banque.clone()).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.retour).collect::<Vec<_>>())
                .bind(lot.iter().map(|l| l.motif_retour.clone()).collect::<Vec<_>>())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            nouvelles += nouvelles_lignes.len() as i64;
            publier(
                &mut tx,
                etab,
                EVT_RELEVE_IMPORTE,
                AggregateKind::Bank,
                id,
                None,
                json!({ "releve_id": id, "format": r.format.code() }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
            journaliser_tx(
                &mut tx,
                &Acte::new(
                    etab,
                    Some(actor),
                    role,
                    Chemin::Finances,
                    "releve.importer",
                    "releve",
                )
                .objet(id)
                .detail(&format!(
                    "{} {} lignes du {} au {}{}",
                    r.format.code(),
                    r.lignes.len(),
                    r.du,
                    r.au,
                    if compte_confirme {
                        " ; compte confirmé à la main"
                    } else {
                        ""
                    }
                )),
            )
            .await?;
            sorties.push((id, false));
        }
        if !inconnus.is_empty() {
            // Rien n'est importé : la transaction est abandonnée avec les autres relevés du fichier.
            return Err(EntDbError::ConflitDossierDetail(format!(
                "{COMPTE_RELEVE_INCONNU} ({}) : vérifier le fichier, puis confirmer le compte",
                inconnus.join(", ")
            )));
        }
        tx.commit().await.map_err(db)?;
        Ok((sorties, nouvelles, fichier_utilise))
    }

    async fn releves_filtre(
        &self,
        etab: Uuid,
        id: Option<Uuid>,
    ) -> Result<Vec<ReleveDto>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, String, Option<String>, Option<String>, NaiveDate, NaiveDate, i32, i64, i64, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT r.id, r.format, r.numero, r.compte_masque, r.du, r.au, r.nb_lignes, r.total_credits_centimes, r.total_debits_centimes,
                    r.importe_le,
                    (SELECT count(*) FROM ent_fin_rapprochement x
                       JOIN ent_fin_releve_ligne l ON l.etablissement_id = x.etablissement_id AND l.id = x.ligne_id
                      WHERE x.etablissement_id = r.etablissement_id AND l.releve_id = r.id AND x.annule_le IS NULL)::BIGINT
               FROM ent_fin_releve r
              WHERE r.etablissement_id = $1 AND ($2::UUID IS NULL OR r.id = $2)
              ORDER BY r.au DESC, r.importe_le DESC, r.id LIMIT 200",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| ReleveDto {
                id: r.0,
                format: r.1,
                numero: r.2,
                compte_masque: r.3,
                du: r.4,
                au: r.5,
                nb_lignes: r.6,
                total_credits_centimes: r.7,
                total_debits_centimes: r.8,
                importe_le: r.9,
                nb_rapprochees: r.10,
                nb_exceptions: i64::from(r.6) - r.10,
                deja_importe: false,
            })
            .collect())
    }

    pub async fn releves_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ReleveDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        self.releves_filtre(etab, None).await
    }

    /// Lignes d'un relevé ; `etat` : `exceptions`, `rapprochees` ou tout.
    pub async fn lignes_releve_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        releve: Uuid,
        etat: Option<&str>,
    ) -> Result<Vec<LigneReleveDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fin_releve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(releve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        let lignes: Vec<LigneRow> = sqlx::query_as(&format!(
            "SELECT {COLS_LIGNE} FROM ent_fin_releve_ligne l WHERE l.etablissement_id = $1 AND l.releve_id = $2 ORDER BY l.rang LIMIT 5000"
        ))
        .bind(etab)
        .bind(releve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let liens: Vec<RapprochementRow> = sqlx::query_as(&format!(
            "SELECT {COLS_RAPPROCHEMENT} FROM ent_fin_rapprochement WHERE etablissement_id = $1 AND annule_le IS NULL
                AND ligne_id IN (SELECT id FROM ent_fin_releve_ligne WHERE etablissement_id = $1 AND releve_id = $2)"
        ))
        .bind(etab)
        .bind(releve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut par_ligne: std::collections::HashMap<Uuid, RapprochementDto> =
            liens.into_iter().map(|r| (r.ligne_id, r.dto())).collect();
        Ok(lignes
            .into_iter()
            .map(|l| {
                let r = par_ligne.remove(&l.id);
                l.dto(r)
            })
            .filter(|d| match etat {
                Some("exceptions") => d.etat == "exception",
                Some("rapprochees") => d.etat == "rapprochee",
                _ => true,
            })
            .collect())
    }

    // ── Rapprochement (P5b) ──────────────────────────────────────────────────────────────────────────────────────

    async fn lignes_a_rapprocher(
        &self,
        etab: Uuid,
        releve: Option<Uuid>,
    ) -> Result<Vec<LigneRow>, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        sqlx::query_as(&format!(
            "SELECT {COLS_LIGNE} FROM ent_fin_releve_ligne l
              WHERE l.etablissement_id = $1 AND ($2::UUID IS NULL OR l.releve_id = $2)
                AND NOT EXISTS (SELECT 1 FROM ent_fin_rapprochement x WHERE x.etablissement_id = l.etablissement_id
                                 AND x.ligne_id = l.id AND x.annule_le IS NULL)
              ORDER BY l.date_operation, l.releve_id, l.rang LIMIT {LIGNES_PAR_PASSE}"
        ))
        .bind(etab)
        .bind(releve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    /// PAY-176 — rapproche **ce qui est certain**. Rejouable : une ligne déjà rapprochée n'est plus examinée.
    pub async fn rapprocher_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RapprocherBody,
    ) -> Result<RapprochementResultatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        // Un seul rapprochement à la fois par établissement (jusqu'à la fin de la passe).
        let mut garde = self.fin_tx(etab).await?;
        // Sans attendre : des demandes en file garderaient chacune une connexion pendant toute la passe.
        let (libre,): (bool,) = sqlx::query_as("SELECT pg_try_advisory_xact_lock(hashtextextended('ent_fin_rapprochement:' || $1::TEXT, 0))")
            .bind(etab)
            .fetch_one(&mut *garde)
            .await
            .map_err(db)?;
        if !libre {
            return Err(conflit(
                "un rapprochement est déjà en cours : attendre sa fin",
            ));
        }
        if let Some(r) = b.releve_id {
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_fin_releve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *garde)
            .await
            .map_err(db)?;
            if n == 0 {
                return Err(introuvable());
            }
        }
        let lignes = self.lignes_a_rapprocher(etab, b.releve_id).await?;
        let mut res = RapprochementResultatDto::default();
        // Frais déjà rapprochés dont l'écriture du 48 n'a pas pu être produite : nouvelle tentative.
        self.reprendre_ecritures_frais(etab, actor).await?;
        for l in lignes {
            res.examinees += 1;
            let ouvertes = {
                let mut tx = self.fin_tx(etab).await?;
                factures_ouvertes(&mut tx, etab).await?
            };
            let decision = {
                let mut tx = self.fin_tx(etab).await?;
                analyser(&mut tx, etab, &l, &ouvertes).await?
            };
            match self
                .appliquer_decision(etab, actor, role, &l, decision, &mut res)
                .await
            {
                Ok(()) => {}
                // Refus métier d'une ligne (pièce soldée entre-temps, état changé) : elle va à la file, les suivantes continuent.
                Err(
                    EntDbError::SaisieInvalide(_)
                    | EntDbError::ConflitDossier(_)
                    | EntDbError::ConflitDossierDetail(_)
                    | EntDbError::Domain(_),
                ) => res.exceptions += 1,
                Err(e) => return Err(e),
            }
        }
        garde.commit().await.map_err(db)?;
        let auto = res.prelevements_executes
            + res.prelevements_rejetes
            + res.virements_imputes
            + res.reglements_lies
            + res.frais_bancaires;
        let liees = res.examinees - res.exceptions;
        res.taux_auto_pct = if res.examinees == 0 {
            0
        } else {
            liees * 100 / res.examinees
        };
        let _ = auto;
        Ok(res)
    }

    /// Applique la décision prise pour une ligne ; chaque branche a sa propre transaction.
    async fn appliquer_decision(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        l: &LigneRow,
        decision: Decision,
        res: &mut RapprochementResultatDto,
    ) -> Result<(), EntDbError> {
        match decision {
            Decision::Exception { .. } => res.exceptions += 1,
            Decision::Prelevement {
                id,
                foyer_id,
                action,
            } => {
                match &action {
                    ActionPrelevement::Executer => {
                        self.executer_prelevement_for_actor(etab, id, role, actor)
                            .await?;
                    }
                    ActionPrelevement::Rejeter(motif) => {
                        self.rejeter_prelevement_for_actor(etab, id, role, motif, actor)
                            .await?;
                    }
                    ActionPrelevement::DejaExecute | ActionPrelevement::DejaRejete => {}
                }
                self.poser_rapprochement(
                    etab,
                    actor,
                    role,
                    l,
                    "prelevement",
                    Some(id),
                    Some(foyer_id),
                    "auto",
                    "e2e",
                    None,
                    None,
                )
                .await?;
                match action {
                    ActionPrelevement::Executer => res.prelevements_executes += 1,
                    ActionPrelevement::Rejeter(_) => res.prelevements_rejetes += 1,
                    ActionPrelevement::DejaExecute | ActionPrelevement::DejaRejete => {}
                }
            }
            Decision::Reglement {
                id,
                foyer_id,
                regle,
            } => {
                self.poser_rapprochement(
                    etab,
                    actor,
                    role,
                    l,
                    "reglement",
                    Some(id),
                    Some(foyer_id),
                    "auto",
                    regle,
                    None,
                    None,
                )
                .await?;
                res.reglements_lies += 1;
            }
            Decision::Virement {
                facture_id,
                foyer_id,
            } => {
                self.virement_vers_facture(
                    etab,
                    actor,
                    role,
                    l,
                    facture_id,
                    foyer_id,
                    "auto",
                    "reference_facture",
                )
                .await?;
                res.virements_imputes += 1;
            }
            Decision::Remise { id } => {
                self.poser_rapprochement(
                    etab,
                    actor,
                    role,
                    l,
                    "remise",
                    Some(id),
                    None,
                    "auto",
                    "total_remise",
                    None,
                    None,
                )
                .await?;
                res.reglements_lies += 1;
            }
            Decision::Frais => {
                self.rapprocher_frais(etab, actor, role, l, "auto").await?;
                res.frais_bancaires += 1;
            }
        }
        Ok(())
    }

    /// Pose le lien (ligne ↔ objet) avec son journal et son événement, dans une transaction.
    #[allow(clippy::too_many_arguments)]
    async fn poser_rapprochement(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        l: &LigneRow,
        objet_type: &str,
        objet_id: Option<Uuid>,
        foyer_id: Option<Uuid>,
        mode: &str,
        regle: &str,
        motif: Option<&str>,
        ecriture_id: Option<Uuid>,
    ) -> Result<RapprochementDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let dto = self
            .lier_tx(
                &mut tx,
                etab,
                actor,
                role,
                l,
                objet_type,
                objet_id,
                foyer_id,
                mode,
                regle,
                motif,
                ecriture_id,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    #[allow(clippy::too_many_arguments)]
    async fn lier_tx(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        l: &LigneRow,
        objet_type: &str,
        objet_id: Option<Uuid>,
        foyer_id: Option<Uuid>,
        mode: &str,
        regle: &str,
        motif: Option<&str>,
        ecriture_id: Option<Uuid>,
    ) -> Result<RapprochementDto, EntDbError> {
        let id = Uuid::new_v4();
        let r = sqlx::query_as::<_, RapprochementRow>(&format!(
            "INSERT INTO ent_fin_rapprochement (id, etablissement_id, ligne_id, objet_type, objet_id, foyer_id, mode, regle, ecriture_id, motif, par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) RETURNING {COLS_RAPPROCHEMENT}"
        ))
        .bind(id)
        .bind(etab)
        .bind(l.id)
        .bind(objet_type)
        .bind(objet_id)
        .bind(foyer_id)
        .bind(mode)
        .bind(regle)
        .bind(ecriture_id)
        .bind(motif)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await;
        let row = match r {
            Ok(r) => r,
            Err(e) if crate::finances::est_doublon(&e) => {
                return Err(conflit("cette ligne ou ce règlement est déjà rapproché"))
            }
            Err(e) => return Err(db(e)),
        };
        publier(
            tx,
            etab,
            EVT_RAPPROCHEMENT,
            AggregateKind::Bank,
            id,
            None,
            json!({ "rapprochement_id": id, "ligne_id": l.id, "objet_type": objet_type, "mode": mode }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let mut acte = Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            "rapprochement.lier",
            "rapprochement",
        )
        .objet(id)
        .montant(l.montant_centimes.abs())
        .detail(&format!(
            "{mode} ({regle}) : ligne de relevé ↔ {objet_type}"
        ));
        if let Some(f) = foyer_id {
            acte = acte.foyer(f);
        }
        if let Some(m) = motif {
            acte = acte.motif(m);
        }
        journaliser_tx(tx, &acte).await?;
        Ok(row.dto())
    }

    /// Crédit identifié sur une pièce : crée le règlement (virement) **désigné** sur cette pièce et adosse la ligne, en une
    /// seule transaction (jamais de règlement sans lien, jamais de lien sans règlement).
    #[allow(clippy::too_many_arguments)]
    async fn virement_vers_facture(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        l: &LigneRow,
        facture_id: Uuid,
        foyer_id: Uuid,
        mode: &str,
        regle: &str,
    ) -> Result<RapprochementDto, EntDbError> {
        if l.montant_centimes <= 0 {
            return Err(invalide("seul un crédit s'impute sur une pièce"));
        }
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, foyer_id).await?;
        let f = crate::finances::facture_row(&mut tx, etab, facture_id).await?;
        if f.foyer_id != foyer_id || f.statut != "emise" || f.type_piece != "facture" {
            return Err(conflit("cette pièce n'est plus ouverte"));
        }
        let part = f.reste().min(l.montant_centimes);
        if part <= 0 {
            return Err(conflit("cette pièce est déjà soldée"));
        }
        if mode == "auto" && part != l.montant_centimes {
            return Err(conflit(
                "le reste dû de la pièce a changé : à traiter à la main",
            ));
        }
        let recu_le = l.jour();
        let reference = l
            .reference
            .clone()
            .or_else(|| Some(format!("RELEVE-{}", l.rang)));
        let reglement = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_reglement (id, etablissement_id, foyer_id, montant_centimes, moyen, reference, recu_le, non_impute_centimes, created_by)
             VALUES ($1, $2, $3, $4, 'virement', $5, $6, $7, $8)",
        )
        .bind(reglement)
        .bind(etab)
        .bind(foyer_id)
        .bind(l.montant_centimes)
        .bind(reference.as_deref().map(|r| r.chars().take(80).collect::<String>()))
        .bind(recu_le)
        .bind(l.montant_centimes - part)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::finances_sepa::encaisser_tx(
            &mut tx,
            etab,
            facture_id,
            part,
            "virement",
            reference.as_deref(),
            recu_le,
            Some(reglement),
            Some(actor),
        )
        .await?;
        let regle_complete = if mode == "auto" {
            regle.to_string()
        } else {
            "manuel_facture".to_string()
        };
        let dto = self
            .lier_tx(
                &mut tx,
                etab,
                actor,
                role,
                l,
                "reglement",
                Some(reglement),
                Some(foyer_id),
                mode,
                &regle_complete,
                None,
                None,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Frais bancaires : lien + écriture du 48 par le port `comptabiliser` (jamais une famille).
    async fn rapprocher_frais(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        l: &LigneRow,
        mode: &str,
    ) -> Result<RapprochementDto, EntDbError> {
        if l.montant_centimes >= 0 {
            return Err(invalide("seul un débit est un frais bancaire"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let ecriture = self.ecriture_frais(&mut tx, etab, actor, l).await;
        let dto = self
            .lier_tx(
                &mut tx,
                etab,
                actor,
                role,
                l,
                "frais_bancaires",
                None,
                None,
                mode,
                if mode == "auto" { "frais" } else { "manuel" },
                None,
                ecriture,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Écriture en brouillard du fait `frais_bancaires` (idempotente par ligne) ; `None` si la comptabilité n'est pas prête.
    async fn ecriture_frais(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        l: &LigneRow,
    ) -> Option<Uuid> {
        let fait = FaitComptable {
            type_fait: "frais_bancaires".into(),
            fait_id: l.id,
            version: 1,
            date_fait: l.date_operation,
            date_piece: Some(l.date_operation),
            // Pièce obligatoire (R-CG13) : sans référence de la banque, le relevé lui-même (date et ligne) fait pièce.
            piece_ref: Some(
                match l
                    .reference
                    .as_deref()
                    .map(str::trim)
                    .filter(|r| !r.is_empty())
                {
                    Some(r) => r.chars().take(60).collect(),
                    None => format!(
                        "FRAIS-{}-{}",
                        l.date_operation.format("%Y%m%d"),
                        &l.id.simple().to_string()[..8]
                    ),
                },
            ),
            libelle: format!("Frais bancaires du {}", l.date_operation),
            journal_code: None,
            parallele: false,
            imputations: vec![ImputationFait {
                role: "montant".into(),
                montant_centimes: l.montant_centimes.abs(),
                compte_numero: None,
                tiers_id: None,
            }],
        };
        let mut sp = sqlx::Connection::begin(&mut *conn).await.ok()?;
        match self
            .cg_comptabiliser_conn(&mut sp, etab, actor, &fait, false, Utc::now())
            .await
        {
            Ok(e) => {
                sp.commit().await.ok()?;
                Some(e.id)
            }
            Err(_) => {
                let _ = sp.rollback().await;
                None
            }
        }
    }

    /// Nouvelle tentative pour les frais rapprochés sans écriture (comptabilité non prête au moment du rapprochement).
    async fn reprendre_ecritures_frais(&self, etab: Uuid, actor: Uuid) -> Result<(), EntDbError> {
        let sans: Vec<(Uuid, LigneRowFrais)> = {
            let mut tx = self.fin_tx(etab).await?;
            let rows: Vec<LigneRowFrais> = sqlx::query_as(
                "SELECT r.id AS rapprochement_id, l.id, l.date_operation, l.montant_centimes, l.reference
                   FROM ent_fin_rapprochement r JOIN ent_fin_releve_ligne l ON l.etablissement_id = r.etablissement_id AND l.id = r.ligne_id
                  WHERE r.etablissement_id = $1 AND r.objet_type = 'frais_bancaires' AND r.annule_le IS NULL AND r.ecriture_id IS NULL LIMIT 500",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            rows.into_iter().map(|r| (r.rapprochement_id, r)).collect()
        };
        for (rid, f) in sans {
            let l = LigneRow {
                id: f.id,
                releve_id: Uuid::nil(),
                rang: 0,
                date_operation: f.date_operation,
                date_valeur: None,
                montant_centimes: f.montant_centimes,
                libelle: String::new(),
                reference: f.reference,
                end_to_end_id: None,
                contrepartie_nom: None,
                code_banque: None,
                retour: false,
                motif_retour: None,
            };
            let mut tx = self.fin_tx(etab).await?;
            if let Some(e) = self.ecriture_frais(&mut tx, etab, actor, &l).await {
                sqlx::query("UPDATE ent_fin_rapprochement SET ecriture_id = $3 WHERE etablissement_id = $1 AND id = $2 AND ecriture_id IS NULL")
                    .bind(etab)
                    .bind(rid)
                    .bind(e)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(())
    }

    /// PAY-177 — la file d'exceptions : chaque ligne avec sa raison et ses suggestions (jamais appliquées seules).
    pub async fn exceptions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        releve: Option<Uuid>,
    ) -> Result<Vec<ExceptionDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let lignes = self.lignes_a_rapprocher(etab, releve).await?;
        let mut tx = self.fin_tx(etab).await?;
        let ouvertes = factures_ouvertes(&mut tx, etab).await?;
        let mut out = Vec::new();
        for l in lignes {
            if out.len() >= 500 {
                break;
            }
            match analyser(&mut tx, etab, &l, &ouvertes).await? {
                Decision::Exception {
                    raison,
                    explication,
                    suggestions,
                } => {
                    out.push(ExceptionDto {
                        ligne: l.dto(None),
                        raison: raison.into(),
                        explication,
                        suggestions,
                    });
                }
                // Une ligne certaine mais pas encore rapprochée : elle attend le prochain rapprochement.
                _ => out.push(ExceptionDto {
                    ligne: l.dto(None),
                    raison: "a_rapprocher".into(),
                    explication: "rapprochement certain : lancer le rapprochement".into(),
                    suggestions: vec![],
                }),
            }
        }
        Ok(out)
    }

    /// PAY-177 — affectation **humaine** d'une ligne de la file.
    pub async fn affecter_ligne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        b: &AffecterBody,
    ) -> Result<RapprochementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let l: LigneRow = {
            let mut tx = self.fin_tx(etab).await?;
            sqlx::query_as(&format!("SELECT {COLS_LIGNE} FROM ent_fin_releve_ligne l WHERE l.etablissement_id = $1 AND l.id = $2"))
                .bind(etab)
                .bind(ligne)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?
        };
        if let (true, Some(e2e)) = (
            matches!(b.cible.as_str(), "reglement" | "remise" | "facture"),
            &l.end_to_end_id,
        ) {
            // Cet argent entre (ou est entré) par le constat du lot : un règlement de plus le compterait deux fois. Seul un prélèvement
            // d'un lot annulé, que la banque aurait présenté quand même, s'affecte à la main.
            let mut tx = self.fin_tx(etab).await?;
            let (preleve,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_prelevement p LEFT JOIN ent_pay_lot t ON t.etablissement_id = p.etablissement_id AND t.id = p.lot_id
                                 WHERE p.etablissement_id = $1 AND p.end_to_end_id = $2 AND (p.statut <> 'annule' OR coalesce(t.statut <> 'annule', false)))",
            )
            .bind(etab)
            .bind(e2e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if preleve {
                return Err(conflit("cette ligne est un prélèvement de l'établissement : constater le lot (ou la R-transaction), jamais un nouveau règlement"));
            }
        }
        match b.cible.as_str() {
            "reglement" => {
                let rid = b.objet_id.ok_or(invalide("règlement à choisir"))?;
                let mut tx = self.fin_tx(etab).await?;
                let r: Option<(Uuid, i64)> = sqlx::query_as("SELECT foyer_id, montant_centimes FROM ent_fin_reglement WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(rid)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                let (foyer, montant) = r.ok_or_else(introuvable)?;
                verrou_foyer(&mut tx, etab, foyer).await?;
                let (annule,): (bool,) =
                    sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_fin_reglement_annulation WHERE etablissement_id = $1 AND reglement_id = $2)")
                        .bind(etab)
                        .bind(rid)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(db)?;
                if annule {
                    return Err(conflit(
                        "ce règlement est annulé : imputer la ligne sur la pièce",
                    ));
                }
                let (dans_remise,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_fin_remise_ligne rl JOIN ent_fin_rapprochement x
                        ON x.etablissement_id = rl.etablissement_id AND x.objet_type = 'remise' AND x.objet_id = rl.remise_id AND x.annule_le IS NULL
                      WHERE rl.etablissement_id = $1 AND rl.reglement_id = $2)",
                )
                .bind(etab)
                .bind(rid)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if dans_remise {
                    return Err(conflit(
                        "ce chèque est déjà crédité par son bordereau de remise",
                    ));
                }
                if l.montant_centimes <= 0 || montant != l.montant_centimes {
                    return Err(conflit(
                        "le montant du règlement diffère de celui de la ligne de relevé",
                    ));
                }
                let dto = self
                    .lier_tx(
                        &mut tx,
                        etab,
                        actor,
                        role,
                        &l,
                        "reglement",
                        Some(rid),
                        Some(foyer),
                        "manuel",
                        "manuel",
                        b.motif.as_deref(),
                        None,
                    )
                    .await?;
                tx.commit().await.map_err(db)?;
                Ok(dto)
            }
            "remise" => {
                let rid = b.objet_id.ok_or(invalide("bordereau à choisir"))?;
                let mut tx = self.fin_tx(etab).await?;
                let r: Option<(i64,)> = sqlx::query_as("SELECT total_centimes FROM ent_fin_remise WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(rid)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                let (total,) = r.ok_or_else(introuvable)?;
                if l.montant_centimes != total {
                    return Err(conflit(
                        "le total du bordereau diffère du montant de la ligne de relevé",
                    ));
                }
                let (pris,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_fin_remise_ligne rl JOIN ent_fin_rapprochement x
                        ON x.etablissement_id = rl.etablissement_id AND x.objet_type = 'reglement' AND x.objet_id = rl.reglement_id AND x.annule_le IS NULL
                      WHERE rl.etablissement_id = $1 AND rl.remise_id = $2)",
                )
                .bind(etab)
                .bind(rid)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if pris {
                    return Err(conflit(
                        "un chèque de ce bordereau est déjà adossé à une autre ligne",
                    ));
                }
                let dto = self
                    .lier_tx(
                        &mut tx,
                        etab,
                        actor,
                        role,
                        &l,
                        "remise",
                        Some(rid),
                        None,
                        "manuel",
                        "manuel",
                        b.motif.as_deref(),
                        None,
                    )
                    .await?;
                tx.commit().await.map_err(db)?;
                Ok(dto)
            }
            "facture" => {
                let fid = b.objet_id.ok_or(invalide("pièce à choisir"))?;
                let foyer = {
                    let mut tx = self.fin_tx(etab).await?;
                    crate::finances::facture_row(&mut tx, etab, fid)
                        .await?
                        .foyer_id
                };
                self.virement_vers_facture(
                    etab,
                    actor,
                    role,
                    &l,
                    fid,
                    foyer,
                    "manuel",
                    "manuel_facture",
                )
                .await
            }
            "frais_bancaires" => self.rapprocher_frais(etab, actor, role, &l, "manuel").await,
            "autre" => {
                let m = motif_valide(b.motif.as_deref().unwrap_or(""))?;
                self.poser_rapprochement(
                    etab,
                    actor,
                    role,
                    &l,
                    "autre",
                    None,
                    None,
                    "manuel",
                    "manuel",
                    Some(&m),
                    None,
                )
                .await
            }
            _ => Err(invalide(
                "cible : reglement, remise, facture, frais_bancaires ou autre",
            )),
        }
    }

    /// PAY-179 — défait un rapprochement (motif, trace). Ce qui a eu un effet comptable ou bancaire ne se défait pas ici.
    pub async fn annuler_rapprochement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<RapprochementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let r: RapprochementRow = sqlx::query_as(&format!(
            "SELECT {COLS_RAPPROCHEMENT} FROM ent_fin_rapprochement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if r.annule_le.is_some() {
            return Err(conflit("ce rapprochement est déjà annulé"));
        }
        if r.objet_type == "prelevement" {
            return Err(conflit(
                "un prélèvement exécuté ou rejeté ne se défait pas ici : R-transaction (lot P4)",
            ));
        }
        if r.objet_type == "frais_bancaires" && r.ecriture_id.is_some() {
            return Err(conflit(
                "l'écriture comptable des frais se contrepasse dans la comptabilité (R-CG9)",
            ));
        }
        if r.regle == "reference_facture" || r.regle == "manuel_facture" {
            return Err(conflit("le règlement créé par ce rapprochement s'annule par contre-passation du règlement (lot P1d)"));
        }
        let row: RapprochementRow = sqlx::query_as(&format!(
            "UPDATE ent_fin_rapprochement SET annule_le = now(), annule_par = $3, annule_motif = $4
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_RAPPROCHEMENT}"
        ))
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(&motif)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        publier(
            &mut tx,
            etab,
            EVT_RAPPROCHEMENT_ANNULE,
            AggregateKind::Bank,
            id,
            None,
            json!({ "rapprochement_id": id, "ligne_id": r.ligne_id, "objet_type": r.objet_type }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "rapprochement.annuler",
                "rapprochement",
            )
            .objet(id)
            .motif(&motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(row.dto())
    }

    /// PAY-178 — état d'un mois (`AAAA-MM`) : part rapprochée automatiquement, exceptions restantes.
    pub async fn etat_rapprochement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: Option<&str>,
    ) -> Result<EtatRapprochementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mois = match mois {
            Some(m) => m.to_string(),
            None => aujourd_hui().format("%Y-%m").to_string(),
        };
        let debut = NaiveDate::parse_from_str(&format!("{mois}-01"), "%Y-%m-%d")
            .map_err(|_| invalide("mois : AAAA-MM"))?;
        let fin = debut
            .checked_add_months(chrono::Months::new(1))
            .ok_or(invalide("mois : AAAA-MM"))?;
        let mut tx = self.fin_tx(etab).await?;
        let r: (i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*)::BIGINT,
                    count(*) FILTER (WHERE x.mode = 'auto')::BIGINT,
                    count(*) FILTER (WHERE x.mode = 'manuel')::BIGINT,
                    coalesce(sum(l.montant_centimes) FILTER (WHERE l.montant_centimes > 0), 0)::BIGINT,
                    coalesce(sum(-l.montant_centimes) FILTER (WHERE l.montant_centimes < 0), 0)::BIGINT,
                    coalesce(sum(abs(l.montant_centimes)) FILTER (WHERE x.id IS NULL), 0)::BIGINT
               FROM ent_fin_releve_ligne l
               LEFT JOIN ent_fin_rapprochement x ON x.etablissement_id = l.etablissement_id AND x.ligne_id = l.id AND x.annule_le IS NULL
              WHERE l.etablissement_id = $1 AND l.date_operation >= $2 AND l.date_operation < $3",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (ec, ed): (i64, i64) = sqlx::query_as(
            "SELECT coalesce(sum(l.montant_centimes) FILTER (WHERE l.montant_centimes > 0), 0)::BIGINT,
                    coalesce(sum(-l.montant_centimes) FILTER (WHERE l.montant_centimes < 0), 0)::BIGINT
               FROM ent_fin_releve_ligne l
              WHERE l.etablissement_id = $1 AND l.date_operation >= $2 AND l.date_operation < $3
                AND NOT EXISTS (SELECT 1 FROM ent_fin_rapprochement x WHERE x.etablissement_id = l.etablissement_id AND x.ligne_id = l.id AND x.annule_le IS NULL)",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let _ = r.5;
        let (lignes, auto, manuel) = (r.0, r.1, r.2);
        Ok(EtatRapprochementDto {
            mois,
            lignes,
            rapprochees_auto: auto,
            rapprochees_manuel: manuel,
            exceptions: lignes - auto - manuel,
            taux_auto_pct: if lignes == 0 { 0 } else { auto * 100 / lignes },
            credits_centimes: r.3,
            debits_centimes: r.4,
            exceptions_credits_centimes: ec,
            exceptions_debits_centimes: ed,
        })
    }
}

#[derive(sqlx::FromRow)]
struct LigneRowFrais {
    rapprochement_id: Uuid,
    id: Uuid,
    date_operation: NaiveDate,
    montant_centimes: i64,
    reference: Option<String>,
}
