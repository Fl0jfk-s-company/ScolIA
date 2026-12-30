//! Paiements, lot P7b : **IBAN de remboursement saisi** par le payeur (signé par passkey) et **lot de virements sortants**
//! pain.001 à double validation (`25_PAIEMENTS.md` §11 ; CF-69 ; migrations 5518 et 6978). Complète P7 (`paiements_recouvrement.rs`).
//!
//! Garanties : seul **le payeur du foyer** déclare et signe un IBAN ; l'IBAN est contrôlé (modulo 97), **chiffré**, rendu
//! **masqué** ; l'IBAN d'un **autre foyer** est refusé (empreinte HMAC comparée aux mandats et aux IBAN déjà déclarés) ; un
//! virement ne part que vers un IBAN **signé** (déclencheur de base) ; un lot ne reprend que des remboursements **déjà validés**
//! (N3, seconde validation au-delà du seuil) par virement ; le lot réutilise **le même moteur de double validation** que le lot de
//! paiement du socle 48 (CG7a : préparateur ≠ premier valideur ≠ second valideur, seuil de lot, réauthentification par mot de
//! passe, `controle_validateur`) ; le fichier pain.001 est scellé et relu à l'identique. Limites assumées : la remise du lot ne
//! génère pas l'écriture de banque (lot P11) et ne rapproche pas le relevé (lot P5b).

use chrono::{Datelike, NaiveDate};
use ent_auth::{Action, PublicKeyCredential};
use ent_types::comptabilite_achats::{FichierVirementDto, RemettreLotBody, ValiderLotBody};
use ent_types::paiements_recouvrement::{DemanderRemboursementBody, RemboursementFamilleDto};
use ent_types::paiements_virements::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::comptabilite::entite_id;
use crate::comptabilite_fournisseurs::parametres;
use crate::comptabilite_paiements::{
    controle_validateur, generer_pain001, jour_ouvre, LigneVirement, Pain001,
};
use crate::documents_signature::sha256_hex;
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, conflit, db, introuvable, invalide, prochain_numero, verrou_foyer,
};
use crate::paiements_creancier::{evt, motif_valide};
use crate::paiements_mandats::{
    bic_valide, iban_valide, titulaire_valide, T_MANDAT, USAGE_EMPREINTE,
};
use crate::paiements_recouvrement::{
    charger_remb, demander_tx, est_famille, exiger_mandat_utilisable, figer_ou_verifier_mandat,
    EVT_REMBOURSEMENT,
};
use crate::paiements_signature::{ecrire_preuve, haché};
use crate::service::{EntDbError, PgEnt};

pub(crate) const T_IBAN: &str = "ent_pay_iban_saisi";
const T_LOT: &str = "ent_pay_lot_remboursement";
const T_EMETTEUR: &str = "ent_cg_virement_emetteur";
pub const TEXTE_VERSION: &str = "iban-remboursement-v1";
const OBJET: &str = "iban_remboursement";
pub const EVT_LOT_REMB: &str = "paiements.lot_remboursement";
pub const EVT_IBAN: &str = "paiements.iban_remboursement";

/// Texte exact présenté au payeur (IBAN masqué ; l'empreinte HMAC entre dans le haché signé).
pub fn texte_iban(id: Uuid, iban_masque: &str, titulaire: &str) -> String {
    format!(
        "AUTORISATION DE REMBOURSEMENT SUR UN COMPTE ({TEXTE_VERSION})\nRéférence : {id}\nCompte à créditer : {iban_masque}\n\
         Titulaire du compte : {titulaire}\nEn signant, je demande que mes remboursements éventuels soient versés sur ce compte, \
         et je certifie en être le titulaire ou y être autorisé(e)."
    )
}

fn intention() -> String {
    "En qualité de payeur, je certifie avoir lu l'autorisation affichée et je la signe.".to_string()
}

fn acte(
    etab: Uuid,
    actor: Uuid,
    role: &str,
    chemin: Chemin,
    action: &str,
    objet_type: &str,
    objet: Uuid,
) -> Acte {
    Acte::new(etab, Some(actor), role, chemin, action, objet_type).objet(objet)
}

#[derive(sqlx::FromRow)]
struct LigneIban {
    id: Uuid,
    foyer_id: Uuid,
    payeur_user_id: Uuid,
    iban_masque: String,
    titulaire: String,
    iban_empreinte: String,
    preuve_id: Option<Uuid>,
    signe_le: Option<chrono::DateTime<chrono::Utc>>,
    cree_le: chrono::DateTime<chrono::Utc>,
    revoque_le: Option<chrono::DateTime<chrono::Utc>>,
}

const COLS_IBAN: &str =
    "id, foyer_id, payeur_user_id, iban_masque, titulaire, iban_empreinte, preuve_id, signe_le, cree_le, revoque_le";

