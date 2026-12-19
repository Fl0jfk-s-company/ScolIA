//! Paiements, lot P7 : remboursements et crédits (`25_PAIEMENTS.md` §11 ; CF-69 ; migration 5510).
//!
//! | Commande / lecture                                   | Qui                    | Effet                                                          |
//! |------------------------------------------------------|------------------------|----------------------------------------------------------------|
//! | `proposer_remboursements`                            | comptabilité ou système | **propose** un remboursement pour chaque crédit constaté       |
//! | `proposer_credit_for_actor`                          | comptabilité           | crédit sans pièce source (bourse, voyage, caution, départ), justifié |
//! | `choisir_remboursement_for_actor`                    | le **payeur**          | virement (IBAN du mandat ou IBAN saisi), chèque ou imputation  |
//! | `demarrer_signature_remboursement_for_actor` / `signer_remboursement_for_actor` | le payeur | IBAN saisi **signé par passkey** |
//! | `preparer_lot_remboursements_for_actor` … `remettre_lot_remboursements_for_actor` | comptabilité | lot pain.001, **double validation** |
//!
//! Garanties : un crédit n'est jamais viré sans une proposition ; seul **le payeur du foyer** choisit, et **jamais un crédit n'est
//! imputé sur le compte d'un autre foyer** ; l'IBAN d'un autre foyer est refusé ; IBAN **chiffré** (masque seul rendu), contrôlé
//! modulo 97 ; IBAN saisi **signé** (preuve ajoutée une fois) ; rien n'est remboursé à un foyer qui doit encore (on impute) ;
//! le lot sortant réutilise **le même moteur de double validation** que le lot de paiement du socle 48 (CG7a : préparateur ≠
//! valideur ≠ second valideur, seuil, réauthentification, fichier pain.001 scellé et rejouable) ; un crédit sans réponse du payeur
//! reste visible comme **dormant**, jamais perdu. Date « du jour » : Paris. Droits : `facturation.gerer` pour proposer et préparer,
//! `paiements_fournisseurs.valider` puis `budget.voter` (seconde validation) pour valider et remettre. Limite assumée : la remise
//! du lot ne génère pas l'écriture de banque (lot P11) ni le rapprochement au relevé (lot P5b).

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::{Action, PublicKeyCredential};
use ent_types::comptabilite_achats::{AnnulerLotBody, FichierVirementDto, RemettreLotBody, ValiderLotBody};
use ent_types::paiements_recouvrement::{DefiSignatureDto, SignerBody};
use ent_types::paiements_remboursements::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::entite_id;
use crate::comptabilite_fournisseurs::parametres;
use crate::comptabilite_paiements::{controle_validateur, generer_pain001, jour_ouvre, LigneVirement, Pain001};
use crate::documents_signature::sha256_hex;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{aujourd_hui, comptes_payeurs, conflit, db, euros, introuvable, invalide, prochain_numero, verrou_foyer, FactureRow, SELECT_FACTURE};
use crate::finances_sepa::{encaisser_tx, solder_si_paye};
use crate::paiements_mandats::notifier;
use crate::paiements_recouvrement::{du_exigible, evt, libelle_foyer};
use crate::paiements_signature::{ecrire_preuve, haché};
use crate::service::{EntDbError, PgEnt};

const T_REMB: &str = "ent_fin_remboursement";
const T_LOT: &str = "ent_fin_lot_remboursement";
const T_MANDAT: &str = "ent_fac_sepa_mandat";
const T_EMETTEUR: &str = "ent_cg_virement_emetteur";
/// Même usage d'empreinte que les mandats : une empreinte identique = le même compte, sans le déchiffrer.
const USAGE_EMPREINTE: &str = "iban-empreinte:v1";
pub const TEXTE_VERSION: &str = "remboursement-iban-v1";
const OBJET: &str = "remboursement";
/// Jours sans réponse du payeur avant qu'un crédit soit signalé « dormant ».
const DORMANT_JOURS: i64 = 90;

pub const EVT_REMB_PROPOSE: &str = "paiements.remboursement_propose";
pub const EVT_REMB_ETAT: &str = "paiements.remboursement_etat";
pub const EVT_LOT_REMB: &str = "paiements.lot_remboursement";

// ── Règles pures ────────────────────────────────────────────────────────────────────────────────────────────────

pub fn motif_manuel_valide(m: &str) -> bool {
    matches!(m, "excedent_bourse" | "excedent_voyage" | "caution" | "depart")
}

/// Texte exact de l'autorisation de remboursement sur un IBAN saisi (IBAN masqué ; son empreinte entre dans le haché).
pub fn texte_remboursement(id: Uuid, montant: i64, iban_masque: &str, titulaire: &str) -> String {
    format!(
        "AUTORISATION DE REMBOURSEMENT ({TEXTE_VERSION})\nRéférence : {id}\nMontant à rembourser : {}\nCompte à créditer : {iban_masque}\n\
         Titulaire du compte : {titulaire}\nEn signant, je demande à l'établissement de me rembourser le montant ci-dessus sur ce compte, \
         et je certifie en être le titulaire ou y être autorisé(e).",
        euros(montant)
    )
}

fn intention() -> String {
    "En qualité de payeur, je certifie avoir lu la demande de remboursement affichée et je la signe.".to_string()
}

fn motif_texte(m: Option<&str>, obligatoire: bool) -> Result<Option<String>, EntDbError> {
    match m.map(str::trim).filter(|t| !t.is_empty()) {
        None if obligatoire => Err(invalide("un motif est obligatoire")),
        None => Ok(None),
        Some(t) if t.chars().count() > 300 => Err(invalide("motif trop long")),
        Some(t) => Ok(Some(t.to_string())),
    }
}

fn est_famille(role: &str) -> bool {
    matches!(ent_auth::Role::parse(role), Some(ent_auth::Role::Parent | ent_auth::Role::Eleve))
}

