//! Paiements, lot P2 : mandats SEPA électroniques et papier (`25_PAIEMENTS.md` §7.2, §15.2 ; PAY-111 à PAY-126 ;
//! PAY-221, PAY-225, PAY-226 ; migration 5504).
//!
//! | Commande / lecture                    | Qui                          | Effet                                                         |
//! |---------------------------------------|------------------------------|---------------------------------------------------------------|
//! | `creer_mandat_for_actor`              | le **payeur** seulement      | mandat `en_attente_signature`, RUM attribuée par le serveur    |
//! | `demarrer_signature_mandat_for_actor` | le signataire (titulaire)    | défi passkey lié au texte, à l'intention, au signataire        |
//! | `signer_mandat_for_actor`             | le signataire                | assertion vérifiée, preuve ajoutée, mandat `actif`            |
//! | `avenant_mandat_for_actor`            | le payeur du mandat          | nouvelle version (même RUM), signée comme un mandat           |
//! | `saisir_mandat_papier_for_actor`      | comptabilité                 | mandat papier, **scan obligatoire**, contrôle par un autre    |
//! | `controler_mandat_papier_for_actor`   | une autre personne           | activation après second contrôle (S-171)                       |
//! | `suspendre_`, `reactiver_`, `revoquer_mandat_for_actor` | payeur / comptabilité | états du cycle de vie, motif, prélèvements prévus annulés |
//! | `inviter_a_resigner_for_actor`        | comptabilité                 | PAY-221 : invitation à re-signer sur un compte personnel      |
//! | `rendre_mandats_caducs`               | système (jour injecté)       | 36 mois sans collecte, avis préalable de 30 jours             |
//!
//! Garanties : création par le payeur seulement (R-P4) ; RUM jamais choisie par le client ; IBAN contrôlé (format et
//! modulo 97), chiffré, jamais rendu en clair (masque seul) ; texte signé = masque + empreinte HMAC de l'IBAN ; le
//! titulaire signe avec **son** compte ; la preuve est ajoutée une fois et recalculable ; le défi est brûlé avant la
//! vérification (un rejeu échoue toujours) ; un mandat ne devient `actif` que par une preuve ou un scan contrôlé
//! (déclencheur SQL) ; le mandat d'un payeur sorti ne sert plus (`ent_fin_mandat_utilisable`, garde des prélèvements) ;
//! la date « du jour » de la caducité est **injectée** (règle 33). Droits : `facturation.gerer` pour le personnel
//! (bascule vers `paiements.mandats.gerer` au lot P1d, une seule fois).

use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use ent_auth::{Action, PublicKeyCredential};
use ent_events::AggregateKind;
use ent_types::paiements_mandats::*;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::documents_signature::{lien_defi, nonce_aleatoire, sha256_hex};
use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, comptes_payeurs, conflit, db, introuvable, invalide, params_tx, prochain_numero,
    publier, verrou_foyer,
};
use crate::outbox::Causalite;
use crate::passkey_repo::{CounterOutcome, PgPasskeyRepo};
use crate::service::{EntDbError, PgEnt};

pub(crate) const T_MANDAT: &str = "ent_fac_sepa_mandat";
const T_VERSION: &str = "ent_fin_mandat_version";
/// Version du texte d'autorisation (consignée dans la preuve).
pub const TEXTE_VERSION: &str = "mandat-sepa-v1";
pub(crate) const USAGE_EMPREINTE: &str = "iban-empreinte:v1";
const DEFI_MINUTES: i64 = 5;
/// Mandat sans collecte : caduc après 36 mois, avec un avis préalable de 30 jours.
const CADUCITE_MOIS: u32 = 36;
const AVIS_JOURS: i64 = 30;

/// Événements (sans montant, sans IBAN : identifiants seulement).
pub const EVT_MANDAT_CREE: &str = "paiements.mandat_cree";
pub const EVT_MANDAT_SIGNE: &str = "paiements.mandat_signe";
pub const EVT_MANDAT_AVENANT: &str = "paiements.mandat_avenant";
pub const EVT_MANDAT_ETAT: &str = "paiements.mandat_etat";
pub const EVT_MANDAT_INVITATION: &str = "paiements.mandat_invitation";
pub const EVT_MANDAT_CADUC: &str = "paiements.mandat_caduc";

/// Texte exact de l'autorisation, tel que la personne le lit. L'IBAN y figure **masqué** ; son empreinte HMAC entre dans
/// le haché (`texte_sha256`), de sorte que changer d'IBAN change l'empreinte sans jamais l'afficher.
pub fn texte_mandat(
    rum: &str,
    version: i32,
    titulaire: &str,
    iban_masque: &str,
    creancier: &str,
    ics: &str,
) -> String {
    format!(
        "MANDAT DE PRÉLÈVEMENT SEPA ({TEXTE_VERSION})\n\
         Référence unique du mandat : {rum}\n\
         Version : {version}\n\
         Type de paiement : récurrent\n\
         Créancier : {creancier} — identifiant créancier SEPA : {ics}\n\
         Débiteur, titulaire du compte : {titulaire}\n\
         Compte à débiter : {iban_masque}\n\
         En signant ce mandat, vous autorisez le créancier à envoyer des instructions à votre banque pour débiter votre \
         compte, et votre banque à débiter votre compte conformément à ces instructions. Vous bénéficiez du droit d'être \
         remboursé par votre banque selon les conditions décrites dans la convention que vous avez passée avec elle. Une \
         demande de remboursement doit être présentée dans les 8 semaines suivant la date de débit de votre compte pour \
         un prélèvement autorisé, et au plus tard dans les 13 mois pour un prélèvement non autorisé."
    )
}

/// Haché du texte signé : texte lu + empreinte HMAC de l'IBAN.
fn haché_texte(texte: &str, iban_empreinte: &str) -> String {
    sha256_hex(format!("{texte}\nempreinte-iban:{iban_empreinte}").as_bytes())
}

fn intention(signataire_est_payeur: bool) -> String {
    if signataire_est_payeur {
        "En qualité de payeur, je certifie avoir lu le mandat de prélèvement SEPA affiché et je le signe.".to_string()
    } else {
        "En qualité de titulaire du compte à débiter, je certifie avoir lu le mandat de prélèvement SEPA affiché et je le signe."
            .to_string()
    }
}

fn motif_valide(m: &str) -> Result<String, EntDbError> {
    let t = m.trim();
    if t.is_empty() {
        return Err(invalide("un motif est obligatoire"));
    }
    if t.chars().count() > 300 {
        return Err(invalide("motif trop long"));
    }
    Ok(t.to_string())
}

pub(crate) fn titulaire_valide(t: &str) -> Result<String, EntDbError> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > 140 {
        return Err(invalide("titulaire du compte invalide"));
    }
    Ok(t.to_string())
}

pub(crate) fn bic_valide(b: &Option<String>) -> Result<Option<String>, EntDbError> {
    match b.as_deref().map(|s| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .collect::<String>()
            .to_ascii_uppercase()
    }) {
        None => Ok(None),
        Some(s) if s.is_empty() => Ok(None),
        Some(s)
            if (s.len() == 8 || s.len() == 11) && s.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            Ok(Some(s))
        }
        Some(_) => Err(invalide("BIC invalide")),
    }
}