fn iban_dto(l: &LigneIban, champs: &ChampsSensibles) -> Result<IbanSaisiDto, EntDbError> {
    Ok(IbanSaisiDto {
        id: l.id,
        foyer_id: l.foyer_id,
        iban_masque: l.iban_masque.clone(),
        titulaire: champs.ouvrir(T_IBAN, "titulaire", l.id, &l.titulaire)?,
        signe: l.preuve_id.is_some(),
        signe_le: l.signe_le,
        cree_le: l.cree_le,
    })
}

async fn iban_verrouille(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneIban, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS_IBAN} FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// L'IBAN d'un autre foyer est refusé : mandats (toutes versions) et IBAN **signés** encore actifs. Un IBAN seulement déclaré
/// ne prouve rien : il ne prive pas le vrai titulaire de son compte. Relu à la signature, sous le même verrou.
async fn exiger_iban_libre(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    empreinte: &str,
) -> Result<(), EntDbError> {
    // Deux foyers qui présentent le même compte en même temps passent l'un après l'autre.
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('iban_saisi:' || $1::text || $2, 0))",
    )
    .bind(etab)
    .bind(empreinte)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let (autre,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND foyer_id <> $2 AND iban_empreinte = $3)
             OR EXISTS (SELECT 1 FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND foyer_id <> $2 AND iban_empreinte = $3
                           AND preuve_id IS NOT NULL AND revoque_le IS NULL)",
    )
    .bind(etab)
    .bind(foyer)
    .bind(empreinte)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if autre {
        return Err(conflit(
            "ce compte est déjà rattaché à un autre foyer : contactez la comptabilité",
        ));
    }
    Ok(())
}

/// Texte à signer et son haché : l'empreinte de l'IBAN entre dans le haché, jamais dans le texte.
fn texte_et_hache(l: &LigneIban, champs: &ChampsSensibles) -> Result<(String, String), EntDbError> {
    let titulaire = champs.ouvrir(T_IBAN, "titulaire", l.id, &l.titulaire)?;
    let texte = texte_iban(l.id, &l.iban_masque, &titulaire);
    let sha = haché(&texte, Some(&l.iban_empreinte));
    Ok((texte, sha))
}

impl PgEnt {
    // ── IBAN saisi ───────────────────────────────────────────────────────────────────────────────────────────────