fn acte(etab: Uuid, actor: Option<Uuid>, role: &str, chemin: Chemin, action: &str, objet_type: &str, objet: Uuid, foyer: Option<Uuid>) -> Acte {
    let a = match actor {
        Some(u) => Acte::new(etab, Some(u), role, chemin, action, objet_type),
        None => Acte::systeme(etab, Chemin::Systeme, action, objet_type),
    };
    let a = a.objet(objet);
    match foyer {
        Some(f) => a.foyer(f),
        None => a,
    }
}

// ── Lecture ─────────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct LigneRemb {
    id: Uuid,
    foyer_id: Uuid,
    source: String,
    source_id: Option<Uuid>,
    motif_credit: String,
    justification: Option<String>,
    montant_centimes: i64,
    etat: String,
    mode: Option<String>,
    iban_origine: Option<String>,
    iban: Option<String>,
    bic: Option<String>,
    titulaire: Option<String>,
    iban_empreinte: Option<String>,
    end_to_end_id: Option<String>,
    preuve_id: Option<Uuid>,
    facture_cible_id: Option<Uuid>,
    lot_id: Option<Uuid>,
    reference_versement: Option<String>,
    propose_le: DateTime<Utc>,
    etat_le: DateTime<Utc>,
    dormant: bool,
}

fn cols_remb() -> String {
    format!(
        "id, foyer_id, source, source_id, motif_credit, justification, montant_centimes, etat, mode, iban_origine, iban, bic, titulaire, iban_empreinte,
         end_to_end_id, preuve_id, facture_cible_id, lot_id, reference_versement, propose_le, etat_le,
         (etat = 'propose' AND (motif_credit = 'depart' OR propose_le < now() - interval '{DORMANT_JOURS} days')) AS dormant"
    )
}