/// IBAN normalisé : format puis clé modulo 97 (`normalize_iban` contrôle les deux).
pub(crate) fn iban_valide(iban: &str) -> Result<String, EntDbError> {
    domain_eleve::normalize_iban(iban).map_err(|_| invalide("IBAN invalide"))
}

#[derive(sqlx::FromRow)]
struct LigneMandat {
    id: Uuid,
    foyer_id: Uuid,
    rum: String,
    iban: String,
    titulaire: String,
    statut: String,
    origine: String,
    version: i32,
    payeur_user_id: Option<Uuid>,
    signataire_user_id: Option<Uuid>,
    entite_facturation_id: Option<Uuid>,
    preuve_id: Option<Uuid>,
    saisi_par: Option<Uuid>,
    motif_etat: Option<String>,
    derniere_collecte_le: Option<NaiveDate>,
    caduc_avis_le: Option<NaiveDate>,
    invitation_resigner_le: Option<NaiveDate>,
    created_at: DateTime<Utc>,
}

const COLS_MANDAT: &str = "id, foyer_id, rum, iban, titulaire, statut, origine, version, payeur_user_id,
    signataire_user_id, entite_facturation_id, preuve_id, saisi_par, motif_etat, derniere_collecte_le,
    caduc_avis_le, invitation_resigner_le, created_at";

#[derive(sqlx::FromRow)]
struct LigneVersion {
    id: Uuid,
    numero: i32,
    iban: String,
    bic: Option<String>,
    titulaire: String,
    iban_empreinte: String,
    signataire_user_id: Uuid,
}

async fn mandat_verrouille(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneMandat, EntDbError> {
    sqlx::query_as::<_, LigneMandat>(&format!(
        "SELECT {COLS_MANDAT} FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn version_en_attente(
    conn: &mut PgConnection,
    etab: Uuid,
    mandat: Uuid,
) -> Result<Option<LigneVersion>, EntDbError> {
    sqlx::query_as::<_, LigneVersion>(
        "SELECT id, numero, iban, bic, titulaire, iban_empreinte, signataire_user_id FROM ent_fin_mandat_version
          WHERE etablissement_id = $1 AND mandat_id = $2 AND etat = 'en_attente'",
    )
    .bind(etab)
    .bind(mandat)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

/// Le créancier (nom, ICS) : paramètres de l'établissement ; à défaut, des mentions neutres (le lot P3a les rend obligatoires).
async fn creancier(conn: &mut PgConnection, etab: Uuid) -> Result<(String, String), EntDbError> {
    let p = params_tx(conn, etab).await?;
    Ok((
        p.crediteur_nom
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "Établissement".to_string()),
        p.crediteur_ics
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "À RENSEIGNER".to_string()),
    ))
}

/// `{ICS court}-{série}-{n}` : six derniers caractères alphanumériques de l'ICS, année sur deux chiffres, numéro continu.
async fn attribuer_rum(
    conn: &mut PgConnection,
    etab: Uuid,
    ics: &str,
) -> Result<String, EntDbError> {
    let alnum: String = ics
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let court = if alnum.len() >= 6 {
        alnum[alnum.len() - 6..].to_string()
    } else {
        "SCOLIA".to_string()
    };
    let n = prochain_numero(conn, etab, "mandat_rum").await?;
    let rum = format!("{court}-{}-{n:07}", aujourd_hui().format("%y"));
    debug_assert!(rum.len() <= 35);
    Ok(rum)
}

fn dto(
    l: &LigneMandat,
    champs: &ChampsSensibles,
    avenant: bool,
    utilisable: bool,
) -> Result<MandatDto, EntDbError> {
    let iban = champs.ouvrir(T_MANDAT, "iban", l.id, &l.iban)?;
    let titulaire = champs.ouvrir(T_MANDAT, "titulaire", l.id, &l.titulaire)?;
    Ok(MandatDto {
        id: l.id,
        foyer_id: l.foyer_id,
        rum: l.rum.clone(),
        statut: l.statut.clone(),
        origine: l.origine.clone(),
        version: l.version,
        iban_masque: domain_eleve::masquer_iban(&iban),
        titulaire,
        payeur_user_id: l.payeur_user_id,
        signataire_user_id: l.signataire_user_id,
        avenant_en_attente: avenant,
        ne_sert_plus: l.statut != "actif" || !utilisable,
        // Mandat d'avant le lot P2 : preuve non conservée, à re-signer en ligne (jamais révoqué d'office).
        a_resigner: l.statut == "actif"
            && (l.origine == "historique" || l.invitation_resigner_le.is_some()),
        preuve_disponible: l.preuve_id.is_some(),
        motif: l.motif_etat.clone(),
        entite_facturation_id: l.entite_facturation_id,
        derniere_collecte_le: l.derniere_collecte_le,
        caduc_avis_le: l.caduc_avis_le,
        cree_le: l.created_at,
    })
}

async fn utilisable(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<bool, EntDbError> {
    let (b,): (bool,) = sqlx::query_as("SELECT public.ent_fin_mandat_utilisable($1, $2)")
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    Ok(b)
}

async fn dto_complet(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneMandat,
    champs: &ChampsSensibles,
) -> Result<MandatDto, EntDbError> {
    let (av,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_mandat_version WHERE etablissement_id = $1 AND mandat_id = $2
                           AND etat = 'en_attente' AND numero > 1)",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let u = utilisable(conn, etab, l.id).await?;
    dto(l, champs, av, u)
}

async fn est_payeur_du_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    Ok(comptes_payeurs(conn, etab, foyer).await?.contains(&user))
}

async fn est_lie_au_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    let (b,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_actif l
                          WHERE l.etablissement_id = $1 AND l.user_id = $3
                            AND ($2 IN (l.foyer_id, ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id))
                                 OR EXISTS (SELECT 1 FROM ent_fin_payeur_compte pc
                                             WHERE pc.etablissement_id = l.etablissement_id AND pc.lien_id = l.id AND pc.foyer_id = $2)))",
    )
    .bind(etab)
    .bind(foyer)
    .bind(user)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(b)
}

/// Avis au payeur (mandat à signer, mandat qui expire…) : ENT puis e-mail et push (neutres : `canal_externe_neutre`).
async fn notifier(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    event: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
) -> Result<(), EntDbError> {
    let avis = crate::notif_modules::Avis {
        etablissement_id: etab,
        kind,
        titre,
        corps,
        eleve_id: None,
        objet_id: event,
        cle: format!("paiements:{event}:{kind}"),
    };
    crate::notif_modules::notifier_comptes(conn, &avis, &[user]).await?;
    Ok(())
}

async fn evt(
    conn: &mut PgConnection,
    etab: Uuid,
    nom: &str,
    mandat: Uuid,
    foyer: Uuid,
    actor: Option<Uuid>,
    extra: &[(&str, &str)],
) -> Result<Uuid, EntDbError> {
    let mut p = serde_json::Map::new();
    p.insert("mandat_id".into(), json!(mandat));
    p.insert("foyer_id".into(), json!(foyer));
    for (k, v) in extra {
        p.insert((*k).into(), json!(v));
    }
    let e = publier(
        conn,
        etab,
        nom,
        AggregateKind::Facture,
        mandat,
        None,
        serde_json::Value::Object(p),
        actor,
        Causalite::default(),
    )
    .await?;
    Ok(e.id)
}