    /// Le payeur déclare le compte sur lequel il veut être remboursé : contrôlé, chiffré, **à signer** avant tout usage.
    pub async fn declarer_iban_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DeclarerIbanBody,
    ) -> Result<IbanSaisiDto, EntDbError> {
        if !est_famille(role)
            || !self
                .foyer_ids_payeur(etab, actor)
                .await?
                .contains(&b.foyer_id)
        {
            return Err(EntDbError::Forbidden);
        }
        let iban = iban_valide(&b.iban)?;
        let bic = bic_valide(&b.bic)?;
        let titulaire = titulaire_valide(&b.titulaire)?;
        let champs = ChampsSensibles::depuis_env();
        let empreinte = champs.empreinte(USAGE_EMPREINTE, &iban)?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        exiger_iban_libre(&mut tx, etab, b.foyer_id, &empreinte).await?;
        let id = Uuid::new_v4();
        let masque = domain_eleve::masquer_iban(&iban);
        sqlx::query(
            "INSERT INTO ent_pay_iban_saisi (id, etablissement_id, foyer_id, payeur_user_id, iban, bic, titulaire, iban_empreinte, iban_masque)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(actor)
        .bind(champs.sceller(T_IBAN, "iban", id, &iban)?)
        .bind(champs.sceller_opt(T_IBAN, "bic", id, bic.as_deref())?)
        .bind(champs.sceller(T_IBAN, "titulaire", id, &titulaire)?)
        .bind(&empreinte)
        .bind(&masque)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Famille,
                "iban_remboursement.declarer",
                "iban_remboursement",
                id,
            )
            .foyer(b.foyer_id)
            .detail("IBAN déclaré (non journalisé)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_IBAN}_declare"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        let l = iban_verrouille(&mut tx, etab, id).await?;
        let d = iban_dto(&l, &champs)?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Les comptes déclarés par le payeur pour ses foyers (masqués).
    pub async fn ibans_famille_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<IbanSaisiDto>, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LigneIban> = sqlx::query_as(&format!(
            "SELECT {COLS_IBAN} FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND foyer_id = ANY($2) AND payeur_user_id = $3
                AND revoque_le IS NULL ORDER BY cree_le DESC LIMIT 50"
        ))
        .bind(etab)
        .bind(&foyers)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        l.iter().map(|x| iban_dto(x, &champs)).collect()
    }

    pub async fn demarrer_signature_iban_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
    ) -> Result<DefiSignatureDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let (texte, sha) = {
            let mut tx = self.fin_tx(etab).await?;
            let l = iban_verrouille(&mut tx, etab, id).await?;
            if l.payeur_user_id != actor
                || !self
                    .foyer_ids_payeur(etab, actor)
                    .await?
                    .contains(&l.foyer_id)
            {
                return Err(introuvable());
            }
            if l.preuve_id.is_some() || l.revoque_le.is_some() {
                return Err(conflit("ce compte est déjà signé ou retiré"));
            }
            texte_et_hache(&l, &champs)?
        };
        self.signature_demarrer(
            etab,
            actor,
            OBJET,
            id,
            TEXTE_VERSION,
            &texte,
            &sha,
            &intention(),
        )
        .await
    }

    pub async fn signer_iban_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &SignerBody,
        credential: &PublicKeyCredential,
    ) -> Result<IbanSaisiDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let v = self
            .signature_verifier(etab, actor, OBJET, id, b.defi_id, credential)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l = iban_verrouille(&mut tx, etab, id).await?;
        if l.payeur_user_id != actor
            || !self
                .foyer_ids_payeur(etab, actor)
                .await?
                .contains(&l.foyer_id)
        {
            return Err(introuvable());
        }
        if l.preuve_id.is_some() || l.revoque_le.is_some() {
            return Err(conflit("ce compte est déjà signé ou retiré"));
        }
        exiger_iban_libre(&mut tx, etab, l.foyer_id, &l.iban_empreinte).await?;
        let (texte, sha) = texte_et_hache(&l, &champs)?;
        if sha != v.texte_sha256 {
            return Err(conflit("le compte a changé depuis le défi : recommencez"));
        }
        let preuve = ecrire_preuve(&mut tx, etab, OBJET, id, actor, &texte, &v).await?;
        sqlx::query("UPDATE ent_pay_iban_saisi SET preuve_id = $3, signe_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(preuve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Famille,
                "iban_remboursement.signer",
                "iban_remboursement",
                id,
            )
            .foyer(l.foyer_id)
            .detail("IBAN signé par passkey (non journalisé)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_IBAN}_signe"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        let l2 = iban_verrouille(&mut tx, etab, id).await?;
        let d = iban_dto(&l2, &champs)?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Le payeur retire un compte qu'il a déclaré : définitif, plus aucun virement n'y part, même déjà
    /// demandé ou validé (sauf fichier bancaire déjà produit).
    pub async fn retirer_iban_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = self.fin_tx(etab).await?;
        let l = iban_verrouille(&mut tx, etab, id).await?;
        // Un ancien payeur retire encore son propre compte.
        if l.payeur_user_id != actor {
            return Err(introuvable());
        }
        if l.revoque_le.is_some() {
            return Ok(());
        }
        sqlx::query("UPDATE ent_pay_iban_saisi SET revoque_le = now(), revoque_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Famille,
                "iban_remboursement.retirer",
                "iban_remboursement",
                id,
            )
            .foyer(l.foyer_id)
            .detail("IBAN retiré (non journalisé)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            &format!("{EVT_IBAN}_retire"),
            id,
            Some(actor),
            &[],
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Demande de virement du payeur sur un IBAN **signé** de son foyer (la validation reste celle de P7 : N3, seconde au-delà du seuil).
    pub async fn demander_remboursement_iban_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        credit: Uuid,
        b: &DemanderRemboursementIbanBody,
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
        exiger_payeur_actuel(&mut tx, etab, actor, foyer).await?;
        let corps = DemanderRemboursementBody {
            mode: "virement".into(),
            montant_centimes: b.montant_centimes,
        };
        let id = demander_tx(
            &mut tx,
            etab,
            actor,
            role,
            credit,
            foyer,
            true,
            &corps,
            Some(b.iban_saisi_id),
        )
        .await?;
        let r = charger_remb(&mut tx, etab, id).await?;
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
}

// ── Lot de virements sortants ───────────────────────────────────────────────────────────────────────────────────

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

async fn lot_verrouille(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneLot, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_pay_lot_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn verrou_lots(conn: &mut PgConnection, etab: Uuid) -> Result<(), EntDbError> {
    sqlx::query(
        "SELECT pg_advisory_xact_lock(hashtextextended('lot_remboursement:' || $1::text, 0))",
    )
    .bind(etab)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

async fn lot_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneLot,
) -> Result<LotRemboursementDto, EntDbError> {
    let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND lot_id = $2 ORDER BY end_to_end_id")
        .bind(etab)
        .bind(l.id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let mut remboursements = Vec::with_capacity(ids.len());
    for (rid,) in ids {
        remboursements.push(charger_remb(conn, etab, rid).await?);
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

async fn evt_lot(
    conn: &mut PgConnection,
    etab: Uuid,
    lot: Uuid,
    actor: Option<Uuid>,
    etat: &str,
) -> Result<(), EntDbError> {
    // Aucun foyer ni montant dans l'événement du lot : identifiant et état seulement.
    evt(
        conn,
        etab,
        EVT_LOT_REMB,
        lot,
        actor,
        &[("etat", etat.to_string())],
    )
    .await?;
    Ok(())
}

/// Un IBAN saisi ne part que s'il a été signé par un payeur **actuel** du foyer : l'IBAN d'une personne qui n'est plus payeuse
/// est refusé (demander un nouvel IBAN ou mandat au payeur actuel). Sans effet pour un chèque ou un mandat.
pub(crate) async fn exiger_payeur_iban_actuel(
    conn: &mut PgConnection,
    etab: Uuid,
    remboursement: Uuid,
) -> Result<(), EntDbError> {
    let r: Option<(Uuid, Uuid, bool)> = sqlx::query_as(
        "SELECT s.payeur_user_id, s.foyer_id, s.revoque_le IS NOT NULL FROM ent_pay_remboursement r
           JOIN ent_pay_iban_saisi s ON s.etablissement_id = r.etablissement_id AND s.id = r.iban_saisi_id
          WHERE r.etablissement_id = $1 AND r.id = $2",
    )
    .bind(etab)
    .bind(remboursement)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((payeur, foyer, retire)) = r {
        if retire {
            return Err(conflit(
                "le payeur a retiré ce compte bancaire : annuler le remboursement et en demander un nouveau",
            ));
        }
        exiger_payeur_actuel(conn, etab, payeur, foyer).await?;
    }
    Ok(())
}

/// Le compte de destination saisi est-il celui de cette personne (à quelque compte ENT que ce soit) ? Pour **refuser** seulement.
pub(crate) async fn est_beneficiaire(
    conn: &mut PgConnection,
    etab: Uuid,
    remboursement: Uuid,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    let payeur: Option<Uuid> = sqlx::query_scalar(
        "SELECT s.payeur_user_id FROM ent_pay_remboursement r
           JOIN ent_pay_iban_saisi s ON s.etablissement_id = r.etablissement_id AND s.id = r.iban_saisi_id
          WHERE r.etablissement_id = $1 AND r.id = $2",
    )
    .bind(etab)
    .bind(remboursement)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    crate::individu::meme_individu_opt(conn, etab, payeur, actor).await
}

/// R-P28 : un compte bancaire récent attend 48 h après la première validation, au lot comme à la remise seule.
pub(crate) async fn exiger_delai_iban_recent(
    conn: &mut PgConnection,
    etab: Uuid,
    remboursement: Uuid,
) -> Result<(), EntDbError> {
    let (trop_tot,): (bool,) = sqlx::query_as(
        "SELECT COALESCE(remise_possible_le > now(), false) FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(remboursement)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if trop_tot {
        return Err(conflit(
            "compte bancaire enregistré depuis moins de 30 jours : la remise attend 48 heures après la première validation, le temps que le payeur puisse réagir",
        ));
    }
    Ok(())
}

/// Payeur **actuel** du foyer : un ancien payeur garde la lecture des factures qu'il devait (`ancien`), pas le droit de faire
/// partir de l'argent.
async fn exiger_payeur_actuel(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    foyer: Uuid,
) -> Result<(), EntDbError> {
    let (ok,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND user_id = $2 AND foyer_id = $3 AND NOT ancien)",
    )
    .bind(etab)
    .bind(user)
    .bind(foyer)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !ok {
        return Err(conflit(
            "l'IBAN a été signé par une personne qui n'est plus payeuse de ce foyer : demander un nouvel IBAN ou mandat au payeur actuel",
        ));
    }
    Ok(())
}

/// Empreinte HMAC du compte de destination actuel (mandat ou IBAN saisi) : figée au lot, recomparée avant validation et fichier.
async fn empreinte_destination(
    conn: &mut PgConnection,
    etab: Uuid,
    r: Uuid,
    champs: &ChampsSensibles,
) -> Result<String, EntDbError> {
    let (iban, _, _) = destination(conn, etab, r, champs).await?;
    Ok(champs.empreinte(USAGE_EMPREINTE, &iban)?)
}

/// Le compte payé est celui qui a été figé à la préparation (un avenant au mandat n'y change rien sans refaire le lot).
async fn exiger_destination_figee(
    conn: &mut PgConnection,
    etab: Uuid,
    r: Uuid,
    champs: &ChampsSensibles,
) -> Result<(), EntDbError> {
    let fige: Option<String> = sqlx::query_scalar("SELECT iban_fige_empreinte FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(r)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if fige.as_deref() != Some(empreinte_destination(conn, etab, r, champs).await?.as_str()) {
        return Err(conflit(
            "le compte d'un remboursement a changé depuis la préparation du lot : l'annuler et le refaire",
        ));
    }
    Ok(())
}

/// Destination d'un virement : (iban, bic, titulaire) en clair, pour le seul fichier.
async fn destination(
    conn: &mut PgConnection,
    etab: Uuid,
    r: Uuid,
    champs: &ChampsSensibles,
) -> Result<(String, Option<String>, String), EntDbError> {
    let (mandat, saisi): (Option<Uuid>, Option<Uuid>) =
        sqlx::query_as("SELECT mandat_id, iban_saisi_id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    match (mandat, saisi) {
        (Some(m), _) => {
            let (iban, bic, tit): (String, Option<String>, String) =
                sqlx::query_as("SELECT iban, bic, titulaire FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(m)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
            Ok((
                champs.ouvrir(T_MANDAT, "iban", m, &iban)?,
                bic.map(|b| champs.ouvrir(T_MANDAT, "bic", m, &b))
                    .transpose()?,
                champs.ouvrir(T_MANDAT, "titulaire", m, &tit)?,
            ))
        }
        (None, Some(i)) => {
            let (iban, bic, tit): (String, Option<String>, String) =
                sqlx::query_as("SELECT iban, bic, titulaire FROM ent_pay_iban_saisi WHERE etablissement_id = $1 AND id = $2 AND preuve_id IS NOT NULL")
                    .bind(etab)
                    .bind(i)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
            Ok((
                champs.ouvrir(T_IBAN, "iban", i, &iban)?,
                bic.map(|b| champs.ouvrir(T_IBAN, "bic", i, &b))
                    .transpose()?,
                champs.ouvrir(T_IBAN, "titulaire", i, &tit)?,
            ))
        }
        (None, None) => Err(conflit("un remboursement du lot n'a pas d'IBAN")),
    }
}

impl PgEnt {
    pub async fn lots_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LotRemboursementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LigneLot> = sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_pay_lot_remboursement WHERE etablissement_id = $1 ORDER BY prepare_le DESC LIMIT 100"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::with_capacity(l.len());
        for x in l {
            out.push(lot_dto(&mut tx, etab, x).await?);
        }
        Ok(out)
    }

    pub async fn lot_remboursement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: LigneLot = sqlx::query_as(&format!("SELECT {COLS_LOT} FROM ent_pay_lot_remboursement WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        lot_dto(&mut tx, etab, l).await
    }

    /// Prépare un lot avec des remboursements **déjà validés** par virement, pas encore au lot.
    pub async fn preparer_lot_remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PreparerLotRemboursementBody,
    ) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if b.remboursement_ids.is_empty() || b.remboursement_ids.len() > 1000 {
            return Err(invalide("un lot compte de 1 à 1000 remboursements"));
        }
        let mut ids = b.remboursement_ids.clone();
        ids.sort();
        ids.dedup();
        if ids.len() != b.remboursement_ids.len() {
            return Err(invalide(
                "un remboursement ne figure qu'une fois dans un lot",
            ));
        }
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let aujourdhui = aujourd_hui();
        if b.date_execution < aujourdhui {
            return Err(invalide("date d'exécution passée"));
        }
        if jour_ouvre(b.date_execution) != b.date_execution {
            return Err(invalide(
                "date d'exécution : un jour ouvré (ni samedi ni dimanche)",
            ));
        }
        let emetteur: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_cg_virement_emetteur WHERE etablissement_id = $1 AND actif",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let emetteur = emetteur
            .ok_or_else(|| conflit("compte émetteur non défini (comptabilité > paramétrage)"))?;
        let mut total = 0_i64;
        for id in &ids {
            let (statut, mode, lot, montant): (String, String, Option<Uuid>, i64) = sqlx::query_as(
                "SELECT statut, mode, lot_id, montant_centimes FROM ent_pay_remboursement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
            if statut != "valide" || mode != "virement" || lot.is_some() {
                return Err(conflit(
                    "un remboursement du lot n'est pas un virement validé, libre de tout lot",
                ));
            }
            exiger_mandat_utilisable(&mut tx, etab, *id).await?;
            exiger_payeur_iban_actuel(&mut tx, etab, *id).await?;
            exiger_delai_iban_recent(&mut tx, etab, *id).await?;
            // L'IBAN mis au lot est celui que le valideur a vu : un mandat renouvelé depuis la validation bloque ici aussi.
            figer_ou_verifier_mandat(&mut tx, etab, *id, false).await?;
            total += montant;
        }
        let annee = aujourdhui.year();
        let n = prochain_numero(&mut tx, etab, &format!("lot_remboursement:{annee}")).await?;
        let numero = format!("LR-{annee}-{n:05}");
        let lot = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_pay_lot_remboursement (id, etablissement_id, numero, etat, date_execution, total_centimes, nb_paiements, emetteur_id, prepare_par_user_id, prepare_le)
             VALUES ($1, $2, $3, 'brouillon', $4, $5, $6, $7, $8, now())",
        )
        .bind(lot)
        .bind(etab)
        .bind(&numero)
        .bind(b.date_execution)
        .bind(total)
        .bind(ids.len() as i32)
        .bind(emetteur)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let champs = ChampsSensibles::depuis_env();
        for (i, id) in ids.iter().enumerate() {
            let fige = empreinte_destination(&mut tx, etab, *id, &champs).await?;
            sqlx::query("UPDATE ent_pay_remboursement SET lot_id = $3, end_to_end_id = $4, iban_fige_empreinte = $5 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(lot)
                .bind(format!("{numero}-{:03}", i + 1))
                .bind(fige)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Finances,
                "lot_remboursement.preparer",
                "lot_remboursement",
                lot,
            )
            .montant(total)
            .detail(&format!("{} virements", ids.len())),
        )
        .await?;
        evt_lot(&mut tx, etab, lot, Some(actor), "prepare").await?;
        let l = lot_verrouille(&mut tx, etab, lot).await?;
        let d = lot_dto(&mut tx, etab, l).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    pub async fn soumettre_lot_remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.etat != "brouillon" {
            return Err(conflit("seul un lot en brouillon se soumet"));
        }
        // Même seuil que le lot de paiement du socle 48 : au-delà, une seconde validation.
        let entite = entite_id(&mut tx, etab).await?;
        let seuil = parametres(&mut tx, etab, entite)
            .await?
            .seuil_lot_double_centimes;
        sqlx::query("UPDATE ent_pay_lot_remboursement SET etat = 'a_valider', soumis_le = now(), double_validation = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(l.total_centimes > seuil)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Finances,
                "lot_remboursement.soumettre",
                "lot_remboursement",
                id,
            ),
        )
        .await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Valide le lot : `paiements_fournisseurs.valider`, puis `budget.voter` pour la seconde validation, après réauthentification ;
    /// **règle R-CG23 commune** (`controle_validateur`).
    pub async fn valider_lot_remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ValiderLotBody,
    ) -> Result<LotRemboursementDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::PaiementsFournisseursValider, Action::BudgetVoter],
        )
        .await?;
        self.verifier_mot_de_passe_actuel(etab, actor, &b.mot_de_passe)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.etat != "a_valider" {
            return Err(conflit("seul un lot soumis se valide"));
        }
        let foyers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT foyer_id FROM ent_pay_remboursement WHERE etablissement_id = $1 AND lot_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for foyer in foyers {
            crate::facturation_service::exiger_pas_son_foyer(&mut tx, etab, actor, role, foyer)
                .await?;
        }
        let seconde = l.valide_1_par_user_id.is_some();
        let droit = if seconde {
            Action::BudgetVoter
        } else {
            Action::PaiementsFournisseursValider
        };
        if !self
            .a_action_etablissement(etab, actor, role, droit)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        controle_validateur(actor, l.prepare_par_user_id, l.valide_1_par_user_id)
            .map_err(conflit)?;
        // Même règle entre deux comptes d'une même personne.
        if crate::individu::meme_individu(&mut tx, etab, l.prepare_par_user_id, actor).await?
            || crate::individu::meme_individu_opt(&mut tx, etab, l.valide_1_par_user_id, actor)
                .await?
        {
            return Err(conflit(
                "le lot est validé par une autre personne que celles qui l'ont préparé ou déjà validé",
            ));
        }
        // Rien n'a changé depuis la préparation : chaque remboursement est toujours au lot, validé, et son compte utilisable.
        let ids: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, statut FROM ent_pay_remboursement WHERE etablissement_id = $1 AND lot_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        if ids.len() != l.nb_paiements as usize || ids.iter().any(|(_, s)| s != "valide") {
            return Err(conflit(
                "le lot a changé depuis sa préparation : l'annuler et le refaire",
            ));
        }
        let champs = ChampsSensibles::depuis_env();
        for (rid, _) in &ids {
            exiger_mandat_utilisable(&mut tx, etab, *rid).await?;
            exiger_payeur_iban_actuel(&mut tx, etab, *rid).await?;
            exiger_destination_figee(&mut tx, etab, *rid, &champs).await?;
        }
        if !seconde {
            sqlx::query("UPDATE ent_pay_lot_remboursement SET valide_1_par_user_id = $3, valide_1_le = now(), etat = CASE WHEN $4 THEN 'valide' ELSE 'a_valider' END, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .bind(!l.double_validation)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("UPDATE ent_pay_lot_remboursement SET valide_2_par_user_id = $3, valide_2_le = now(), etat = 'valide', maj_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Finances,
                "lot_remboursement.valider",
                "lot_remboursement",
                id,
            ),
        )
        .await?;
        evt_lot(&mut tx, etab, id, Some(actor), "valide").await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Fichier pain.001.001.03 du lot validé : produit une fois, scellé, relu à l'identique.
    pub async fn fichier_lot_remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<FichierVirementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider])
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        let (emetteur_id, fichier, sha): (Uuid, Option<String>, Option<String>) =
            sqlx::query_as("SELECT emetteur_id, fichier_chiffre, fichier_sha256 FROM ent_pay_lot_remboursement WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let nom = format!("virement-{}.xml", l.numero);
        if matches!(l.etat.as_str(), "genere" | "remis") {
            let contenu = champs.ouvrir(
                T_LOT,
                "fichier_chiffre",
                id,
                &fichier.ok_or_else(introuvable)?,
            )?;
            journaliser_tx(
                &mut tx,
                &acte(
                    etab,
                    actor,
                    role,
                    Chemin::Finances,
                    "lot_remboursement.telecharger",
                    "lot_remboursement",
                    id,
                ),
            )
            .await?;
            tx.commit().await.map_err(db)?;
            return Ok(FichierVirementDto {
                nom,
                sha256: sha.unwrap_or_default(),
                contenu,
            });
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
        let debiteur_bic = bic_s
            .map(|s| champs.ouvrir(T_EMETTEUR, "bic_chiffre", emetteur_id, &s))
            .transpose()?;
        let debiteur_nom = champs.ouvrir(T_EMETTEUR, "titulaire_chiffre", emetteur_id, &tit_s)?;
        if l.date_execution < aujourd_hui() {
            return Err(conflit(
                "la date d'exécution du lot est passée : l'annuler et le refaire",
            ));
        }
        let rows: Vec<(Uuid, i64, Option<String>, String)> =
            sqlx::query_as("SELECT id, montant_centimes, end_to_end_id, statut FROM ent_pay_remboursement WHERE etablissement_id = $1 AND lot_id = $2 ORDER BY end_to_end_id")
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        if rows.len() != l.nb_paiements as usize || rows.iter().any(|r| r.3 != "valide") {
            return Err(conflit(
                "le lot a changé depuis sa validation (remboursement annulé ou retiré) : l'annuler et le refaire",
            ));
        }
        let mut virements = Vec::with_capacity(rows.len());
        for (rid, montant, e2e, _) in rows {
            exiger_mandat_utilisable(&mut tx, etab, rid).await?;
            exiger_payeur_iban_actuel(&mut tx, etab, rid).await?;
            exiger_delai_iban_recent(&mut tx, etab, rid).await?;
            exiger_destination_figee(&mut tx, etab, rid, &champs).await?;
            let (iban, bic, nom_benef) = destination(&mut tx, etab, rid, &champs).await?;
            virements.push(LigneVirement {
                end_to_end_id: e2e.unwrap_or_else(|| rid.simple().to_string()),
                montant_centimes: montant,
                nom: nom_benef,
                iban,
                bic,
                libelle: format!("Remboursement {}", l.numero),
            });
        }
        let cree: String = sqlx::query_scalar(
            "SELECT to_char(now() AT TIME ZONE 'Europe/Paris', 'YYYY-MM-DD\"T\"HH24:MI:SS')",
        )
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let p = Pain001 {
            message_id: l.numero.clone(),
            cree_dt_tm: cree.clone(),
            initiateur: debiteur_nom.clone(),
            date_execution: l.date_execution,
            debiteur_nom,
            debiteur_iban,
            debiteur_bic,
            lignes: virements,
        };
        let contenu = generer_pain001(&p);
        let sha = sha256_hex(contenu.as_bytes());
        let sceau = champs.sceller(T_LOT, "fichier_chiffre", id, &contenu)?;
        sqlx::query("UPDATE ent_pay_lot_remboursement SET etat = 'genere', message_id = $3, cree_dt_tm = $4, fichier_chiffre = $5, fichier_sha256 = $6, genere_le = now(), maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&l.numero)
            .bind(&cree)
            .bind(sceau)
            .bind(&sha)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Finances,
                "lot_remboursement.generer",
                "lot_remboursement",
                id,
            ),
        )
        .await?;
        evt_lot(&mut tx, etab, id, Some(actor), "genere").await?;
        tx.commit().await.map_err(db)?;
        Ok(FichierVirementDto {
            nom,
            sha256: sha,
            contenu,
        })
    }

    /// Remise à la banque : chaque remboursement du lot passe à « remis » (l'exécution se constate ensuite, comme en P7).
    pub async fn remettre_lot_remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RemettreLotBody,
    ) -> Result<LotRemboursementDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider])
            .await?;
        let reference = match b
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            Some(t) => Some(motif_valide(t)?.chars().take(80).collect::<String>()),
            None => None,
        };
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if l.etat != "genere" {
            return Err(conflit("seul un lot dont le fichier est généré se remet"));
        }
        let ref_remise = reference.clone().unwrap_or_else(|| l.numero.clone());
        let rows: Vec<(Uuid, Uuid, i64)> = sqlx::query_as("SELECT id, foyer_id, montant_centimes FROM ent_pay_remboursement WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'valide' ORDER BY end_to_end_id")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        if rows.len() != l.nb_paiements as usize {
            return Err(conflit(
                "le lot a changé depuis sa préparation : l'annuler et le refaire",
            ));
        }
        for (rid, foyer, montant) in rows {
            exiger_delai_iban_recent(&mut tx, etab, rid).await?;
            sqlx::query("UPDATE ent_pay_remboursement SET statut = 'remis', remis_par = $3, remis_le = now(), reference_remise = $4 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(rid)
                .bind(actor)
                .bind(&ref_remise)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser_tx(
                &mut tx,
                &acte(
                    etab,
                    actor,
                    role,
                    Chemin::Finances,
                    "remboursement.remettre",
                    "remboursement",
                    rid,
                )
                .foyer(foyer)
                .montant(montant),
            )
            .await?;
            evt(
                &mut tx,
                etab,
                &format!("{EVT_REMBOURSEMENT}_remis"),
                rid,
                Some(actor),
                &[],
            )
            .await?;
        }
        sqlx::query("UPDATE ent_pay_lot_remboursement SET etat = 'remis', remis_le = now(), reference_remise = $3, maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&ref_remise)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Finances,
                "lot_remboursement.remettre",
                "lot_remboursement",
                id,
            )
            .montant(l.total_centimes),
        )
        .await?;
        evt_lot(&mut tx, etab, id, Some(actor), "remis").await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Annule un lot non remis : ses remboursements restent validés et redeviennent libres de tout lot.
    pub async fn annuler_lot_remboursements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AnnulerLotRemboursementsBody,
    ) -> Result<LotRemboursementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(b.motif.as_deref().unwrap_or(""))?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_lots(&mut tx, etab).await?;
        let l = lot_verrouille(&mut tx, etab, id).await?;
        if matches!(l.etat.as_str(), "remis" | "annule") {
            return Err(conflit("un lot remis ou déjà annulé ne s'annule plus"));
        }
        // PA-07 : un fichier produit a pu être déposé à la banque ; annuler le lot libère ses remboursements pour un autre lot.
        let fichier_produit = l.etat == "genere";
        // Annuler un lot validé ou au fichier produit relève de qui valide et dépose (le préparateur seul ne suffit pas).
        if matches!(l.etat.as_str(), "valide" | "genere") {
            self.cg_exiger_un(etab, actor, role, &[Action::PaiementsFournisseursValider])
                .await?;
        }
        if fichier_produit && b.fichier_non_depose != Some(true) {
            return Err(conflit(
                "le fichier de ce lot a été produit : l'annulation exige de déclarer explicitement qu'il n'a pas été déposé à la banque (sinon, remettre le lot)",
            ));
        }
        sqlx::query("UPDATE ent_pay_lot_remboursement SET etat = 'annule', annule_motif = $3, annule_fichier_non_depose = $4, annule_par_user_id = $5, annule_le = now(), maj_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(&motif)
            .bind(fichier_produit)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_pay_remboursement SET lot_id = NULL, end_to_end_id = NULL, iban_fige_empreinte = NULL WHERE etablissement_id = $1 AND lot_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                actor,
                role,
                Chemin::Finances,
                if fichier_produit {
                    "lot_remboursement.annuler_fichier_non_depose"
                } else {
                    "lot_remboursement.annuler"
                },
                "lot_remboursement",
                id,
            )
            .motif(&motif),
        )
        .await?;
        evt_lot(&mut tx, etab, id, Some(actor), "annule").await?;
        let l2 = lot_verrouille(&mut tx, etab, id).await?;
        let d = lot_dto(&mut tx, etab, l2).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_texte_signe_ne_porte_jamais_l_iban_complet() {
        let t = texte_iban(Uuid::nil(), "FR76 •••• •••• 3M02 606", "Lily Potter");
        assert!(t.contains("FR76 ••••") && t.contains(TEXTE_VERSION));
        assert!(!t.replace(' ', "").contains("20041010"));
    }

    #[test]
    fn le_hache_depend_de_l_empreinte_du_compte() {
        let t = texte_iban(Uuid::nil(), "FR76 ••••", "A");
        assert_ne!(haché(&t, Some("aa")), haché(&t, Some("bb")));
        assert_eq!(haché(&t, Some("aa")), haché(&t, Some("aa")));
    }
}
