//! Socle 48 (comptabilité), lot CG7a : **lots de paiement** et fichier de virement SEPA (`§12`, migration 2972).
//!
//! Les factures au bon à payer, échues dans l'horizon, se regroupent en un lot (`paiements_fournisseurs.preparer`). Chaque ligne paie
//! sur l'IBAN **validé et hors carence** du fournisseur (jamais l'IBAN imprimé sur la facture, R-CG26). Le lot se soumet, puis une autre
//! personne que le préparateur le valide en se réauthentifiant (`paiements_fournisseurs.valider`, R-CG23) ; elle n'a proposé ni validé aucun
//! des IBAN du lot. Au-delà du seuil de lot, une troisième personne (`budget.voter`) le valide à son tour. Le fichier pain.001.001.03 est
//! produit une fois, scellé, avec un identifiant et une date de création figés : il se retélécharge à l'identique. À la remise à la banque,
//! chaque ligne devient un paiement et une écriture de règlement validée (débit du tiers, crédit de la banque), et la facture passe à « payée ».

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::{entite_id, geste, valider_une};
use crate::comptabilite_demandes::introuvable;
use crate::comptabilite_fournisseurs::{compteur, iban_payable, jour_paris_db, parametres};
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc, Weekday};
use domain_eleve::paie_rh::{iban_masque, iban_valide};
use ent_auth::Action;
use ent_types::comptabilite::{FaitComptable, ImputationFait};
use ent_types::comptabilite_achats::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

const T_LOT: &str = "ent_cg_lot_paiement";
const T_EMETTEUR: &str = "ent_cg_virement_emetteur";

fn coffre() -> ChampsSensibles {
    ChampsSensibles::depuis_env()
}

// ───────────────────────── Fichier pain.001.001.03 (fonctions pures) ─────────────────────────

/// Texte SEPA : lettres latines sans accent, chiffres et `/ - ? : ( ) . , ' + espace` ; le reste devient une espace.
pub(crate) fn texte_sepa(s: &str, max: usize) -> String {
    let mut out = String::new();
    for c in s.chars() {
        let m: &str = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => "a",
            'À' | 'Â' | 'Ä' | 'Á' | 'Ã' | 'Å' => "A",
            'ç' => "c",
            'Ç' => "C",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'É' | 'È' | 'Ê' | 'Ë' => "E",
            'î' | 'ï' | 'í' | 'ì' => "i",
            'Î' | 'Ï' | 'Í' | 'Ì' => "I",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
            'Ô' | 'Ö' | 'Ó' | 'Ò' | 'Õ' => "O",
            'ù' | 'û' | 'ü' | 'ú' => "u",
            'Ù' | 'Û' | 'Ü' | 'Ú' => "U",
            'ÿ' | 'ý' => "y",
            'ñ' => "n",
            'Ñ' => "N",
            'œ' => "oe",
            'Œ' => "OE",
            'æ' => "ae",
            'Æ' => "AE",
            '&' => "+",
            _ => "",
        };
        if !m.is_empty() {
            out.push_str(m);
        } else if c.is_ascii_alphanumeric() || "/-?:().,'+ ".contains(c) {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    let t = out.split_whitespace().collect::<Vec<_>>().join(" ");
    t.chars().take(max).collect()
}

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn montant_xml(centimes: i64) -> String {
    format!("{}.{:02}", centimes / 100, centimes % 100)
}

pub(crate) struct LigneVirement {
    pub end_to_end_id: String,
    pub montant_centimes: i64,
    pub nom: String,
    pub iban: String,
    pub bic: Option<String>,
    pub libelle: String,
}

pub(crate) struct Pain001 {
    pub message_id: String,
    pub cree_dt_tm: String,
    pub initiateur: String,
    pub date_execution: NaiveDate,
    pub debiteur_nom: String,
    pub debiteur_iban: String,
    pub debiteur_bic: Option<String>,
    pub lignes: Vec<LigneVirement>,
}

/// Génère le message de virement. Pure et déterministe : mêmes entrées, mêmes octets.
pub(crate) fn generer_pain001(p: &Pain001) -> String {
    let total: i64 = p.lignes.iter().map(|l| l.montant_centimes).sum();
    let n = p.lignes.len();
    let mut x = String::new();
    x.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    x.push_str("<Document xmlns=\"urn:iso:std:iso:20022:tech:xsd:pain.001.001.03\" xmlns:xsi=\"http://www.w3.org/2001/XMLSchema-instance\">\n<CstmrCdtTrfInitn>\n");
    x.push_str(&format!(
        "<GrpHdr><MsgId>{}</MsgId><CreDtTm>{}</CreDtTm><NbOfTxs>{n}</NbOfTxs><CtrlSum>{}</CtrlSum><InitgPty><Nm>{}</Nm></InitgPty></GrpHdr>\n",
        xml(&p.message_id),
        xml(&p.cree_dt_tm),
        montant_xml(total),
        xml(&texte_sepa(&p.initiateur, 70))
    ));
    x.push_str(&format!(
        "<PmtInf><PmtInfId>{}</PmtInfId><PmtMtd>TRF</PmtMtd><BtchBookg>true</BtchBookg><NbOfTxs>{n}</NbOfTxs><CtrlSum>{}</CtrlSum>\
<PmtTpInf><SvcLvl><Cd>SEPA</Cd></SvcLvl></PmtTpInf><ReqdExctnDt>{}</ReqdExctnDt><Dbtr><Nm>{}</Nm></Dbtr><DbtrAcct><Id><IBAN>{}</IBAN></Id></DbtrAcct>",
        xml(&p.message_id),
        montant_xml(total),
        p.date_execution.format("%Y-%m-%d"),
        xml(&texte_sepa(&p.debiteur_nom, 70)),
        xml(&p.debiteur_iban)
    ));
    match &p.debiteur_bic {
        Some(b) => x.push_str(&format!(
            "<DbtrAgt><FinInstnId><BIC>{}</BIC></FinInstnId></DbtrAgt>",
            xml(b)
        )),
        None => x.push_str(
            "<DbtrAgt><FinInstnId><Othr><Id>NOTPROVIDED</Id></Othr></FinInstnId></DbtrAgt>",
        ),
    }
    x.push_str("<ChrgBr>SLEV</ChrgBr>\n");
    for l in &p.lignes {
        x.push_str(&format!("<CdtTrfTxInf><PmtId><EndToEndId>{}</EndToEndId></PmtId><Amt><InstdAmt Ccy=\"EUR\">{}</InstdAmt></Amt>", xml(&l.end_to_end_id), montant_xml(l.montant_centimes)));
        if let Some(b) = &l.bic {
            x.push_str(&format!(
                "<CdtrAgt><FinInstnId><BIC>{}</BIC></FinInstnId></CdtrAgt>",
                xml(b)
            ));
        }
        x.push_str(&format!(
            "<Cdtr><Nm>{}</Nm></Cdtr><CdtrAcct><Id><IBAN>{}</IBAN></Id></CdtrAcct><RmtInf><Ustrd>{}</Ustrd></RmtInf></CdtTrfTxInf>\n",
            xml(&texte_sepa(&l.nom, 70)),
            xml(&l.iban),
            xml(&texte_sepa(&l.libelle, 140))
        ));
    }
    x.push_str("</PmtInf>\n</CstmrCdtTrfInitn>\n</Document>\n");
    x
}

/// Règle R-CG23, **commune à tous les lots de virements sortants** (fournisseurs ici, remboursements des familles du socle 25,
/// lot P7) : le préparateur ne valide pas son propre lot, et la seconde validation est celle d'une autre personne que la première.
pub(crate) fn controle_validateur(
    actor: Uuid,
    preparateur: Uuid,
    valide_1: Option<Uuid>,
) -> Result<(), &'static str> {
    if actor == preparateur {
        return Err("le préparateur ne valide pas son lot (R-CG23)");
    }
    if Some(actor) == valide_1 {
        return Err("la seconde validation est celle d'une autre personne (R-CG23)");
    }
    Ok(())
}