fn acte(
    etab: Uuid,
    actor: Option<Uuid>,
    role: &str,
    chemin: Chemin,
    action: &str,
    mandat: Uuid,
    foyer: Uuid,
) -> Acte {
    Acte::new(etab, actor, role, chemin, action, "mandat")
        .objet(mandat)
        .foyer(foyer)
}

fn est_famille(role: &str) -> bool {
    matches!(
        ent_auth::Role::parse(role),
        Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)
    )
}

impl PgEnt {
    async fn mandat_staff(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ecriture: bool,
    ) -> Result<bool, EntDbError> {
        let action = if ecriture {
            Action::FacturationGerer
        } else {
            Action::FacturationLire
        };
        Ok(self.fin_exiger(etab, actor, role, action).await.is_ok())
    }

    /// PAY-111 — le payeur demande un mandat (R-P4 : un non-payeur est refusé, RS3-01).
    pub async fn creer_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerMandatBody,
    ) -> Result<MandatDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let iban = iban_valide(&b.iban)?;
        let bic = bic_valide(&b.bic)?;
        let titulaire = titulaire_valide(&b.titulaire)?;
        if !self
            .foyer_ids_payeur(etab, actor)
            .await?
            .contains(&b.foyer_id)
        {
            return Err(EntDbError::Forbidden);
        }
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let signataire = match b.titulaire_user_id {
            Some(t) if t != actor => {
                if !est_lie_au_foyer(&mut tx, etab, b.foyer_id, t).await? {
                    return Err(invalide(
                        "le titulaire doit avoir un compte lié au foyer : sinon, mandat papier",
                    ));
                }
                t
            }
            _ => actor,
        };
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND foyer_id = $2
                               AND payeur_user_id = $3 AND statut IN ('actif', 'suspendu', 'en_attente_signature', 'en_attente_controle'))",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existe {
            return Err(conflit(
                "un mandat est déjà en cours pour ce payeur : changez de compte par un avenant",
            ));
        }
        let (_, ics) = creancier(&mut tx, etab).await?;
        let rum = attribuer_rum(&mut tx, etab, &ics).await?;
        let id = Uuid::new_v4();
        let empreinte = champs.empreinte(USAGE_EMPREINTE, &iban)?;
        let entite: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_entite_facturation WHERE etablissement_id = $1 LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, bic, titulaire, statut, signe_at,
                                              created_by_user_id, payeur_user_id, signataire_user_id, entite_facturation_id,
                                              origine, version, iban_empreinte, payeur_majeur, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'en_attente_signature', now(), $8,$8,$9,$10,'electronique',1,$11,$12, now())",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(&rum)
        .bind(champs.sceller(T_MANDAT, "iban", id, &iban)?)
        .bind(champs.sceller_opt(T_MANDAT, "bic", id, bic.as_deref())?)
        .bind(champs.sceller(T_MANDAT, "titulaire", id, &titulaire)?)
        .bind(actor)
        .bind(signataire)
        .bind(entite.map(|e| e.0))
        .bind(&empreinte)
        .bind(matches!(ent_auth::Role::parse(role), Some(ent_auth::Role::Eleve)))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        inserer_version(
            &mut tx,
            &champs,
            etab,
            id,
            1,
            &iban,
            bic.as_deref(),
            &titulaire,
            &empreinte,
            signataire,
            actor,
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                Chemin::Famille,
                "mandat.creer",
                id,
                b.foyer_id,
            )
            .detail("mandat demandé par le payeur (coordonnées bancaires non journalisées)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            EVT_MANDAT_CREE,
            id,
            b.foyer_id,
            Some(actor),
            &[],
        )
        .await?;
        let l = mandat_verrouille(&mut tx, etab, id).await?;
        let d = dto_complet(&mut tx, etab, &l, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Foyers dont l'acteur est payeur (lien actif, ou élève majeur payeur).
    pub(crate) async fn foyer_ids_payeur(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.foyer_ids_parent(etab, actor).await
    }

    /// PAY-117 — avenant : nouvelle version du mandat (nouvel IBAN, nouveau titulaire), même RUM, à signer.
    pub async fn avenant_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mandat_id: Uuid,
        b: &AvenantBody,
    ) -> Result<MandatDto, EntDbError> {
        if !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let iban = iban_valide(&b.iban)?;
        let bic = bic_valide(&b.bic)?;
        let titulaire = titulaire_valide(&b.titulaire)?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, mandat_id).await?;
        if l.payeur_user_id != Some(actor) {
            return Err(EntDbError::Forbidden);
        }
        verrou_foyer(&mut tx, etab, l.foyer_id).await?;
        if l.statut != "actif" && l.statut != "suspendu" {
            return Err(conflit(
                "seul un mandat actif ou suspendu fait l'objet d'un avenant",
            ));
        }
        let signataire = match b.titulaire_user_id {
            Some(t) if t != actor => {
                if !est_lie_au_foyer(&mut tx, etab, l.foyer_id, t).await? {
                    return Err(invalide(
                        "le titulaire doit avoir un compte lié au foyer : sinon, mandat papier",
                    ));
                }
                t
            }
            _ => actor,
        };
        let empreinte = champs.empreinte(USAGE_EMPREINTE, &iban)?;
        // Une seule version en attente : la précédente est abandonnée.
        sqlx::query(
            "UPDATE ent_fin_mandat_version SET etat = 'abandonnee' WHERE etablissement_id = $1 AND mandat_id = $2 AND etat = 'en_attente'",
        )
        .bind(etab)
        .bind(mandat_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (max,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(numero), 0) FROM ent_fin_mandat_version WHERE etablissement_id = $1 AND mandat_id = $2",
        )
        .bind(etab)
        .bind(mandat_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        inserer_version(
            &mut tx,
            &champs,
            etab,
            mandat_id,
            max + 1,
            &iban,
            bic.as_deref(),
            &titulaire,
            &empreinte,
            signataire,
            actor,
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                Chemin::Famille,
                "mandat.avenant",
                mandat_id,
                l.foyer_id,
            )
            .detail("avenant demandé (coordonnées bancaires non journalisées)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            EVT_MANDAT_AVENANT,
            mandat_id,
            l.foyer_id,
            Some(actor),
            &[],
        )
        .await?;
        let d = dto_complet(&mut tx, etab, &l, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Démarre la signature : défi WebAuthn tiré par le serveur et **lié** au texte, à l'intention, au signataire, à un
    /// nonce. À usage unique, cinq minutes. Seul le signataire de la version en attente l'obtient.
    pub async fn demarrer_signature_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        mandat_id: Uuid,
    ) -> Result<DefiMandatDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, mandat_id).await?;
        let v = version_en_attente(&mut tx, etab, mandat_id)
            .await?
            .ok_or_else(|| conflit("aucune version à signer"))?;
        if v.signataire_user_id != actor || l.origine == "papier" {
            return Err(EntDbError::Forbidden);
        }
        let (nom, ics) = creancier(&mut tx, etab).await?;
        let iban = champs.ouvrir(T_VERSION, "iban", v.id, &v.iban)?;
        let titulaire = champs.ouvrir(T_VERSION, "titulaire", v.id, &v.titulaire)?;
        let texte = texte_mandat(
            &l.rum,
            v.numero,
            &titulaire,
            &domain_eleve::masquer_iban(&iban),
            &nom,
            &ics,
        );
        let texte_sha = haché_texte(&texte, &v.iban_empreinte);
        let passkeys = PgPasskeyRepo::new(self.pool().clone())
            .list_passkeys(actor)
            .await
            .map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))?;
        if passkeys.is_empty() {
            return Err(conflit(
                "aucune passkey enregistrée : enregistrez-en une dans votre espace sécurité",
            ));
        }
        let (rcr, etat) = self.passkey_engine()?.start_authentication(&passkeys)?;
        let options = serde_json::to_value(&rcr).map_err(|_| invalide("défi illisible"))?;
        let defi_webauthn = options
            .pointer("/publicKey/challenge")
            .and_then(|c| c.as_str())
            .ok_or_else(|| invalide("défi illisible"))?
            .to_string();
        let etat_txt = serde_json::to_string(&etat).map_err(|_| invalide("défi illisible"))?;
        let est_payeur = l.payeur_user_id == Some(actor);
        let intention = intention(est_payeur);
        let isha = sha256_hex(intention.as_bytes());
        let nonce = nonce_aleatoire();
        let lien = lien_defi(&defi_webauthn, &texte_sha, actor, &isha, &nonce);
        let defi_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_mandat_defi (id, etablissement_id, mandat_id, version_numero, signataire_user_id, texte_version,
                                              texte_sha256, intention_texte, intention_sha256, nonce, defi_webauthn,
                                              etat_webauthn, lien_sha256, expire_le)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(defi_id)
        .bind(etab)
        .bind(mandat_id)
        .bind(v.numero)
        .bind(actor)
        .bind(TEXTE_VERSION)
        .bind(&texte_sha)
        .bind(&intention)
        .bind(&isha)
        .bind(&nonce)
        .bind(&defi_webauthn)
        .bind(&etat_txt)
        .bind(&lien)
        .bind(Utc::now() + Duration::minutes(DEFI_MINUTES))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DefiMandatDto {
            defi_id,
            options,
            texte,
            texte_sha256: texte_sha,
            intention,
        })
    }

    /// Termine la signature : défi brûlé avant toute vérification, assertion vérifiée (vérification utilisateur
    /// exigée), compteur appliqué, texte recomparé, preuve ajoutée, mandat activé (ou avenant appliqué).
    pub async fn signer_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mandat_id: Uuid,
        defi_id: Uuid,
        credential: &PublicKeyCredential,
    ) -> Result<MandatDto, EntDbError> {
        // 1. Brûler le défi (transaction propre, validée quoi qu'il arrive ensuite).
        let mut tx = self.fin_tx(etab).await?;
        let d = sqlx::query(
            "SELECT signataire_user_id, version_numero, texte_version, texte_sha256, intention_sha256, nonce, defi_webauthn,
                    etat_webauthn, lien_sha256, consomme_le, (expire_le > now()) AS vivant
               FROM ent_fin_mandat_defi WHERE etablissement_id = $1 AND id = $2 AND mandat_id = $3 FOR UPDATE",
        )
        .bind(etab)
        .bind(defi_id)
        .bind(mandat_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let signataire: Uuid = d.get("signataire_user_id");
        let consomme: Option<DateTime<Utc>> = d.get("consomme_le");
        let vivant: bool = d.get("vivant");
        if signataire != actor {
            return Err(EntDbError::Forbidden);
        }
        if consomme.is_some() || !vivant {
            return Err(conflit("défi expiré ou déjà utilisé : recommencez"));
        }
        sqlx::query("UPDATE ent_fin_mandat_defi SET consomme_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(defi_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let numero: i32 = d.get("version_numero");
        let texte_version: String = d.get("texte_version");
        let texte_sha: String = d.get("texte_sha256");
        let intention_sha: String = d.get("intention_sha256");
        let nonce: String = d.get("nonce");
        let defi_webauthn: String = d.get("defi_webauthn");
        let etat_txt: String = d.get("etat_webauthn");
        let lien: String = d.get("lien_sha256");
        tx.commit().await.map_err(db)?;

        // 2. Vérifier l'assertion (hors transaction) et appliquer le compteur.
        let etat: ent_auth::PasskeyAuthentication = serde_json::from_str(&etat_txt)
            .map_err(|_| EntDbError::Passkey(ent_auth::PasskeyError::BadState))?;
        let resultat = self
            .passkey_engine()?
            .finish_authentication(credential, &etat)?;
        match PgPasskeyRepo::new(self.pool().clone())
            .apply_authentication(&resultat)
            .await
            .map_err(|_| EntDbError::Domain(domain_eleve::DomainError::Infrastructure))?
        {
            CounterOutcome::Regressed { .. } => {
                return Err(EntDbError::Passkey(
                    ent_auth::PasskeyError::PossibleCompromise,
                ))
            }
            CounterOutcome::Unknown => {
                return Err(EntDbError::Passkey(ent_auth::PasskeyError::AuthFinish))
            }
            CounterOutcome::Updated | CounterOutcome::Unchanged => {}
        }
        let (cid, client, auth, sig) = credential_en_texte(credential)?;

        // 3. Écrire la preuve et activer.
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, mandat_id).await?;
        verrou_foyer(&mut tx, etab, l.foyer_id).await?;
        let v = version_en_attente(&mut tx, etab, mandat_id)
            .await?
            .ok_or_else(|| conflit("plus de version à signer"))?;
        if v.numero != numero || v.signataire_user_id != actor {
            return Err(conflit("le mandat a changé depuis le défi : recommencez"));
        }
        // Le texte présenté doit être celui d'aujourd'hui (même créancier, même IBAN).
        let (nom, ics) = creancier(&mut tx, etab).await?;
        let iban = champs.ouvrir(T_VERSION, "iban", v.id, &v.iban)?;
        let titulaire = champs.ouvrir(T_VERSION, "titulaire", v.id, &v.titulaire)?;
        let texte = texte_mandat(
            &l.rum,
            v.numero,
            &titulaire,
            &domain_eleve::masquer_iban(&iban),
            &nom,
            &ics,
        );
        if haché_texte(&texte, &v.iban_empreinte) != texte_sha {
            return Err(conflit(
                "le texte du mandat a changé depuis le défi : recommencez",
            ));
        }
        let preuve_id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_mandat_preuve (id, etablissement_id, mandat_id, version_numero, mode, signataire_user_id,
                    texte_version, texte_sha256, intention_sha256, lien_sha256, nonce, defi_webauthn, credential_id, client_data,
                    authenticator_data, assertion_signature, canal, creancier_nom, creancier_ics)
             VALUES ($1,$2,$3,$4,'passkey',$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,'passkey',$16,$17)",
        )
        .bind(preuve_id)
        .bind(etab)
        .bind(mandat_id)
        .bind(numero)
        .bind(actor)
        .bind(&texte_version)
        .bind(&texte_sha)
        .bind(&intention_sha)
        .bind(&lien)
        .bind(&nonce)
        .bind(&defi_webauthn)
        .bind(&cid)
        .bind(&client)
        .bind(&auth)
        .bind(&sig)
        .bind(&nom)
        .bind(&ics)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        appliquer_version_signee(&mut tx, &champs, etab, &l, &v, preuve_id, &iban, &titulaire)
            .await?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                Chemin::Famille,
                "mandat.signer",
                mandat_id,
                l.foyer_id,
            )
            .detail("mandat signé par passkey (preuve conservée)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            EVT_MANDAT_SIGNE,
            mandat_id,
            l.foyer_id,
            Some(actor),
            &[("mode", "passkey")],
        )
        .await?;
        let l2 = mandat_verrouille(&mut tx, etab, mandat_id).await?;
        let dto = dto_complet(&mut tx, etab, &l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// PAY-114 — la comptabilité saisit un mandat papier : **scan obligatoire** (pièce du coffre), IBAN contrôlé ;
    /// actif seulement après le contrôle d'une seconde personne quand le paramètre de l'établissement l'exige (S-171).
    pub async fn saisir_mandat_papier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SaisirMandatPapierBody,
    ) -> Result<MandatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let iban = iban_valide(&b.iban)?;
        let bic = bic_valide(&b.bic)?;
        let titulaire = titulaire_valide(&b.titulaire)?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, b.foyer_id)
            .await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        if !est_payeur_du_foyer(&mut tx, etab, b.foyer_id, b.payeur_user_id).await? {
            return Err(invalide("le mandat est celui d'un payeur du foyer (R-P4)"));
        }
        let (scan,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_doc_document WHERE etablissement_id = $1 AND id = $2 \
                                                AND nature_code = 'financier.mandat_papier')")
            .bind(etab)
            .bind(b.scan_document_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !scan {
            return Err(invalide(
                "le scan du mandat signé est obligatoire (pièce du coffre)",
            ));
        }
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND foyer_id = $2
                               AND payeur_user_id = $3 AND statut IN ('actif', 'suspendu', 'en_attente_signature', 'en_attente_controle'))",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(b.payeur_user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existe {
            return Err(conflit("un mandat est déjà en cours pour ce payeur"));
        }
        let (nom, ics) = creancier(&mut tx, etab).await?;
        let rum = attribuer_rum(&mut tx, etab, &ics).await?;
        let id = Uuid::new_v4();
        let empreinte = champs.empreinte(USAGE_EMPREINTE, &iban)?;
        let entite: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_fin_entite_facturation WHERE etablissement_id = $1 LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, bic, titulaire, statut, signe_at,
                                              created_by_user_id, payeur_user_id, signataire_user_id, entite_facturation_id,
                                              origine, version, iban_empreinte, scan_document_id, saisi_par, created_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'en_attente_controle', now(), $8,$9,$9,$10,'papier',1,$11,$12,$8, now())",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(&rum)
        .bind(champs.sceller(T_MANDAT, "iban", id, &iban)?)
        .bind(champs.sceller_opt(T_MANDAT, "bic", id, bic.as_deref())?)
        .bind(champs.sceller(T_MANDAT, "titulaire", id, &titulaire)?)
        .bind(actor)
        .bind(b.payeur_user_id)
        .bind(entite.map(|e| e.0))
        .bind(&empreinte)
        .bind(b.scan_document_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        inserer_version(
            &mut tx,
            &champs,
            etab,
            id,
            1,
            &iban,
            bic.as_deref(),
            &titulaire,
            &empreinte,
            b.payeur_user_id,
            actor,
        )
        .await?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "mandat.saisir_papier",
                id,
                b.foyer_id,
            )
            .detail("mandat papier saisi, scan joint (coordonnées bancaires non journalisées)"),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            EVT_MANDAT_CREE,
            id,
            b.foyer_id,
            Some(actor),
            &[("origine", "papier")],
        )
        .await?;
        let (double,): (bool,) = sqlx::query_as(
            "SELECT COALESCE((SELECT mandat_papier_double_controle FROM ent_fin_parametres WHERE etablissement_id = $1), true)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !double {
            activer_papier(&mut tx, &champs, etab, id, actor, role, &nom, &ics).await?;
        }
        let l = mandat_verrouille(&mut tx, etab, id).await?;
        let d = dto_complet(&mut tx, etab, &l, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Payeurs d'un foyer (compte et nom affiché), pour la saisie d'un mandat papier par la comptabilité.
    pub async fn payeurs_du_foyer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
    ) -> Result<Vec<PayeurFoyerDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let comptes = comptes_payeurs(&mut tx, etab, foyer).await?;
        let lignes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, display_name FROM ent_user WHERE id = ANY($1) ORDER BY display_name",
        )
        .bind(&comptes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(user_id, nom)| PayeurFoyerDto { user_id, nom })
            .collect())
    }

    /// Dépose au coffre le scan d'un mandat signé sur papier (pièce exigée par la saisie) ; renvoie son identifiant.
    pub async fn deposer_scan_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Uuid,
        fichier: crate::cahier::FichierDepot,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let valide = self
            .politique_fichiers()
            .valider(
                ent_object::upload::UsageFichier::Document,
                &fichier.nom,
                Some(&fichier.mime_type),
                &fichier.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        if valide.mime != "application/pdf" && !valide.mime.starts_with("image/") {
            return Err(invalide("le scan du mandat est un PDF ou une image"));
        }
        let maintenant = Utc::now();
        let mut tx = self.fin_tx(etab).await?;
        if comptes_payeurs(&mut tx, etab, foyer).await?.is_empty() {
            return Err(invalide("aucun payeur avec un compte pour ce foyer"));
        }
        let entite = crate::documents_repo::assurer_entite_etablissement(&mut tx, etab).await?;
        let document = Uuid::new_v4();
        let cle =
            ent_object::ObjectStore::key_for(etab, "mandat_papier", document, valide.extension);
        sqlx::query(
            "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, \
                    origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, version_courante, \
                    categorie_conservation, cree_le, cree_par, maj_le) \
             VALUES ($1, $2, 'financier.mandat_papier', $3, 'etablissement', $2, 'numerise', 'C2', 'financier', \
                    'Mandat de prélèvement signé', 'Pièce', 'depose', 'aucune', 1, 'financier', $4, $5, $4)",
        )
        .bind(document)
        .bind(etab)
        .bind(entite)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Objet d'abord au registre (la version en vérifie l'empreinte), puis la version 1.
        let info = self.objet_put(&cle, &fichier.contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_doc_version (id, etablissement_id, document_id, numero_version, cle_objet, empreinte_sha256, \
                    nb_pages, type_version, emise_par, emise_le) \
             VALUES ($1, $2, $3, 1, $4, $5, 1, 'importee', $6, $7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(document)
        .bind(&cle)
        .bind(&info.sha256)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "mandat.scan_depose",
                document,
                foyer,
            )
            .detail("scan d'un mandat papier déposé au coffre"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(document)
    }

    /// PAY-115 — second contrôle d'un mandat papier, par une **autre** personne que celle qui l'a saisi.
    pub async fn controler_mandat_papier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mandat_id: Uuid,
    ) -> Result<MandatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, mandat_id).await?;
        verrou_foyer(&mut tx, etab, l.foyer_id).await?;
        if l.statut != "en_attente_controle" || l.origine != "papier" {
            return Err(conflit("ce mandat n'attend pas de contrôle"));
        }
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, l.foyer_id)
            .await?;
        if crate::individu::meme_individu_opt(&mut tx, etab, l.saisi_par, actor).await? {
            return Err(conflit(
                "le contrôle est fait par une autre personne que celle qui a saisi le mandat",
            ));
        }
        let (nom, ics) = creancier(&mut tx, etab).await?;
        activer_papier(&mut tx, &champs, etab, mandat_id, actor, role, &nom, &ics).await?;
        let l2 = mandat_verrouille(&mut tx, etab, mandat_id).await?;
        let d = dto_complet(&mut tx, etab, &l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// PAY-120 — suspension (litige, décès) par la comptabilité, avec motif.
    pub async fn suspendre_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<MandatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(motif)?;
        self.changer_etat(
            etab,
            actor,
            role,
            id,
            &motif,
            "suspendu",
            &["actif"],
            "mandat.suspendre",
            Chemin::Finances,
        )
        .await
    }

    /// Réactivation d'un mandat suspendu (le litige est levé), par la comptabilité, avec motif.
    pub async fn reactiver_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<MandatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let motif = motif_valide(motif)?;
        self.changer_etat(
            etab,
            actor,
            role,
            id,
            &motif,
            "actif",
            &["suspendu"],
            "mandat.reactiver",
            Chemin::Finances,
        )
        .await
    }

    /// PAY-118 / PAY-119 — révocation : par le payeur (effet immédiat sur les lots non validés) ou par l'établissement
    /// (motif obligatoire). Les prélèvements **prévus** de ce mandat sont annulés ; les déjà exportés sont comptés.
    pub async fn revoquer_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: Option<&str>,
    ) -> Result<MandatDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let staff = self.mandat_staff(etab, actor, role, true).await?;
        let motif_txt = if staff {
            motif_valide(motif.unwrap_or(""))?
        } else if est_famille(role) {
            motif
                .map(|m| m.trim().to_string())
                .filter(|m| !m.is_empty())
                .unwrap_or_else(|| "révoqué par le payeur".to_string())
        } else {
            return Err(EntDbError::Forbidden);
        };
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, id).await?;
        if staff {
            crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, l.foyer_id)
                .await?;
        } else {
            let autorise = l.payeur_user_id == Some(actor)
                || (l.payeur_user_id.is_none()
                    && est_payeur_du_foyer(&mut tx, etab, l.foyer_id, actor).await?);
            if !autorise {
                return Err(EntDbError::Forbidden);
            }
        }
        if ![
            "actif",
            "suspendu",
            "en_attente_signature",
            "en_attente_controle",
        ]
        .contains(&l.statut.as_str())
        {
            return Err(conflit("ce mandat n'est plus en cours"));
        }
        sqlx::query(
            "UPDATE ent_fac_sepa_mandat SET statut = 'revoke', motif_etat = $3, etat_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&motif_txt)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("UPDATE ent_fin_mandat_version SET etat = 'abandonnee' WHERE etablissement_id = $1 AND mandat_id = $2 AND etat = 'en_attente'")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let annules = sqlx::query(
            "UPDATE ent_fac_sepa_prelevement SET statut = 'annule' WHERE etablissement_id = $1 AND mandat_id = $2 AND statut = 'prevu'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let (exportes,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fac_sepa_prelevement WHERE etablissement_id = $1 AND mandat_id = $2 AND statut = 'exporte'",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                if staff {
                    Chemin::Finances
                } else {
                    Chemin::Famille
                },
                "mandat.revoquer",
                id,
                l.foyer_id,
            )
            .motif(&motif_txt)
            .detail(&format!(
                "{annules} prélèvement(s) prévu(s) annulé(s), {exportes} déjà exporté(s)"
            )),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            EVT_MANDAT_ETAT,
            id,
            l.foyer_id,
            Some(actor),
            &[("statut", "revoke")],
        )
        .await?;
        let l2 = mandat_verrouille(&mut tx, etab, id).await?;
        let d = dto_complet(&mut tx, etab, &l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    async fn changer_etat(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
        vers: &str,
        depuis: &[&str],
        action: &str,
        chemin: Chemin,
    ) -> Result<MandatDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, id).await?;
        if !depuis.contains(&l.statut.as_str()) {
            return Err(conflit(
                "changement d'état impossible depuis l'état actuel du mandat",
            ));
        }
        crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, l.foyer_id)
            .await?;
        sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = $3, motif_etat = $4, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(vers)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &acte(etab, Some(actor), role, chemin, action, id, l.foyer_id).motif(motif),
        )
        .await?;
        evt(
            &mut tx,
            etab,
            EVT_MANDAT_ETAT,
            id,
            l.foyer_id,
            Some(actor),
            &[("statut", vers)],
        )
        .await?;
        let l2 = mandat_verrouille(&mut tx, etab, id).await?;
        let d = dto_complet(&mut tx, etab, &l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// PAY-113 / PAY-221 — invitation à (re)signer en ligne sur un compte personnel : mandat historique sans preuve, ou
    /// compte joint d'ex-conjoints. Le mandat reste valable jusqu'à révocation ; le payeur est notifié.
    pub async fn inviter_a_resigner_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<MandatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = self.fin_tx(etab).await?;
        let l = mandat_verrouille(&mut tx, etab, id).await?;
        if l.statut != "actif" {
            return Err(conflit(
                "seul un mandat actif fait l'objet d'une invitation",
            ));
        }
        sqlx::query("UPDATE ent_fac_sepa_mandat SET invitation_resigner_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(aujourd_hui())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let e = evt(
            &mut tx,
            etab,
            EVT_MANDAT_INVITATION,
            id,
            l.foyer_id,
            Some(actor),
            &[],
        )
        .await?;
        let destinataires = match l.payeur_user_id {
            Some(p) => vec![p],
            None => comptes_payeurs(&mut tx, etab, l.foyer_id).await?,
        };
        for u in destinataires {
            notifier(&mut tx, etab, u, e, "paiements.mandat_invitation", "Signez votre mandat de prélèvement en ligne",
                "Votre mandat de prélèvement reste valable ; nous vous invitons à le signer en ligne depuis votre espace famille.").await?;
        }
        journaliser_tx(
            &mut tx,
            &acte(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "mandat.inviter",
                id,
                l.foyer_id,
            ),
        )
        .await?;
        let l2 = mandat_verrouille(&mut tx, etab, id).await?;
        let d = dto_complet(&mut tx, etab, &l2, &champs).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// PAY-121 — caducité : un mandat actif ou suspendu sans collecte depuis 36 mois est rendu caduc, **après un avis
    /// préalable de 30 jours** au payeur. Le jour est **injecté** (jamais l'heure de la machine).
    pub async fn rendre_mandats_caducs(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<CaducitesDto, EntDbError> {
        let mut tx = self.fin_tx(etab).await?;
        let rows: Vec<(Uuid, Uuid, Option<Uuid>, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT m.id, m.foyer_id, m.payeur_user_id,
                    GREATEST(COALESCE((SELECT max(p.date_execution) FROM ent_fac_sepa_prelevement p
                                        WHERE p.etablissement_id = m.etablissement_id AND p.mandat_id = m.id
                                          AND p.statut IN ('exporte', 'execute', 'rejete')), m.signe_at::date),
                             m.signe_at::date) AS reference,
                    m.caduc_avis_le
               FROM ent_fac_sepa_mandat m
              WHERE m.etablissement_id = $1 AND m.statut IN ('actif', 'suspendu') ORDER BY m.id FOR UPDATE OF m",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = CaducitesDto::default();
        for (id, foyer, payeur, reference, avis) in rows {
            let Some(echeance) = reference.checked_add_months(Months::new(CADUCITE_MOIS)) else {
                continue;
            };
            // Une collecte depuis l'avis le rend caduc : le délai repart.
            let avis_courant = avis.filter(|a| *a >= reference);
            sqlx::query("UPDATE ent_fac_sepa_mandat SET derniere_collecte_le = $3 WHERE etablissement_id = $1 AND id = $2 AND derniere_collecte_le IS DISTINCT FROM $3")
                .bind(etab)
                .bind(id)
                .bind(reference)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            match avis_courant {
                Some(a) if jour >= echeance && jour >= a + Duration::days(AVIS_JOURS) => {
                    sqlx::query(
                        "UPDATE ent_fac_sepa_mandat SET statut = 'caduc', motif_etat = '36 mois sans collecte', etat_le = now()
                          WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    sqlx::query("UPDATE ent_fin_mandat_version SET etat = 'abandonnee' WHERE etablissement_id = $1 AND mandat_id = $2 AND etat = 'en_attente'")
                        .bind(etab)
                        .bind(id)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    sqlx::query(
                        "UPDATE ent_fac_sepa_prelevement SET statut = 'annule' WHERE etablissement_id = $1 AND mandat_id = $2 AND statut = 'prevu'",
                    )
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    journaliser_tx(
                        &mut tx,
                        &acte(
                            etab,
                            None,
                            "système",
                            Chemin::Systeme,
                            "mandat.caduc",
                            id,
                            foyer,
                        )
                        .motif("36 mois sans collecte"),
                    )
                    .await?;
                    evt(
                        &mut tx,
                        etab,
                        EVT_MANDAT_CADUC,
                        id,
                        foyer,
                        None,
                        &[("statut", "caduc")],
                    )
                    .await?;
                    out.rendus_caducs += 1;
                }
                None if jour >= echeance - Duration::days(AVIS_JOURS) => {
                    sqlx::query("UPDATE ent_fac_sepa_mandat SET caduc_avis_le = $3 WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(id)
                        .bind(jour)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    let e = evt(
                        &mut tx,
                        etab,
                        EVT_MANDAT_ETAT,
                        id,
                        foyer,
                        None,
                        &[("statut", "avis_caducite")],
                    )
                    .await?;
                    let dest = match payeur {
                        Some(p) => vec![p],
                        None => comptes_payeurs(&mut tx, etab, foyer).await?,
                    };
                    for u in dest {
                        notifier(&mut tx, etab, u, e, "paiements.mandat_avis_caducite", "Votre mandat de prélèvement va expirer",
                            "Faute de prélèvement depuis 36 mois, votre mandat sera caduc dans 30 jours ; un nouveau mandat sera nécessaire.").await?;
                    }
                    out.avis_envoyes += 1;
                }
                _ => {}
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// PAY-116 / PAY-124 — lecture : le payeur voit **ses** mandats (masqués) ; la comptabilité voit ceux de
    /// l'établissement (filtre foyer facultatif). Un payeur ne voit jamais le mandat de l'autre payeur.
    pub async fn mandats_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
    ) -> Result<Vec<MandatDto>, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let staff = self.mandat_staff(etab, actor, role, false).await?;
        if !staff && !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LigneMandat> = if staff {
            sqlx::query_as(&format!(
                "SELECT {COLS_MANDAT} FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR foyer_id = $2)
                  ORDER BY created_at DESC LIMIT 500"
            ))
            .bind(etab)
            .bind(foyer)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            let foyers = self.foyer_ids_payeur(etab, actor).await?;
            sqlx::query_as(&format!(
                "SELECT {COLS_MANDAT} FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND foyer_id = ANY($2)
                    AND ($3::uuid IS NULL OR foyer_id = $3)
                    AND (payeur_user_id = $4 OR signataire_user_id = $4 OR payeur_user_id IS NULL)
                  ORDER BY created_at DESC LIMIT 100"
            ))
            .bind(etab)
            .bind(&foyers)
            .bind(foyer)
            .bind(actor)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let mut out = Vec::with_capacity(lignes.len());
        for l in &lignes {
            out.push(dto_complet(&mut tx, etab, l, &champs).await?);
        }
        Ok(out)
    }

    /// PAY-122 — preuve de signature : téléchargeable par le payeur, le signataire ou la comptabilité, **recalculable**
    /// (le texte est reconstruit et comparé à l'empreinte conservée).
    pub async fn preuve_mandat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PreuveMandatDto, EntDbError> {
        let champs = ChampsSensibles::depuis_env();
        let staff = self.mandat_staff(etab, actor, role, false).await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: LigneMandat = sqlx::query_as(&format!(
            "SELECT {COLS_MANDAT} FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !staff && l.payeur_user_id != Some(actor) && l.signataire_user_id != Some(actor) {
            return Err(introuvable());
        }
        let p = sqlx::query(
            "SELECT version_numero, mode, signataire_user_id, texte_version, texte_sha256, canal, signe_le, credential_id,
                    lien_sha256, creancier_nom, creancier_ics
               FROM ent_fin_mandat_preuve WHERE etablissement_id = $1 AND mandat_id = $2 ORDER BY signe_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let numero: i32 = p.get("version_numero");
        let v: LigneVersion = sqlx::query_as(
            "SELECT id, numero, iban, bic, titulaire, iban_empreinte, signataire_user_id FROM ent_fin_mandat_version
              WHERE etablissement_id = $1 AND mandat_id = $2 AND numero = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(numero)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let iban = champs.ouvrir(T_VERSION, "iban", v.id, &v.iban)?;
        let titulaire = champs.ouvrir(T_VERSION, "titulaire", v.id, &v.titulaire)?;
        let nom: String = p.get("creancier_nom");
        let ics: String = p.get("creancier_ics");
        let texte = texte_mandat(
            &l.rum,
            numero,
            &titulaire,
            &domain_eleve::masquer_iban(&iban),
            &nom,
            &ics,
        );
        let attendu: String = p.get("texte_sha256");
        Ok(PreuveMandatDto {
            mandat_id: id,
            rum: l.rum.clone(),
            version: numero,
            mode: p.get("mode"),
            signataire_user_id: p.get("signataire_user_id"),
            texte_version: p.get("texte_version"),
            texte_verifie: haché_texte(&texte, &v.iban_empreinte) == attendu,
            texte_sha256: attendu,
            canal: p.get("canal"),
            signe_le: p.get("signe_le"),
            credential_id: p.get("credential_id"),
            lien_sha256: p.get("lien_sha256"),
        })
    }
}

async fn inserer_version(
    conn: &mut PgConnection,
    champs: &ChampsSensibles,
    etab: Uuid,
    mandat: Uuid,
    numero: i32,
    iban: &str,
    bic: Option<&str>,
    titulaire: &str,
    empreinte: &str,
    signataire: Uuid,
    par: Uuid,
) -> Result<(), EntDbError> {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fin_mandat_version (id, etablissement_id, mandat_id, numero, iban, bic, titulaire, iban_empreinte,
                                             signataire_user_id, cree_par)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
    )
    .bind(id)
    .bind(etab)
    .bind(mandat)
    .bind(numero)
    .bind(champs.sceller(T_VERSION, "iban", id, iban)?)
    .bind(champs.sceller_opt(T_VERSION, "bic", id, bic)?)
    .bind(champs.sceller(T_VERSION, "titulaire", id, titulaire)?)
    .bind(empreinte)
    .bind(signataire)
    .bind(par)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Version signée : la version passe à `signee` ; le mandat (v1) devient actif, ou l'avenant remplace les coordonnées
/// courantes (l'ancienne version reste chiffrée dans l'historique). Les prélèvements **prévus** gardent leur mandat.
async fn appliquer_version_signee(
    conn: &mut PgConnection,
    champs: &ChampsSensibles,
    etab: Uuid,
    l: &LigneMandat,
    v: &LigneVersion,
    preuve: Uuid,
    iban: &str,
    titulaire: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_fin_mandat_version SET etat = 'signee', preuve_id = $3, signee_le = now(), amendement_a_transmettre = ($4 > 1)
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(v.id)
    .bind(preuve)
    .bind(v.numero)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let bic = champs.ouvrir_opt(T_VERSION, "bic", v.id, v.bic.clone())?;
    sqlx::query(
        "UPDATE ent_fac_sepa_mandat SET iban = $3, bic = $4, titulaire = $5, iban_empreinte = $6, version = $7, preuve_id = $8,
                signe_at = now(), signataire_user_id = $9,
                statut = CASE WHEN statut IN ('en_attente_signature') THEN 'actif' ELSE statut END,
                invitation_resigner_le = NULL, etat_le = now()
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(l.id)
    .bind(champs.sceller(T_MANDAT, "iban", l.id, iban)?)
    .bind(champs.sceller_opt(T_MANDAT, "bic", l.id, bic.as_deref())?)
    .bind(champs.sceller(T_MANDAT, "titulaire", l.id, titulaire)?)
    .bind(&v.iban_empreinte)
    .bind(v.numero)
    .bind(preuve)
    .bind(v.signataire_user_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Active un mandat papier (scan présent) : preuve « papier » ajoutée, version signée.
async fn activer_papier(
    conn: &mut PgConnection,
    champs: &ChampsSensibles,
    etab: Uuid,
    id: Uuid,
    actor: Uuid,
    role: &str,
    nom: &str,
    ics: &str,
) -> Result<(), EntDbError> {
    let l = mandat_verrouille(conn, etab, id).await?;
    let v = version_en_attente(conn, etab, id)
        .await?
        .ok_or_else(|| conflit("aucune version à activer"))?;
    let iban = champs.ouvrir(T_VERSION, "iban", v.id, &v.iban)?;
    let titulaire = champs.ouvrir(T_VERSION, "titulaire", v.id, &v.titulaire)?;
    let texte = texte_mandat(
        &l.rum,
        v.numero,
        &titulaire,
        &domain_eleve::masquer_iban(&iban),
        nom,
        ics,
    );
    let preuve = Uuid::new_v4();
    let canal = if l.saisi_par == Some(actor) {
        "scan papier"
    } else {
        "scan papier, contrôlé"
    };
    sqlx::query(
        "INSERT INTO ent_fin_mandat_preuve (id, etablissement_id, mandat_id, version_numero, mode, signataire_user_id,
                texte_version, texte_sha256, canal, creancier_nom, creancier_ics)
         VALUES ($1,$2,$3,$4,'papier',$5,$6,$7,$8,$9,$10)",
    )
    .bind(preuve)
    .bind(etab)
    .bind(id)
    .bind(v.numero)
    .bind(v.signataire_user_id)
    .bind(TEXTE_VERSION)
    .bind(haché_texte(&texte, &v.iban_empreinte))
    .bind(canal)
    .bind(nom)
    .bind(ics)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    appliquer_version_signee(conn, champs, etab, &l, &v, preuve, &iban, &titulaire).await?;
    sqlx::query("UPDATE ent_fac_sepa_mandat SET statut = 'actif', controle_par = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(if l.saisi_par == Some(actor) { None } else { Some(actor) })
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    journaliser_tx(
        conn,
        &acte(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            "mandat.activer_papier",
            id,
            l.foyer_id,
        ),
    )
    .await?;
    evt(
        conn,
        etab,
        EVT_MANDAT_SIGNE,
        id,
        l.foyer_id,
        Some(actor),
        &[("mode", "papier")],
    )
    .await?;
    Ok(())
}

fn credential_en_texte(
    c: &PublicKeyCredential,
) -> Result<(String, String, String, String), EntDbError> {
    let v = serde_json::to_value(c).map_err(|_| invalide("assertion illisible"))?;
    let s = |p: &str| v.pointer(p).and_then(|x| x.as_str()).map(str::to_string);
    match (
        s("/id"),
        s("/response/clientDataJSON"),
        s("/response/authenticatorData"),
        s("/response/signature"),
    ) {
        (Some(i), Some(c), Some(d), Some(g)) => Ok((i, c, d, g)),
        _ => Err(invalide("assertion illisible")),
    }
}

impl PgEnt {
    /// PAY-121 — passe quotidienne du planificateur, établissement par établissement (avis, puis caducité 30 jours après).
    pub async fn mandats_caducs_tache(&self, jour: NaiveDate) -> Result<i64, EntDbError> {
        let etabs = crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("paiements_mandats_caducs"),
        )
        .await
        .map_err(db)?;
        let mut total = 0;
        for etab in etabs {
            // Un établissement en erreur n'empêche pas les autres.
            match self.rendre_mandats_caducs(etab, jour).await {
                Ok(c) => total += c.rendus_caducs,
                Err(e) => tracing::warn!(%etab, erreur = %e, "caducité des mandats"),
            }
        }
        Ok(total)
    }

    /// PAY-121 — passe de caducité lancée par la comptabilité (le planificateur système appelle `rendre_mandats_caducs`).
    pub async fn rendre_mandats_caducs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<CaducitesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        self.rendre_mandats_caducs(etab, aujourd_hui()).await
    }
}