async fn remb_verrouille(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LigneRemb, EntDbError> {
    sqlx::query_as(&format!("SELECT {} FROM ent_fin_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE", cols_remb()))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn remb_dto(conn: &mut PgConnection, etab: Uuid, r: &LigneRemb, champs: &ChampsSensibles) -> Result<RemboursementDto, EntDbError> {
    let foyer = libelle_foyer(conn, etab, r.foyer_id).await?;
    let (iban_masque, titulaire) = match (&r.iban, &r.titulaire) {
        (Some(i), Some(t)) => (
            Some(domain_eleve::masquer_iban(&champs.ouvrir(T_REMB, "iban", r.id, i)?)),
            Some(champs.ouvrir(T_REMB, "titulaire", r.id, t)?),
        ),
        _ => (None, None),
    };
    let facture_cible_numero: Option<String> = match r.facture_cible_id {
        Some(f) => sqlx::query_scalar("SELECT numero FROM ent_fac_facture WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(f)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?,
        None => None,
    };
    let lot_numero: Option<String> = match r.lot_id {
        Some(l) => sqlx::query_scalar("SELECT numero FROM ent_fin_lot_remboursement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(l)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?,
        None => None,
    };
    Ok(RemboursementDto {
        id: r.id,
        foyer_id: r.foyer_id,
        foyer,
        source: r.source.clone(),
        motif_credit: r.motif_credit.clone(),
        justification: r.justification.clone(),
        montant_centimes: r.montant_centimes,
        etat: r.etat.clone(),
        mode: r.mode.clone(),
        iban_origine: r.iban_origine.clone(),
        iban_masque,
        titulaire,
        signature_attendue: r.etat == "propose" && r.iban_origine.as_deref() == Some("saisi") && r.iban.is_some() && r.preuve_id.is_none(),
        facture_cible_numero,
        lot_numero,
        reference_versement: r.reference_versement.clone(),
        dormant: r.dormant,
        propose_le: r.propose_le,
        etat_le: r.etat_le,
    })
}

/// Crédit encore disponible de la source (jamais négatif) : règlement non imputé, ou avoir émis non imputé.
async fn credit_source(conn: &mut PgConnection, etab: Uuid, source: &str, source_id: Uuid) -> Result<i64, EntDbError> {
    let v: Option<i64> = match source {
        "reglement" => sqlx::query_scalar("SELECT non_impute_centimes FROM ent_fin_reglement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(source_id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?,
        _ => sqlx::query_scalar(
            "SELECT (-f.total_centimes - coalesce((SELECT sum(x.montant_centimes) FROM ent_fin_lettrage x
                       WHERE x.etablissement_id = f.etablissement_id AND x.piece = 'avoir' AND x.piece_id = f.id), 0))::BIGINT
               FROM ent_fac_facture f WHERE f.etablissement_id = $1 AND f.id = $2 AND f.type_piece = 'avoir' AND f.statut = 'emise' FOR UPDATE",
        )
        .bind(etab)
        .bind(source_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?,
    };
    Ok(v.unwrap_or(0).max(0))
}

async fn payeurs_notifies(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, evenement: Uuid, kind: &str, titre: &str, corps: &str) -> Result<(), EntDbError> {
    for p in comptes_payeurs(conn, etab, foyer).await? {
        notifier(conn, etab, p, evenement, kind, titre, corps).await?;
    }
    Ok(())
}

async fn inserer_proposition(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    source: &str,
    source_id: Option<Uuid>,
    motif_credit: &str,
    justification: Option<&str>,
    montant: i64,
    actor: Option<Uuid>,
) -> Result<Uuid, EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fin_remboursement (id, etablissement_id, foyer_id, source, source_id, motif_credit, justification, montant_centimes, propose_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
    )
    .bind(id)
    .bind(etab)
    .bind(foyer)
    .bind(source)
    .bind(source_id)
    .bind(motif_credit)
    .bind(justification)
    .bind(montant)
    .bind(actor)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let e = evt(conn, etab, EVT_REMB_PROPOSE, id, foyer, actor, &[("motif", motif_credit.to_string())]).await?;
    payeurs_notifies(
        conn,
        etab,
        foyer,
        e,
        "paiements.remboursement_propose",
        "Un crédit est disponible sur votre compte",
        &format!("Vous avez un crédit de {} : choisissez dans votre espace « Factures » de vous le faire rembourser ou de l'imputer sur une prochaine facture.", euros(montant)),
    )
    .await?;
    Ok(id)
}

impl PgEnt {
    // ── Propositions ────────────────────────────────────────────────────────────────────────────────────────────

    /// Constate les crédits (règlements non imputés, avoirs non imputés) et **propose** un remboursement pour chacun, sauf pour un
    /// foyer qui doit encore (on impute). Idempotent : une source déjà proposée, acceptée, versée, imputée ou refusée est ignorée.
    pub async fn proposer_remboursements(&self, etab: Uuid, acteur: Option<(Uuid, &str)>, jour: NaiveDate) -> Result<BalayageRemboursementsDto, EntDbError> {
        let (actor, role) = (acteur.map(|a| a.0), acteur.map(|a| a.1).unwrap_or("systeme"));
        let sources: Vec<(String, Uuid, Uuid)> = {
            let mut tx = self.fin_tx(etab).await?;
            sqlx::query_as(
                "SELECT 'reglement', r.id, r.foyer_id FROM ent_fin_reglement r
                  WHERE r.etablissement_id = $1 AND r.non_impute_centimes > 0
                    AND NOT EXISTS (SELECT 1 FROM ent_fin_remboursement x WHERE x.etablissement_id = r.etablissement_id AND x.source = 'reglement'
                                       AND x.source_id = r.id AND x.etat IN ('propose', 'accepte', 'en_lot', 'verse', 'impute', 'refuse'))
                 UNION ALL
                 SELECT 'avoir', f.id, f.foyer_id FROM ent_fac_facture f
                  WHERE f.etablissement_id = $1 AND f.type_piece = 'avoir' AND f.statut = 'emise'
                    AND NOT EXISTS (SELECT 1 FROM ent_fin_remboursement x WHERE x.etablissement_id = f.etablissement_id AND x.source = 'avoir'
                                       AND x.source_id = f.id AND x.etat IN ('propose', 'accepte', 'en_lot', 'verse', 'impute', 'refuse'))",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let mut out = BalayageRemboursementsDto::default();
        for (source, source_id, foyer) in sources {
            let mut tx = self.fin_tx(etab).await?;
            verrou_foyer(&mut tx, etab, foyer).await?;
            let credit = credit_source(&mut tx, etab, &source, source_id).await?;
            if credit <= 0 || du_exigible(&mut tx, etab, foyer, jour).await? > 0 {
                continue;
            }
            let motif = if source == "reglement" { "trop_percu" } else { "avoir_non_impute" };
            let id = inserer_proposition(&mut tx, etab, foyer, &source, Some(source_id), motif, None, credit, actor).await?;
            journaliser_tx(&mut tx, &acte(etab, actor, role, Chemin::Finances, "remboursement.proposer", "remboursement", id, Some(foyer)).montant(credit).detail(motif)).await?;
            tx.commit().await.map_err(db)?;
            out.propositions += 1;
        }
        let mut tx = self.fin_tx(etab).await?;
        out.dormants = sqlx::query_scalar(&format!(
            "SELECT count(*) FROM ent_fin_remboursement WHERE etablissement_id = $1 AND etat = 'propose'
                AND (motif_credit = 'depart' OR propose_le < now() - interval '{DORMANT_JOURS} days')"
        ))
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Ok(out)
    }

    pub async fn proposer_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<BalayageRemboursementsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        self.proposer_remboursements(etab, Some((actor, role)), aujourd_hui()).await
    }

    /// Crédit sans pièce source (excédent de bourse ou de voyage, caution, départ) : **justifié**, jamais anonyme.
    pub async fn proposer_credit_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, b: &ProposerCreditBody) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        if !motif_manuel_valide(&b.motif_credit) {
            return Err(invalide("motif : excedent_bourse, excedent_voyage, caution ou depart"));
        }
        if !(1..=100_000_000).contains(&b.montant_centimes) {
            return Err(invalide("montant entre 0,01 € et 1 000 000 €"));
        }
        let justification = motif_texte(Some(&b.justification), true)?.unwrap_or_default();
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let (b_foyer,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_foyer WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab)
            .bind(b.foyer_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !b_foyer {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let id = inserer_proposition(&mut tx, etab, b.foyer_id, "manuel", None, &b.motif_credit, Some(&justification), b.montant_centimes, Some(actor)).await?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "remboursement.credit_manuel", "remboursement", id, Some(b.foyer_id)).montant(b.montant_centimes).motif(&justification)).await?;
        let r = remb_verrouille(&mut tx, etab, id).await?;
        let d = remb_dto(&mut tx, etab, &r, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Remboursements : la comptabilité voit l'établissement ; le payeur ne voit que ceux de **ses** foyers.
    pub async fn remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, foyer: Option<Uuid>, etat: Option<&str>) -> Result<Vec<RemboursementDto>, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let staff = self.fin_exiger(etab, actor, role, Action::FacturationLire).await.is_ok();
        if !staff && !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = if staff { Vec::new() } else { self.foyer_ids_payeur(etab, actor).await? };
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LigneRemb> = sqlx::query_as(&format!(
            "SELECT {} FROM ent_fin_remboursement WHERE etablissement_id = $1 AND ($2 OR foyer_id = ANY($3)) AND ($4::uuid IS NULL OR foyer_id = $4)
                AND ($5::text IS NULL OR etat = $5) ORDER BY propose_le DESC LIMIT 300",
            cols_remb()
        ))
        .bind(etab)
        .bind(staff)
        .bind(&foyers)
        .bind(foyer)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(l.len());
        for r in &l {
            out.push(remb_dto(&mut tx, etab, r, &champs).await?);
        }
        Ok(out)
    }

    // ── Choix du payeur ─────────────────────────────────────────────────────────────────────────────────────────

    /// Le payeur choisit : virement (IBAN du mandat actif, ou IBAN saisi à signer), chèque, ou imputation sur une pièce de son foyer.
    pub async fn choisir_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, b: &ChoisirRemboursementBody) -> Result<RemboursementDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let champs = ChampsSensibles::depuis_env();
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = remb_verrouille(&mut tx, etab, id).await?;
        if !foyers.contains(&r.foyer_id) {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if r.etat != "propose" {
            return Err(conflit("ce crédit a déjà fait l'objet d'un choix"));
        }
        // Le crédit doit exister encore (un règlement non imputé ou un avoir libre ne se dépense qu'une fois).
        if let Some(sid) = r.source_id {
            if credit_source(&mut tx, etab, &r.source, sid).await? < r.montant_centimes {
                return Err(conflit("ce crédit n'est plus disponible"));
            }
        }
        let jour = aujourd_hui();
        match b.mode.as_str() {
            "imputation" => {
                if r.source == "manuel" {
                    return Err(conflit("ce crédit ne peut être que remboursé : il n'est lié à aucune pièce du compte"));
                }
                let fid = b.facture_id.ok_or_else(|| invalide("choisissez la pièce sur laquelle imputer"))?;
                let f: FactureRow = sqlx::query_as(&format!("{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.id = $2"))
                    .bind(etab)
                    .bind(fid)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?
                    .ok_or_else(introuvable)?;
                // Jamais sur un autre foyer ni sur le compte d'un autre payeur.
                if f.foyer_id != r.foyer_id || f.type_piece != "facture" || f.statut != "emise" {
                    return Err(introuvable());
                }
                if f.reste() < r.montant_centimes {
                    return Err(conflit("la pièce choisie est inférieure au crédit : choisissez une pièce suffisante ou le virement"));
                }
                match r.source.as_str() {
                    "reglement" => {
                        encaisser_tx(&mut tx, etab, fid, r.montant_centimes, "autre", Some(&format!("credit:{id}")), jour, r.source_id, Some(actor)).await?;
                        sqlx::query("UPDATE ent_fin_reglement SET non_impute_centimes = non_impute_centimes - $3 WHERE etablissement_id = $1 AND id = $2")
                            .bind(etab)
                            .bind(r.source_id)
                            .bind(r.montant_centimes)
                            .execute(&mut *tx)
                            .await
                            .map_err(db)?;
                    }
                    _ => {
                        sqlx::query(
                            "INSERT INTO ent_fin_lettrage (id, etablissement_id, facture_id, piece, piece_id, montant_centimes) VALUES ($1,$2,$3,'avoir',$4,$5)",
                        )
                        .bind(Uuid::new_v4())
                        .bind(etab)
                        .bind(fid)
                        .bind(r.source_id)
                        .bind(r.montant_centimes)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                        solder_si_paye(&mut tx, etab, fid).await?;
                    }
                }
                sqlx::query("UPDATE ent_fin_remboursement SET etat = 'impute', mode = 'imputation', choisi_par = $3, choisi_le = now(), facture_cible_id = $4, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(actor)
                    .bind(fid)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            "cheque" | "virement" => {
                // Une famille qui doit encore n'est pas remboursée : le crédit s'impute d'abord.
                if du_exigible(&mut tx, etab, r.foyer_id, jour).await? > 0 {
                    return Err(conflit("un montant reste dû sur ce compte : imputez le crédit sur la pièce due"));
                }
                if b.mode == "cheque" {
                    sqlx::query("UPDATE ent_fin_remboursement SET etat = 'accepte', mode = 'cheque', choisi_par = $3, choisi_le = now(), etat_le = now() WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(id)
                        .bind(actor)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                } else {
                    self.choisir_virement(&mut tx, etab, actor, &r, b, &champs).await?;
                }
            }
            _ => return Err(invalide("mode : virement, cheque ou imputation")),
        }
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Famille, "remboursement.choisir", "remboursement", id, Some(r.foyer_id)).montant(r.montant_centimes).detail(&format!("mode {}", b.mode))).await?;
        evt(&mut tx, etab, EVT_REMB_ETAT, id, r.foyer_id, Some(actor), &[("mode", b.mode.clone())]).await?;
        let r2 = remb_verrouille(&mut tx, etab, id).await?;
        let d = remb_dto(&mut tx, etab, &r2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    async fn choisir_virement(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        r: &LigneRemb,
        b: &ChoisirRemboursementBody,
        champs: &ChampsSensibles,
    ) -> Result<(), EntDbError> {
        let origine = b.iban_origine.as_deref().unwrap_or("mandat");
        let (iban, bic, titulaire, empreinte, accepte) = match origine {
            "mandat" => {
                let m: Option<(Uuid, String, Option<String>, String, Option<String>)> = sqlx::query_as(
                    "SELECT id, iban, bic, titulaire, iban_empreinte FROM ent_fac_sepa_mandat
                      WHERE etablissement_id = $1 AND foyer_id = $2 AND payeur_user_id = $3 AND statut = 'actif'
                        AND public.ent_fin_mandat_utilisable(etablissement_id, id) ORDER BY signe_at DESC LIMIT 1",
                )
                .bind(etab)
                .bind(r.foyer_id)
                .bind(actor)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                let (mid, i, bi, t, e) = m.ok_or_else(|| conflit("aucun mandat actif à votre nom : saisissez un IBAN"))?;
                let e = e.ok_or_else(|| conflit("mandat sans empreinte : saisissez un IBAN"))?;
                (
                    champs.ouvrir(T_MANDAT, "iban", mid, &i)?,
                    bi.map(|x| champs.ouvrir(T_MANDAT, "bic", mid, &x)).transpose()?,
                    champs.ouvrir(T_MANDAT, "titulaire", mid, &t)?,
                    e,
                    true,
                )
            }
            "saisi" => {
                let iban = domain_eleve::normalize_iban(b.iban.as_deref().unwrap_or("")).map_err(|_| invalide("IBAN invalide"))?;
                let titulaire = b.titulaire.as_deref().map(str::trim).filter(|t| !t.is_empty() && t.chars().count() <= 140).ok_or_else(|| invalide("titulaire du compte invalide"))?.to_string();
                let bic = match b.bic.as_deref().map(|s| s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase()) {
                    None => None,
                    Some(s) if s.is_empty() => None,
                    Some(s) if (s.len() == 8 || s.len() == 11) && s.chars().all(|c| c.is_ascii_alphanumeric()) => Some(s),
                    Some(_) => return Err(invalide("BIC invalide")),
                };
                let e = champs.empreinte(USAGE_EMPREINTE, &iban)?;
                // Jamais l'IBAN d'un autre foyer (mandat, avenant ou remboursement).
                let (autre,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND iban_empreinte = $3 AND foyer_id <> $2
                                       AND statut IN ('actif', 'suspendu', 'en_attente_signature', 'en_attente_controle'))
                         OR EXISTS (SELECT 1 FROM ent_fin_mandat_version v JOIN ent_fac_sepa_mandat m ON m.etablissement_id = v.etablissement_id AND m.id = v.mandat_id
                                     WHERE v.etablissement_id = $1 AND v.iban_empreinte = $3 AND m.foyer_id <> $2)
                         OR EXISTS (SELECT 1 FROM ent_fin_remboursement x WHERE x.etablissement_id = $1 AND x.iban_empreinte = $3 AND x.foyer_id <> $2)",
                )
                .bind(etab)
                .bind(r.foyer_id)
                .bind(&e)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if autre {
                    return Err(conflit("cet IBAN est celui d'un autre foyer : il ne peut pas recevoir ce remboursement"));
                }
                (iban, bic, titulaire, e, false)
            }
            _ => return Err(invalide("iban_origine : mandat ou saisi")),
        };
        sqlx::query(
            "UPDATE ent_fin_remboursement SET mode = 'virement', iban_origine = $3, iban = $4, bic = $5, titulaire = $6, iban_empreinte = $7,
                    etat = CASE WHEN $8 THEN 'accepte' ELSE 'propose' END, choisi_par = $9, choisi_le = now(), etat_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(r.id)
        .bind(origine)
        .bind(champs.sceller(T_REMB, "iban", r.id, &iban)?)
        .bind(champs.sceller_opt(T_REMB, "bic", r.id, bic.as_deref())?)
        .bind(champs.sceller(T_REMB, "titulaire", r.id, &titulaire)?)
        .bind(&empreinte)
        .bind(accepte)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Le payeur renonce au remboursement : le crédit reste sur son compte (non reproposé).
    pub async fn refuser_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, motif: Option<&str>) -> Result<RemboursementDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif_texte(motif, false)?;
        let champs = ChampsSensibles::depuis_env();
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = remb_verrouille(&mut tx, etab, id).await?;
        if !foyers.contains(&r.foyer_id) {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if r.etat != "propose" {
            return Err(conflit("seule une proposition se refuse"));
        }
        sqlx::query("UPDATE ent_fin_remboursement SET etat = 'refuse', motif_etat = $3, choisi_par = $4, choisi_le = now(), etat_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Famille, "remboursement.refuser", "remboursement", id, Some(r.foyer_id)).montant(r.montant_centimes)).await?;
        evt(&mut tx, etab, EVT_REMB_ETAT, id, r.foyer_id, Some(actor), &[("etat", "refuse".to_string())]).await?;
        let r2 = remb_verrouille(&mut tx, etab, id).await?;
        let d = remb_dto(&mut tx, etab, &r2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// La comptabilité annule une proposition ou un remboursement accepté (hors lot) : le crédit pourra être reproposé.
    pub async fn annuler_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, motif: Option<&str>) -> Result<RemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let motif = motif_texte(motif, true)?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let r = remb_verrouille(&mut tx, etab, id).await?;
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if !matches!(r.etat.as_str(), "propose" | "accepte") {
            return Err(conflit("seule une proposition ou un remboursement accepté hors lot s'annule"));
        }
        sqlx::query("UPDATE ent_fin_remboursement SET etat = 'annule', motif_etat = $3, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "remboursement.annuler", "remboursement", id, Some(r.foyer_id)).montant(r.montant_centimes).motif(motif.as_deref().unwrap_or(""))).await?;
        evt(&mut tx, etab, EVT_REMB_ETAT, id, r.foyer_id, Some(actor), &[("etat", "annule".to_string())]).await?;
        let r2 = remb_verrouille(&mut tx, etab, id).await?;
        let d = remb_dto(&mut tx, etab, &r2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Signature de l'IBAN saisi ───────────────────────────────────────────────────────────────────────────────

    fn texte_remb(r: &LigneRemb, champs: &ChampsSensibles) -> Result<(String, String), EntDbError> {
        let (Some(i), Some(t), Some(e)) = (&r.iban, &r.titulaire, &r.iban_empreinte) else {
            return Err(conflit("aucun IBAN saisi à signer"));
        };
        let iban = champs.ouvrir(T_REMB, "iban", r.id, i)?;
        let titulaire = champs.ouvrir(T_REMB, "titulaire", r.id, t)?;
        let texte = texte_remboursement(r.id, r.montant_centimes, &domain_eleve::masquer_iban(&iban), &titulaire);
        let sha = haché(&texte, Some(e));
        Ok((texte, sha))
    }

    pub async fn demarrer_signature_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, id: Uuid) -> Result<DefiSignatureDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let (texte, sha) = {
            let mut tx = self.fin_tx(etab).await?;
            let r = remb_verrouille(&mut tx, etab, id).await?;
            if !self.foyer_ids_payeur(etab, actor).await?.contains(&r.foyer_id) {
                return Err(introuvable());
            }
            if r.etat != "propose" || r.iban_origine.as_deref() != Some("saisi") || r.preuve_id.is_some() {
                return Err(conflit("rien à signer sur ce remboursement"));
            }
            Self::texte_remb(&r, &champs)?
        };
        self.signature_demarrer(etab, actor, OBJET, id, TEXTE_VERSION, &texte, &sha, &intention()).await
    }

    pub async fn signer_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, b: &SignerBody, credential: &PublicKeyCredential) -> Result<RemboursementDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let v = self.signature_verifier(etab, actor, OBJET, id, b.defi_id, credential).await?;
        let mut tx = self.fin_tx(etab).await?;
        let r = remb_verrouille(&mut tx, etab, id).await?;
        if !self.foyer_ids_payeur(etab, actor).await?.contains(&r.foyer_id) {
            return Err(introuvable());
        }
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if r.etat != "propose" || r.iban_origine.as_deref() != Some("saisi") || r.preuve_id.is_some() {
            return Err(conflit("rien à signer sur ce remboursement"));
        }
        let (texte, sha) = Self::texte_remb(&r, &champs)?;
        if sha != v.texte_sha256 {
            return Err(conflit("la demande a changé depuis le défi : recommencez"));
        }
        let preuve = ecrire_preuve(&mut tx, etab, OBJET, id, actor, &texte, &v).await?;
        sqlx::query("UPDATE ent_fin_remboursement SET etat = 'accepte', preuve_id = $3, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(preuve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Famille, "remboursement.signer_iban", "remboursement", id, Some(r.foyer_id)).detail("IBAN saisi signé par passkey (non journalisé)")).await?;
        evt(&mut tx, etab, EVT_REMB_ETAT, id, r.foyer_id, Some(actor), &[("etat", "accepte".to_string())]).await?;
        let r2 = remb_verrouille(&mut tx, etab, id).await?;
        let d = remb_dto(&mut tx, etab, &r2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Chèque (cas rare) ───────────────────────────────────────────────────────────────────────────────────────

    /// Remise d'un chèque de remboursement : même niveau de validation qu'un lot (`paiements_fournisseurs.valider`).
    pub async fn remettre_cheque_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, reference: Option<&str>) -> Result<RemboursementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider]).await?;
        let reference = motif_texte(reference, false)?.map(|s| s.chars().take(80).collect::<String>());
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let r = remb_verrouille(&mut tx, etab, id).await?;
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if r.etat != "accepte" || r.mode.as_deref() != Some("cheque") {
            return Err(conflit("seul un remboursement par chèque accepté se remet"));
        }
        sqlx::query("UPDATE ent_fin_remboursement SET etat = 'verse', reference_versement = $3, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "remboursement.cheque", "remboursement", id, Some(r.foyer_id)).montant(r.montant_centimes)).await?;
        let e = evt(&mut tx, etab, EVT_REMB_ETAT, id, r.foyer_id, Some(actor), &[("etat", "verse".to_string())]).await?;
        payeurs_notifies(&mut tx, etab, r.foyer_id, e, "paiements.remboursement_verse", "Remboursement émis", &format!("Un chèque de {} a été émis à votre ordre.", euros(r.montant_centimes))).await?;
        let r2 = remb_verrouille(&mut tx, etab, id).await?;
        let d = remb_dto(&mut tx, etab, &r2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

// ── Lot sortant pain.001 (même moteur de double validation que le socle 48, CG7a) ────────────────────────────────

#[derive(sqlx::FromRow)]
struct LigneLot {
    id: Uuid,
    numero: String,
    etat: String,
    date_execution: NaiveDate,
    total_centimes: i64,
    nb_paiements: i32,
    double_validation: bool,
    prepare_par_user_id: Uuid,
    valide_1_par_user_id: Option<Uuid>,
    valide_2_par_user_id: Option<Uuid>,
    fichier_sha256: Option<String>,
    reference_remise: Option<String>,
    annule_motif: Option<String>,
}

const COLS_LOT: &str = "id, numero, etat, date_execution, total_centimes, nb_paiements, double_validation, prepare_par_user_id, valide_1_par_user_id,
 valide_2_par_user_id, fichier_sha256, reference_remise, annule_motif";

async fn lot_verrouille(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LigneLot, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_fin_lot_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn verrou_lots(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('lot_remboursement:' || $1::text, 0))")
        .bind(etab)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn lot_dto(conn: &mut PgConnection, etab: Uuid, l: LigneLot, champs: &ChampsSensibles) -> Result<LotRemboursementDto, EntDbError> {
    let lignes: Vec<LigneRemb> = sqlx::query_as(&format!(
        "SELECT {} FROM ent_fin_remboursement WHERE etablissement_id = $1 AND lot_id = $2 ORDER BY end_to_end_id",
        cols_remb()
    ))
    .bind(etab)
    .bind(l.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut remboursements = Vec::with_capacity(lignes.len());
    for r in &lignes {
        remboursements.push(remb_dto(conn, etab, r, champs).await?);
    }
    Ok(LotRemboursementDto {
        id: l.id,
        numero: l.numero,
        etat: l.etat,
        date_execution: l.date_execution,
        total_centimes: l.total_centimes,
        nb_paiements: l.nb_paiements,
        double_validation: l.double_validation,
        prepare_par_user_id: l.prepare_par_user_id,
        valide_1_par_user_id: l.valide_1_par_user_id,
        valide_2_par_user_id: l.valide_2_par_user_id,
        fichier_sha256: l.fichier_sha256,
        reference_remise: l.reference_remise,
        annule_motif: l.annule_motif,
        remboursements,
    })
}

impl PgEnt {
    pub async fn lots_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<Vec<LotRemboursementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LigneLot> = sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_fin_lot_remboursement WHERE etablissement_id = $1 ORDER BY prepare_le DESC LIMIT 100"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(l.len());
        for x in l {
            out.push(lot_dto(&mut tx, etab, x, &champs).await?);
        }
        Ok(out)
    }

    pub async fn lot_remboursement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l: LigneLot = sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_fin_lot_remboursement WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        lot_dto(&mut tx, etab, l, &champs).await
    }

    /// Prépare un lot de virements sortants avec des remboursements **acceptés par virement** (IBAN du payeur, signé s'il est saisi).
    pub async fn preparer_lot_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, b: &PreparerLotRemboursementBody) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        if b.remboursement_ids.is_empty() || b.remboursement_ids.len() > 1000 {
            return Err(invalide("un lot compte de 1 à 1000 remboursements"));
        }
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let aujourdhui = aujourd_hui();
        if b.date_execution < aujourdhui {
            return Err(invalide("date d'exécution passée"));
        }
        if jour_ouvre(b.date_execution) != b.date_execution {
            return Err(invalide("date d'exécution : un jour ouvré (ni samedi ni dimanche)"));
        }
        let emetteur: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND actif")
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let emetteur = emetteur.ok_or_else(|| conflit("compte émetteur non défini (comptabilité > paramétrage)"))?;
        let mut ids = b.remboursement_ids.clone();
        ids.sort();
        ids.dedup();
        if ids.len() != b.remboursement_ids.len() {
            return Err(invalide("un remboursement ne figure qu'une fois dans un lot"));
        }
        let mut lignes = Vec::with_capacity(ids.len());
        for id in &ids {
            let r = remb_verrouille(&mut tx, etab, *id).await?;
            if r.etat != "accepte" || r.mode.as_deref() != Some("virement") {
                return Err(conflit("un remboursement du lot n'est pas accepté par virement"));
            }
            lignes.push(r);
        }
        let total: i64 = lignes.iter().map(|r| r.montant_centimes).sum();
        let annee = aujourdhui.year();
        let n = prochain_numero(&mut tx, etab, &format!("lot_remboursement:{annee}")).await?;
        let numero = format!("LR-{annee}-{n:05}");
        let lot = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_lot_remboursement (id, etablissement_id, numero, etat, date_execution, total_centimes, nb_paiements, emetteur_id, prepare_par_user_id, prepare_le)
             VALUES ($1,$2,$3,'brouillon',$4,$5,$6,$7,$8, now())",
        )
        .bind(lot)
        .bind(etab)
        .bind(&numero)
        .bind(b.date_execution)
        .bind(total)
        .bind(lignes.len() as i32)
        .bind(emetteur)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, r) in lignes.iter().enumerate() {
            sqlx::query("UPDATE ent_fin_remboursement SET etat = 'en_lot', lot_id = $3, end_to_end_id = $4, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(r.id)
                .bind(lot)
                .bind(format!("{numero}-{:03}", i + 1))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.preparer", "lot_remboursement", lot, None).montant(total).detail(&format!("{} virements", lignes.len()))).await?;
        evt_lot(&mut tx, etab, lot, Some(actor), "prepare").await?;
        let l = lot_verrouille(&mut tx, etab, lot).await?;
        let d = lot_dto(&mut tx, etab, l, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn soumettre_lot_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.etat != "brouillon" {
            return Err(conflit("seul un lot en brouillon se soumet"));
        }
        // Même seuil que le lot de paiement du socle 48 : au-delà, une seconde validation.
        let entite = entite_id(&mut tx, etab).await?;
        let seuil = parametres(&mut tx, etab, entite).await?.seuil_lot_double_centimes;
        sqlx::query("UPDATE ent_fin_lot_remboursement SET etat = 'a_valider', soumis_le = now(), double_validation = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(l.total_centimes > seuil)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.soumettre", "lot_remboursement", id, None)).await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Valide le lot : `paiements_fournisseurs.valider`, puis `budget.voter` pour la seconde validation, après réauthentification ;
    /// **règle R-CG23 commune** (`controle_validateur`).
    pub async fn valider_lot_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, b: &ValiderLotBody) -> Result<LotRemboursementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider, Action::BudgetVoter]).await?;
        self.verifier_mot_de_passe_actuel(etab, actor, &b.mot_de_passe).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.etat != "a_valider" {
            return Err(conflit("seul un lot soumis se valide"));
        }
        let seconde = l.valide_1_par_user_id.is_some();
        let droit = if seconde { Action::BudgetVoter } else { Action::PaiementsFournisseursValider };
        if !self.a_action_etablissement(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        controle_validateur(actor, l.prepare_par_user_id, l.valide_1_par_user_id).map_err(conflit)?;
        // Rien n'a changé depuis la préparation : chaque remboursement est toujours au lot.
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_fin_remboursement WHERE etablissement_id = $1 AND lot_id = $2 AND etat = 'en_lot'")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n != i64::from(l.nb_paiements) {
            return Err(conflit("le lot a changé depuis sa préparation : l'annuler et le refaire"));
        }
        if !seconde {
            sqlx::query("UPDATE ent_fin_lot_remboursement SET valide_1_par_user_id = $3, valide_1_le = now(), etat = CASE WHEN $4 THEN 'valide' ELSE 'a_valider' END, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(!l.double_validation)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("UPDATE ent_fin_lot_remboursement SET valide_2_par_user_id = $3, valide_2_le = now(), etat = 'valide', maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.valider", "lot_remboursement", id, None)).await?;
        evt_lot(&mut tx, etab, id, Some(actor), "valide").await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Fichier pain.001.001.03 du lot validé : produit une fois, scellé, relu à l'identique.
    pub async fn fichier_lot_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<FichierVirementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider]).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        let (emetteur_id, fichier, sha): (Uuid, Option<String>, Option<String>) =
            sqlx::query_as("SELECT emetteur_id, fichier_chiffre, fichier_sha256 FROM ent_fin_lot_remboursement WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let nom = format!("virement-{}.xml", l.numero);
        if matches!(l.etat.as_str(), "genere" | "remis") {
            let contenu = champs.ouvrir(T_LOT, "fichier_chiffre", id, &fichier.ok_or_else(introuvable)?)?;
            journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.telecharger", "lot_remboursement", id, None)).await?;
            tx.commit().await.map_err(db)?;
            return Ok(FichierVirementDto { nom, sha256: sha.unwrap_or_default(), contenu });
        }
        if l.etat != "valide" {
            return Err(conflit("le fichier n'est produit que pour un lot validé"));
        }
        let (iban_s, bic_s, tit_s): (String, Option<String>, String) =
            sqlx::query_as("SELECT iban_chiffre, bic_chiffre, titulaire_chiffre FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(emetteur_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let debiteur_iban = champs.ouvrir(T_EMETTEUR, "iban_chiffre", emetteur_id, &iban_s)?;
        let debiteur_bic = bic_s.map(|s| champs.ouvrir(T_EMETTEUR, "bic_chiffre", emetteur_id, &s)).transpose()?;
        let debiteur_nom = champs.ouvrir(T_EMETTEUR, "titulaire_chiffre", emetteur_id, &tit_s)?;
        let rows: Vec<LigneRemb> = sqlx::query_as(&format!(
            "SELECT {} FROM ent_fin_remboursement WHERE etablissement_id = $1 AND lot_id = $2 ORDER BY end_to_end_id",
            cols_remb()
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut virements = Vec::with_capacity(rows.len());
        for r in &rows {
            let (Some(i), Some(t)) = (&r.iban, &r.titulaire) else {
                return Err(conflit("un remboursement du lot n'a pas d'IBAN"));
            };
            virements.push(LigneVirement {
                end_to_end_id: r.end_to_end_id.clone().unwrap_or_else(|| r.id.simple().to_string()),
                montant_centimes: r.montant_centimes,
                nom: champs.ouvrir(T_REMB, "titulaire", r.id, t)?,
                iban: champs.ouvrir(T_REMB, "iban", r.id, i)?,
                bic: r.bic.as_ref().map(|b| champs.ouvrir(T_REMB, "bic", r.id, b)).transpose()?,
                libelle: format!("Remboursement {}", l.numero),
            });
        }
        let cree: String = sqlx::query_scalar("SELECT to_char(now() AT TIME ZONE 'Europe/Paris', 'YYYY-MM-DD\"T\"HH24:MI:SS')").fetch_one(&mut *tx).await.map_err(db)?;
        let p = Pain001 { message_id: l.numero.clone(), cree_dt_tm: cree.clone(), initiateur: debiteur_nom.clone(), date_execution: l.date_execution, debiteur_nom, debiteur_iban, debiteur_bic, lignes: virements };
        let contenu = generer_pain001(&p);
        let sha = sha256_hex(contenu.as_bytes());
        let sceau = champs.sceller(T_LOT, "fichier_chiffre", id, &contenu)?;
        sqlx::query("UPDATE ent_fin_lot_remboursement SET etat = 'genere', message_id = $3, cree_dt_tm = $4, fichier_chiffre = $5, fichier_sha256 = $6, genere_le = now(), maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&l.numero)
            .bind(&cree)
            .bind(sceau)
            .bind(&sha)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.generer", "lot_remboursement", id, None)).await?;
        evt_lot(&mut tx, etab, id, Some(actor), "genere").await?;
        tx.commit().await.map_err(db)?;
        Ok(FichierVirementDto { nom, sha256: sha, contenu })
    }

    /// Remise à la banque : chaque remboursement passe à « versé » et le payeur en est informé.
    pub async fn remettre_lot_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, b: &RemettreLotBody) -> Result<LotRemboursementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider]).await?;
        let reference = motif_texte(b.reference.as_deref(), false)?.map(|s| s.chars().take(80).collect::<String>());
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.etat != "genere" {
            return Err(conflit("seul un lot dont le fichier est généré se remet"));
        }
        let rows: Vec<(Uuid, Uuid, i64)> = sqlx::query_as("SELECT id, foyer_id, montant_centimes FROM ent_fin_remboursement WHERE etablissement_id = $1 AND lot_id = $2 AND etat = 'en_lot' ORDER BY end_to_end_id")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        for (rid, foyer, montant) in rows {
            sqlx::query("UPDATE ent_fin_remboursement SET etat = 'verse', reference_versement = $3, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(rid)
                .bind(&reference)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "remboursement.verser", "remboursement", rid, Some(foyer)).montant(montant)).await?;
            let e = evt(&mut tx, etab, EVT_REMB_ETAT, rid, foyer, Some(actor), &[("etat", "verse".to_string())]).await?;
            payeurs_notifies(&mut tx, etab, foyer, e, "paiements.remboursement_verse", "Remboursement émis", &format!("Un virement de {} a été émis vers votre compte.", euros(montant))).await?;
        }
        sqlx::query("UPDATE ent_fin_lot_remboursement SET etat = 'remis', remis_le = now(), reference_remise = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.remettre", "lot_remboursement", id, None).montant(l.total_centimes)).await?;
        evt_lot(&mut tx, etab, id, Some(actor), "remis").await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule un lot non remis : ses remboursements redeviennent « acceptés ».
    pub async fn annuler_lot_remboursements_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, b: &AnnulerLotBody) -> Result<LotRemboursementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider]).await.or(self.fin_exiger(etab, actor, role, Action::FacturationGerer).await)?;
        let motif = motif_texte(b.motif.as_deref(), true)?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if !matches!(l.etat.as_str(), "brouillon" | "a_valider" | "valide" | "genere") {
            return Err(conflit("ce lot ne s'annule plus"));
        }
        sqlx::query("UPDATE ent_fin_remboursement SET etat = 'accepte', lot_id = NULL, end_to_end_id = NULL, etat_le = now() WHERE etablissement_id = $1 AND lot_id = $2 AND etat = 'en_lot'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_fin_lot_remboursement SET etat = 'annule', annule_motif = $3, annule_le = now(), maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "lot_remboursement.annuler", "lot_remboursement", id, None).motif(motif.as_deref().unwrap_or(""))).await?;
        evt_lot(&mut tx, etab, id, Some(actor), "annule").await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

async fn evt_lot(conn: &mut PgConnection, etab: Uuid, lot: Uuid, actor: Option<Uuid>, etat: &str) -> Result<(), EntDbError> {
    // Aucun foyer ni montant dans l'événement du lot : identifiant et état seulement.
    let p = serde_json::json!({ "objet_id": lot, "etat": etat });
    crate::finances::publier(conn, etab, EVT_LOT_REMB, ent_events::AggregateKind::Facture, lot, None, p, actor, crate::outbox::Causalite::default()).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motifs_de_credit_manuel() {
        for m in ["excedent_bourse", "excedent_voyage", "caution", "depart"] {
            assert!(motif_manuel_valide(m), "{m}");
        }
        assert!(!motif_manuel_valide("trop_percu") && !motif_manuel_valide("avoir_non_impute") && !motif_manuel_valide("cadeau"));
    }

    #[test]
    fn texte_de_remboursement_masque_l_iban_et_est_deterministe() {
        let t = texte_remboursement(Uuid::nil(), 12_050, "FR14 **** **** **** **** *M02 606", "L. Potter");
        assert_eq!(t, texte_remboursement(Uuid::nil(), 12_050, "FR14 **** **** **** **** *M02 606", "L. Potter"));
        assert!(t.contains("120,50 €") && t.contains("L. Potter") && !t.contains("2004 1010"));
        // L'empreinte HMAC de l'IBAN entre dans le haché : un autre compte, une autre signature.
        assert_ne!(haché(&t, Some("aaaa")), haché(&t, Some("bbbb")));
    }
}