/// Préparateur et premier valideur ramenés au compte de l'acteur s'ils sont le même individu : un second compte ne vaut pas
/// une autre personne (R-CG23). À passer à `controle_validateur`.
pub(crate) async fn comptes_controles(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    preparateur: Uuid,
    valide_1: Option<Uuid>,
) -> Result<(Uuid, Option<Uuid>), EntDbError> {
    let preparateur = if crate::individu::meme_individu(conn, etab, preparateur, actor).await? {
        actor
    } else {
        preparateur
    };
    let valide_1 = if crate::individu::meme_individu_opt(conn, etab, valide_1, actor).await? {
        Some(actor)
    } else {
        valide_1
    };
    Ok((preparateur, valide_1))
}

/// Prochain jour ouvré (samedi et dimanche exclus ; les jours fériés TARGET ne sont pas connus) à partir de `d` inclus.
pub(crate) fn jour_ouvre(mut d: NaiveDate) -> NaiveDate {
    while matches!(d.weekday(), Weekday::Sat | Weekday::Sun) {
        d += Duration::days(1);
    }
    d
}

fn sha256_hex(s: &str) -> String {
    let mut h = Sha256::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

// ───────────────────────── Lecture ─────────────────────────

#[derive(sqlx::FromRow)]
struct LotBrut {
    id: Uuid,
    numero: String,
    etat: String,
    date_execution: NaiveDate,
    total_centimes: i64,
    nb_paiements: i32,
    double_validation: bool,
    emetteur_libelle: String,
    emetteur_iban_masque: String,
    prepare_par_user_id: Uuid,
    prepare_le: DateTime<Utc>,
    soumis_le: Option<DateTime<Utc>>,
    valide_1_par_user_id: Option<Uuid>,
    valide_1_le: Option<DateTime<Utc>>,
    valide_2_par_user_id: Option<Uuid>,
    valide_2_le: Option<DateTime<Utc>>,
    genere_le: Option<DateTime<Utc>>,
    fichier_sha256: Option<String>,
    message_id: Option<String>,
    remis_le: Option<DateTime<Utc>>,
    reference_remise: Option<String>,
    annule_motif: Option<String>,
}

const COLONNES_LOT: &str = "l.id, l.numero, l.etat, l.date_execution, l.total_centimes, l.nb_paiements, l.double_validation, e.libelle AS emetteur_libelle, \
e.iban_masque AS emetteur_iban_masque, l.prepare_par_user_id, l.prepare_le, l.soumis_le, l.valide_1_par_user_id, l.valide_1_le, l.valide_2_par_user_id, \
l.valide_2_le, l.genere_le, l.fichier_sha256, l.message_id, l.remis_le, l.reference_remise, l.annule_motif";

impl From<LotBrut> for LotPaiementDto {
    fn from(b: LotBrut) -> Self {
        LotPaiementDto {
            id: b.id,
            numero: b.numero,
            etat: b.etat,
            date_execution: b.date_execution,
            total_centimes: b.total_centimes,
            nb_paiements: b.nb_paiements,
            double_validation: b.double_validation,
            emetteur_libelle: b.emetteur_libelle,
            emetteur_iban_masque: b.emetteur_iban_masque,
            prepare_par_user_id: b.prepare_par_user_id,
            prepare_le: b.prepare_le,
            soumis_le: b.soumis_le,
            valide_1_par_user_id: b.valide_1_par_user_id,
            valide_1_le: b.valide_1_le,
            valide_2_par_user_id: b.valide_2_par_user_id,
            valide_2_le: b.valide_2_le,
            genere_le: b.genere_le,
            fichier_sha256: b.fichier_sha256,
            message_id: b.message_id,
            remis_le: b.remis_le,
            reference_remise: b.reference_remise,
            annule_motif: b.annule_motif,
        }
    }
}

async fn lot_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LotPaiementDto, EntDbError> {
    let b: Option<LotBrut> = sqlx::query_as(&format!(
        "SELECT {COLONNES_LOT} FROM ent_cg_lot_paiement l JOIN ent_cg_virement_emetteur e ON e.etablissement_id = l.etablissement_id AND e.id = l.emetteur_id \
          WHERE l.etablissement_id = $1 AND l.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(b.ok_or_else(introuvable)?.into())
}

#[derive(sqlx::FromRow)]
struct LigneBrute {
    rang: i32,
    facture_id: Uuid,
    facture_numero: String,
    fournisseur_id: Uuid,
    fournisseur_nom: String,
    montant_centimes: i64,
    iban_masque: String,
    end_to_end_id: String,
}

async fn detail(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LotDetailDto, EntDbError> {
    let lot = lot_dto(conn, etab, id).await?;
    let lignes: Vec<LigneBrute> = sqlx::query_as(
        "SELECT g.rang, g.facture_id, f.numero AS facture_numero, g.fournisseur_id, fo.raison_sociale AS fournisseur_nom, g.montant_centimes, \
                b.iban_masque, g.end_to_end_id \
           FROM ent_cg_lot_paiement_ligne g \
           JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = g.etablissement_id AND f.id = g.facture_id \
           JOIN ent_cg_fournisseur fo ON fo.etablissement_id = g.etablissement_id AND fo.id = g.fournisseur_id \
           JOIN ent_cg_fournisseur_banque b ON b.etablissement_id = g.etablissement_id AND b.id = g.banque_id \
          WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.rang",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let nb: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_cg_paiement WHERE etablissement_id = $1 AND lot_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(LotDetailDto {
        lot,
        lignes: lignes
            .into_iter()
            .map(|g| LigneLotDto {
                rang: g.rang,
                facture_id: g.facture_id,
                facture_numero: g.facture_numero,
                fournisseur_id: g.fournisseur_id,
                fournisseur_nom: g.fournisseur_nom,
                montant_centimes: g.montant_centimes,
                iban_masque: g.iban_masque,
                end_to_end_id: g.end_to_end_id,
            })
            .collect(),
        nb_paiements_comptabilises: nb as i32,
    })
}

#[derive(sqlx::FromRow)]
struct Candidate {
    id: Uuid,
    numero: String,
    fournisseur_id: Uuid,
    fournisseur_nom: String,
    date_echeance: NaiveDate,
    total_ttc_centimes: i64,
}

/// Factures au bon à payer, hors immobilisation, échues avant `limite`, qui ne sont dans aucun lot actif.
async fn candidates(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    limite: NaiveDate,
) -> Result<Vec<Candidate>, EntDbError> {
    sqlx::query_as(
        "SELECT f.id, f.numero, f.fournisseur_id, fo.raison_sociale AS fournisseur_nom, f.date_echeance, f.total_ttc_centimes \
           FROM ent_cg_facture_fournisseur f JOIN ent_cg_fournisseur fo ON fo.etablissement_id = f.etablissement_id AND fo.id = f.fournisseur_id \
          WHERE f.etablissement_id = $1 AND f.entite_id = $2 AND f.etat = 'bon_a_payer' AND f.nature = 'facture' AND f.ecriture_immo_id IS NULL \
            AND f.date_echeance <= $3 AND f.total_ttc_centimes > 0 \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_lot_paiement_ligne g JOIN ent_cg_lot_paiement lp ON lp.etablissement_id = g.etablissement_id AND lp.id = g.lot_id \
                             WHERE g.etablissement_id = f.etablissement_id AND g.facture_id = f.id AND lp.etat <> 'annule') \
          ORDER BY f.date_echeance, f.numero",
    )
    .bind(etab)
    .bind(entite)
    .bind(limite)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn motif(t: &Option<String>) -> Result<String, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Err(refus("motif obligatoire")),
        Some(s) if s.chars().count() > 300 => Err(refus("motif : 300 caractères au plus")),
        Some(s) => Ok(s.to_string()),
    }
}

async fn verrou_lots(conn: &mut PgConnection, entite: Uuid) -> Result<(), EntDbError> {
    sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('lot_paiement:' || $1::text, 0))")
        .bind(entite)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

async fn lot_verrouille(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
) -> Result<(String, Uuid, Option<Uuid>, bool), EntDbError> {
    let l: Option<(String, Uuid, Option<Uuid>, bool)> = sqlx::query_as(
        "SELECT etat, prepare_par_user_id, valide_1_par_user_id, double_validation FROM ent_cg_lot_paiement \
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

impl PgEnt {
    async fn paiement_a_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    // ── Compte émetteur ──

    /// Définit le compte bancaire qui émet les virements (`comptabilite.parametrer`) ; l'ancien est désactivé.
    pub async fn cg_definir_emetteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DefinirEmetteurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EmetteurVirementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::ComptabiliteParametrer])
            .await?;
        let iban = iban_valide(&b.iban).map_err(refus)?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 80 {
            return Err(refus("libellé : 1 à 80 caractères"));
        }
        let titulaire = b.titulaire.trim();
        if titulaire.is_empty() || titulaire.chars().count() > 70 {
            return Err(refus("titulaire : 1 à 70 caractères"));
        }
        let bic = b
            .bic
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_uppercase);
        if let Some(v) = &bic {
            if !(v.len() == 8 || v.len() == 11) || !v.chars().all(|c| c.is_ascii_alphanumeric()) {
                return Err(refus("BIC : 8 ou 11 caractères"));
            }
        }
        let id = Uuid::new_v4();
        let c = coffre();
        let iban_s = c
            .sceller(T_EMETTEUR, "iban_chiffre", id, &iban)
            .map_err(EntDbError::Domain)?;
        let bic_s = bic
            .as_deref()
            .map(|v| c.sceller(T_EMETTEUR, "bic_chiffre", id, v))
            .transpose()
            .map_err(EntDbError::Domain)?;
        let tit_s = c
            .sceller(T_EMETTEUR, "titulaire_chiffre", id, titulaire)
            .map_err(EntDbError::Domain)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let en_cours: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND entite_id = $2 AND etat IN ('brouillon', 'a_valider', 'valide', 'genere')",
        )
        .bind(etab)
        .bind(entite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours > 0 {
            return Err(conflit("des lots sont en cours : les terminer ou les annuler avant de changer le compte émetteur"));
        }
        sqlx::query("UPDATE ent_cg_virement_emetteur SET actif = false WHERE etablissement_id = $1 AND entite_id = $2 AND actif")
            .bind(etab)
            .bind(entite)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cg_virement_emetteur (id, etablissement_id, entite_id, libelle, iban_chiffre, bic_chiffre, titulaire_chiffre, iban_masque, actif, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, true, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(libelle)
        .bind(iban_s)
        .bind(bic_s)
        .bind(tit_s)
        .bind(iban_masque(&iban))
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "virement_emetteur_defini",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EmetteurVirementDto {
            id,
            libelle: libelle.into(),
            iban_masque: iban_masque(&iban),
            actif: true,
            cree_le: maintenant,
        })
    }

    /// Compte émetteur actif (masque seulement).
    pub async fn cg_emetteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Option<EmetteurVirementDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::ComptabiliteParametrer,
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l: Option<(Uuid, String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, libelle, iban_masque, cree_le FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND entite_id = $2 AND actif",
        )
        .bind(etab)
        .bind(entite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(
            l.map(|(id, libelle, iban_masque, cree_le)| EmetteurVirementDto {
                id,
                libelle,
                iban_masque,
                actif: true,
                cree_le,
            }),
        )
    }

    // ── Préparation ──

    /// Factures à payer dans l'horizon, avec la raison d'une exclusion (aucun IBAN validé hors carence).
    pub async fn cg_a_payer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        horizon: Option<i32>,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<FacturePayableDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let aujourdhui = jour_paris_db(&mut tx, maintenant).await?;
        let h = match horizon {
            Some(h) if (0..=120).contains(&h) => h,
            Some(_) => return Err(refus("horizon : 0 à 120 jours")),
            None => parametres(&mut tx, etab, entite).await?.horizon_lot_jours,
        };
        let cands =
            candidates(&mut tx, etab, entite, aujourdhui + Duration::days(h as i64)).await?;
        let jour = jour_ouvre(aujourdhui);
        let mut out = Vec::new();
        for c in cands {
            let ok = iban_payable(&mut tx, etab, c.fournisseur_id, jour)
                .await?
                .is_some();
            out.push(FacturePayableDto {
                facture_id: c.id,
                numero: c.numero,
                fournisseur_id: c.fournisseur_id,
                fournisseur_nom: c.fournisseur_nom,
                date_echeance: c.date_echeance,
                montant_centimes: c.total_ttc_centimes,
                payable: ok,
                exclusion: if ok {
                    None
                } else {
                    Some("aucun_iban_valide".into())
                },
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Prépare un lot en brouillon (`paiements_fournisseurs.preparer`).
    pub async fn cg_preparer_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerLotBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursPreparer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let aujourdhui = jour_paris_db(&mut tx, maintenant).await?;
        let date_exec = match b.date_execution {
            Some(d) => {
                if d < aujourdhui {
                    return Err(refus("date d'exécution passée"));
                }
                if jour_ouvre(d) != d {
                    return Err(refus(
                        "date d'exécution : un jour ouvré (ni samedi ni dimanche)",
                    ));
                }
                d
            }
            None => jour_ouvre(aujourdhui + Duration::days(1)),
        };
        let emetteur: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND entite_id = $2 AND actif")
            .bind(etab)
            .bind(entite)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let emetteur = emetteur
            .ok_or_else(|| conflit("compte émetteur non défini (comptabilité > paramétrage)"))?;
        let h = match b.horizon_jours {
            Some(h) if (0..=120).contains(&h) => h,
            Some(_) => return Err(refus("horizon : 0 à 120 jours")),
            None => parametres(&mut tx, etab, entite).await?.horizon_lot_jours,
        };
        let mut cands =
            candidates(&mut tx, etab, entite, date_exec + Duration::days(h as i64)).await?;
        if let Some(ids) = &b.facture_ids {
            for i in ids {
                if !cands.iter().any(|c| c.id == *i) {
                    return Err(conflit("une facture demandée n'est pas payable (bon à payer, échéance, déjà en lot)"));
                }
            }
            cands.retain(|c| ids.contains(&c.id));
        }
        let mut retenues = Vec::new();
        for c in cands {
            match iban_payable(&mut tx, etab, c.fournisseur_id, date_exec).await? {
                Some(ib) => retenues.push((c, ib)),
                None if b.facture_ids.is_some() => {
                    return Err(conflit(
                        "un fournisseur n'a aucun IBAN validé hors carence à cette date",
                    ))
                }
                None => {}
            }
        }
        if retenues.is_empty() {
            return Err(conflit("aucune facture payable pour ce lot"));
        }
        if retenues.len() > 1000 {
            return Err(refus("un lot compte 1000 paiements au plus"));
        }
        let total: i64 = retenues.iter().map(|(c, _)| c.total_ttc_centimes).sum();
        let annee = date_exec.year();
        let n = compteur(&mut tx, etab, entite, &format!("lot_paiement:{annee}")).await?;
        let numero = format!("LP-{annee}-{n:05}");
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_lot_paiement (id, etablissement_id, entite_id, numero, emetteur_id, etat, date_execution, total_centimes, nb_paiements, prepare_par_user_id, prepare_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, 'brouillon', $6, $7, $8, $9, $10, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&numero)
        .bind(emetteur)
        .bind(date_exec)
        .bind(total)
        .bind(retenues.len() as i32)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, (c, ib)) in retenues.iter().enumerate() {
            let rang = i as i32 + 1;
            sqlx::query(
                "INSERT INTO ent_cg_lot_paiement_ligne (id, etablissement_id, lot_id, rang, facture_id, fournisseur_id, montant_centimes, banque_id, iban_empreinte, end_to_end_id) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(rang)
            .bind(c.id)
            .bind(c.fournisseur_id)
            .bind(c.total_ttc_centimes)
            .bind(ib.banque_id)
            .bind(&ib.empreinte)
            .bind(format!("{numero}-{rang:03}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "lot_paiement_prepare",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn cg_lots_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreLots,
    ) -> Result<Vec<LotPaiementDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l: Vec<LotBrut> = sqlx::query_as(&format!(
            "SELECT {COLONNES_LOT} FROM ent_cg_lot_paiement l JOIN ent_cg_virement_emetteur e ON e.etablissement_id = l.etablissement_id AND e.id = l.emetteur_id \
              WHERE l.etablissement_id = $1 AND l.entite_id = $2 AND ($3::text IS NULL OR l.etat = $3) ORDER BY l.prepare_le DESC, l.numero DESC LIMIT 500"
        ))
        .bind(etab)
        .bind(entite)
        .bind(f.etat.as_deref())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    pub async fn cg_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LotDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Soumet le lot à validation : le seuil de lot décide s'il faut une seconde validation (direction).
    pub async fn cg_soumettre_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursPreparer])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let (etat, _, _, _) = lot_verrouille(&mut tx, etab, entite, id).await?;
        if etat != "brouillon" {
            return Err(conflit("seul un lot en brouillon se soumet"));
        }
        let total: i64 = sqlx::query_scalar("SELECT total_centimes FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let seuil = parametres(&mut tx, etab, entite)
            .await?
            .seuil_lot_double_centimes;
        sqlx::query("UPDATE ent_cg_lot_paiement SET etat = 'a_valider', soumis_le = $3, double_validation = $4, maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .bind(total > seuil && !crate::comptabilite_avis_revue::reglage(&mut tx, etab, entite).await?.structure_reduite)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "lot_paiement_soumis",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Valide le lot (`paiements_fournisseurs.valider`, puis `budget.voter` pour la seconde validation) après réauthentification.
    pub async fn cg_valider_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ValiderLotBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::PaiementsFournisseursValider, Action::BudgetVoter],
        )
        .await?;
        self.verifier_mot_de_passe_actuel(etab, actor, &b.mot_de_passe)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let (etat, preparateur, valide_1, double) =
            lot_verrouille(&mut tx, etab, entite, id).await?;
        if etat != "a_valider" {
            return Err(conflit("seul un lot soumis se valide"));
        }
        let seconde = valide_1.is_some();
        let droit = if seconde {
            Action::BudgetVoter
        } else {
            Action::PaiementsFournisseursValider
        };
        if !self.paiement_a_droit(etab, actor, role, droit).await? {
            return Err(EntDbError::Forbidden);
        }
        let (preparateur, valide_1) =
            comptes_controles(&mut tx, etab, actor, preparateur, valide_1).await?;
        controle_validateur(actor, preparateur, valide_1).map_err(conflit)?;
        // Rien n'a changé depuis la préparation : factures toujours au bon à payer, IBAN toujours ceux validés, et le validateur
        // n'a proposé ni décidé aucun de ces IBAN.
        let date_exec: NaiveDate = sqlx::query_scalar("SELECT date_execution FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let lignes: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT facture_id, fournisseur_id, banque_id, iban_empreinte FROM ent_cg_lot_paiement_ligne WHERE etablissement_id = $1 AND lot_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (facture, fournisseur, banque, empreinte) in &lignes {
            let etat_f: String = sqlx::query_scalar("SELECT etat FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(facture)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if etat_f != "bon_a_payer" {
                return Err(conflit(
                    "une facture du lot n'est plus au bon à payer : annuler le lot et le refaire",
                ));
            }
            let ib = iban_payable(&mut tx, etab, *fournisseur, date_exec).await?;
            match ib {
                Some(ib) if ib.banque_id == *banque && ib.empreinte == *empreinte => {
                    if crate::individu::meme_individu(&mut tx, etab, ib.propose_par, actor).await?
                        || crate::individu::meme_individu(&mut tx, etab, ib.decide_par, actor).await?
                    {
                        return Err(conflit("le validateur a proposé ou validé un IBAN du lot (R-CG23)"));
                    }
                }
                _ => return Err(conflit("l'IBAN d'un fournisseur a changé ou n'est plus payable : annuler le lot et le refaire")),
            }
        }
        if !seconde {
            let fin = !double;
            sqlx::query(
                "UPDATE ent_cg_lot_paiement SET valide_1_par_user_id = $3, valide_1_le = $4, etat = CASE WHEN $5 THEN 'valide' ELSE 'a_valider' END, maj_le = $4 \
                  WHERE etablissement_id = $1 AND id = $2",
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
            sqlx::query("UPDATE ent_cg_lot_paiement SET valide_2_par_user_id = $3, valide_2_le = $4, etat = 'valide', maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        geste(
            &mut tx,
            etab,
            actor,
            "lot_paiement_valide",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        self.cg_avis_validation_lot(&mut tx, etab, id, seconde)
            .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Fichier ──

    /// Fichier de virement du lot validé. Généré à la première demande (le lot passe à « généré »), puis relu à l'identique.
    pub async fn cg_fichier_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FichierVirementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let (etat, _, _, _) = lot_verrouille(&mut tx, etab, entite, id).await?;
        let (numero, date_exec, emetteur_id, message_id, fichier, sha): (String, NaiveDate, Uuid, Option<String>, Option<String>, Option<String>) = sqlx::query_as(
            "SELECT numero, date_execution, emetteur_id, message_id, fichier_chiffre, fichier_sha256 FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let nom = format!("virement-{numero}.xml");
        let c = coffre();
        if matches!(etat.as_str(), "genere" | "remis") {
            let contenu = c
                .ouvrir(
                    T_LOT,
                    "fichier_chiffre",
                    id,
                    &fichier.ok_or_else(introuvable)?,
                )
                .map_err(EntDbError::Domain)?;
            geste(
                &mut tx,
                etab,
                actor,
                "lot_paiement_telecharge",
                Some(id),
                None,
                maintenant,
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Ok(FichierVirementDto {
                nom,
                sha256: sha.unwrap_or_default(),
                contenu,
            });
        }
        if etat != "valide" {
            return Err(conflit("le fichier n'est produit que pour un lot validé"));
        }
        let _ = message_id;
        let (iban_s, bic_s, tit_s): (String, Option<String>, String) = sqlx::query_as(
            "SELECT iban_chiffre, bic_chiffre, titulaire_chiffre FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(emetteur_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let debiteur_iban = c
            .ouvrir(T_EMETTEUR, "iban_chiffre", emetteur_id, &iban_s)
            .map_err(EntDbError::Domain)?;
        let debiteur_bic = bic_s
            .map(|s| c.ouvrir(T_EMETTEUR, "bic_chiffre", emetteur_id, &s))
            .transpose()
            .map_err(EntDbError::Domain)?;
        let debiteur_nom = c
            .ouvrir(T_EMETTEUR, "titulaire_chiffre", emetteur_id, &tit_s)
            .map_err(EntDbError::Domain)?;
        let lignes: Vec<(Uuid, Uuid, i64, Uuid, String, String, String)> = sqlx::query_as(
            "SELECT g.facture_id, g.fournisseur_id, g.montant_centimes, g.banque_id, g.iban_empreinte, g.end_to_end_id, f.reference_fournisseur \
               FROM ent_cg_lot_paiement_ligne g JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = g.etablissement_id AND f.id = g.facture_id \
              WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut virements = Vec::new();
        for (_facture, fournisseur, montant, banque, empreinte, e2e, reference) in lignes {
            let ib = iban_payable(&mut tx, etab, fournisseur, date_exec).await?;
            let ib = match ib {
                Some(ib) if ib.banque_id == banque && ib.empreinte == empreinte => ib,
                _ => return Err(conflit("l'IBAN d'un fournisseur a changé ou n'est plus payable : annuler le lot et le refaire")),
            };
            virements.push(LigneVirement {
                end_to_end_id: e2e,
                montant_centimes: montant,
                nom: ib.titulaire,
                iban: ib.iban,
                bic: ib.bic,
                libelle: format!("Facture {reference}"),
            });
        }
        let cree: String = sqlx::query_scalar("SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'YYYY-MM-DD\"T\"HH24:MI:SS')").bind(maintenant).fetch_one(&mut *tx).await.map_err(db)?;
        let p = Pain001 {
            message_id: numero.clone(),
            cree_dt_tm: cree.clone(),
            initiateur: debiteur_nom.clone(),
            date_execution: date_exec,
            debiteur_nom,
            debiteur_iban,
            debiteur_bic,
            lignes: virements,
        };
        let contenu = generer_pain001(&p);
        let sha = sha256_hex(&contenu);
        let sceau = c
            .sceller(T_LOT, "fichier_chiffre", id, &contenu)
            .map_err(EntDbError::Domain)?;
        sqlx::query(
            "UPDATE ent_cg_lot_paiement SET etat = 'genere', message_id = $3, cree_dt_tm = $4, fichier_chiffre = $5, fichier_sha256 = $6, genere_par_user_id = $7, genere_le = $8, maj_le = $8 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&numero)
        .bind(&cree)
        .bind(sceau)
        .bind(&sha)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "lot_paiement_genere",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(FichierVirementDto {
            nom,
            sha256: sha,
            contenu,
        })
    }

    // ── Remise et annulation ──

    /// Constate la remise du fichier à la banque : un paiement et une écriture de règlement validée par ligne, factures « payées ».
    pub async fn cg_remettre_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemettreLotBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider])
            .await?;
        let reference = match b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(r) if r.chars().count() > 80 => {
                return Err(refus("référence de remise : 80 caractères au plus"))
            }
            Some(r) => Some(r.to_string()),
            None => None,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let (etat, _, _, _) = lot_verrouille(&mut tx, etab, entite, id).await?;
        if etat != "genere" {
            return Err(conflit("seul un lot dont le fichier est généré se remet"));
        }
        let numero: String = sqlx::query_scalar(
            "SELECT numero FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let lignes: Vec<(Uuid, Uuid, Uuid, i64, String)> = sqlx::query_as(
            "SELECT g.id, g.facture_id, g.fournisseur_id, g.montant_centimes, fo.raison_sociale FROM ent_cg_lot_paiement_ligne g \
               JOIN ent_cg_fournisseur fo ON fo.etablissement_id = g.etablissement_id AND fo.id = g.fournisseur_id \
              WHERE g.etablissement_id = $1 AND g.lot_id = $2 ORDER BY g.rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (ligne, facture, fournisseur, montant, nom) in lignes {
            let tiers: Uuid = sqlx::query_scalar(
                "SELECT tiers_id FROM ent_cg_fournisseur WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(fournisseur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let fait = FaitComptable {
                type_fait: "paiement_fournisseur".into(),
                fait_id: ligne,
                version: 1,
                date_fait: jour,
                date_piece: Some(jour),
                piece_ref: Some(numero.clone()),
                libelle: format!("Paiement {nom} {numero}")
                    .chars()
                    .take(200)
                    .collect(),
                journal_code: None,
                parallele: false,
                imputations: vec![ImputationFait {
                    role: "montant".into(),
                    montant_centimes: montant,
                    compte_numero: None,
                    tiers_id: Some(tiers),
                }],
            };
            let e = self
                .cg_comptabiliser_conn(&mut tx, etab, actor, &fait, false, maintenant)
                .await?;
            valider_une(&mut tx, etab, actor, e.id, maintenant).await?;
            sqlx::query(
                "INSERT INTO ent_cg_paiement (id, etablissement_id, lot_id, ligne_id, facture_id, fournisseur_id, montant_centimes, date_paiement, ecriture_id, cree_par_user_id, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(ligne)
            .bind(facture)
            .bind(fournisseur)
            .bind(montant)
            .bind(jour)
            .bind(e.id)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query("UPDATE ent_cg_facture_fournisseur SET etat = 'payee', maj_le = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'bon_a_payer'")
                .bind(etab)
                .bind(facture)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        sqlx::query("UPDATE ent_cg_lot_paiement SET etat = 'remis', remis_par_user_id = $3, remis_le = $4, reference_remise = $5, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(maintenant)
            .bind(reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "lot_paiement_remis",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        self.cg_avis_paiement_conn(&mut tx, etab, entite, id, maintenant)
            .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule un lot non remis (les factures redeviennent disponibles) : le préparateur avant validation, le validateur ensuite.
    pub async fn cg_annuler_lot_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AnnulerLotBody,
        maintenant: DateTime<Utc>,
    ) -> Result<LotDetailDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let motif = motif(&b.motif)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        verrou_lots(&mut tx, entite).await?;
        let (etat, _, _, _) = lot_verrouille(&mut tx, etab, entite, id).await?;
        let droit = if matches!(etat.as_str(), "brouillon" | "a_valider") {
            Action::PaiementsFournisseursPreparer
        } else {
            Action::PaiementsFournisseursValider
        };
        if !self.paiement_a_droit(etab, actor, role, droit).await?
            && !self
                .paiement_a_droit(etab, actor, role, Action::PaiementsFournisseursValider)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if !matches!(
            etat.as_str(),
            "brouillon" | "a_valider" | "valide" | "genere"
        ) {
            return Err(conflit("ce lot ne s'annule plus"));
        }
        sqlx::query("UPDATE ent_cg_lot_paiement SET etat = 'annule', annule_motif = $3, annule_par_user_id = $4, annule_le = $5, maj_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(actor)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "lot_paiement_annule",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texte_sepa_nettoie_les_accents_et_les_caracteres_interdits() {
        assert_eq!(
            texte_sepa("Société Générale & Fils – n°5 <test>", 70),
            "Societe Generale + Fils n 5 test"
        );
        assert_eq!(texte_sepa("   a   b   ", 10), "a b");
        assert_eq!(texte_sepa("abcdef", 3), "abc");
    }

    #[test]
    fn le_fichier_pain001_est_deterministe_et_coherent() {
        let p = Pain001 {
            message_id: "LP-2026-00001".into(),
            cree_dt_tm: "2026-12-08T10:00:00".into(),
            initiateur: "Ecole".into(),
            date_execution: NaiveDate::from_ymd_opt(2026, 12, 9).unwrap(),
            debiteur_nom: "Ecole".into(),
            debiteur_iban: "FR7630006000011234567890189".into(),
            debiteur_bic: None,
            lignes: vec![
                LigneVirement {
                    end_to_end_id: "LP-2026-00001-001".into(),
                    montant_centimes: 12345,
                    nom: "Papeterie".into(),
                    iban: "FR7630006000011234567890189".into(),
                    bic: Some("AGRIFRPP".into()),
                    libelle: "Facture A1".into(),
                },
                LigneVirement {
                    end_to_end_id: "LP-2026-00001-002".into(),
                    montant_centimes: 5,
                    nom: "X".into(),
                    iban: "FR7630006000011234567890189".into(),
                    bic: None,
                    libelle: "F2".into(),
                },
            ],
        };
        let a = generer_pain001(&p);
        assert_eq!(a, generer_pain001(&p));
        assert!(a.contains("<NbOfTxs>2</NbOfTxs><CtrlSum>123.50</CtrlSum>"));
        assert!(a.contains("<InstdAmt Ccy=\"EUR\">0.05</InstdAmt>"));
        assert!(a.contains("NOTPROVIDED"));
        assert_eq!(sha256_hex(&a).len(), 64);
    }

    #[test]
    fn le_jour_d_execution_est_un_jour_ouvre() {
        let samedi = NaiveDate::from_ymd_opt(2026, 12, 12).unwrap();
        assert_eq!(
            jour_ouvre(samedi),
            NaiveDate::from_ymd_opt(2026, 12, 14).unwrap()
        );
        let lundi = NaiveDate::from_ymd_opt(2026, 12, 14).unwrap();
        assert_eq!(jour_ouvre(lundi), lundi);
    }
}
