//! Paiements, lot P6b : plans d'apurement **signés** (`25_PAIEMENTS.md` §10 ; FAC-163 ; migration 5509).
//!
//! | Commande / lecture                          | Qui                       | Effet                                                         |
//! |---------------------------------------------|---------------------------|---------------------------------------------------------------|
//! | `demander_plan_for_actor`                   | le **payeur**             | plan `demande` (montant mensuel et jour souhaités)             |
//! | `proposer_plan_for_actor`                   | comptabilité              | plan `propose` : échéancier fixé, réponse à une demande ou initiative |
//! | `demarrer_signature_plan_for_actor` / `signer_plan_for_actor` | le payeur du plan | passkey liée au texte ; preuve ajoutée ; plan `actif` |
//! | `decider_plan_for_actor`                    | payeur ou comptabilité    | refus, annulation, **révocation motivée**, maintien            |
//! | `suivre_plans`                              | système (jour injecté)    | échéances payées ou manquées ; **proposition** de révocation   |
//! | `preuve_plan_for_actor`                     | payeur, comptabilité      | preuve recalculable                                            |
//!
//! Garanties : le plan se signe par **passkey** du payeur du plan (preuve ajoutée une fois, texte recalculable) ; sa signature
//! vaut reconnaissance de dette et interrompt la prescription [NV juriste] ; un plan signé **suspend les relances** ; l'échéancier
//! d'un plan signé ne se modifie plus (déclencheur) ; **deux échéances manquées → proposition de révocation**, jamais de
//! révocation automatique : la décision est humaine et motivée ; un seul plan en cours par payeur et par foyer. Un plan ne
//! couvre jamais plus que le dû exigible. Aucun frais.

use chrono::{DateTime, Months, NaiveDate, Utc};
use ent_auth::{Action, PublicKeyCredential};
use ent_types::paiements_recouvrement::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{aujourd_hui, comptes_payeurs, conflit, db, euros, introuvable, invalide, verrou_foyer};
use crate::paiements_mandats::notifier;
use crate::paiements_recouvrement::{annuler_propositions_foyer, du_exigible, evt, libelle_foyer};
use crate::paiements_signature::{ecrire_preuve, haché};
use crate::service::{EntDbError, PgEnt};

pub const TEXTE_VERSION: &str = "plan-apurement-v1";
pub const EVT_PLAN_DEMANDE: &str = "paiements.plan_demande";
pub const EVT_PLAN_PROPOSE: &str = "paiements.plan_propose";
pub const EVT_PLAN_SIGNE: &str = "paiements.plan_signe";
pub const EVT_PLAN_ETAT: &str = "paiements.plan_etat";
pub const EVT_PLAN_REVOCATION_PROPOSEE: &str = "paiements.plan_revocation_proposee";
const OBJET: &str = "plan";
/// Nombre d'échéances manquées qui déclenche la **proposition** de révocation.
const MANQUEES_POUR_REVOCATION: i64 = 2;

// ── Règles pures ────────────────────────────────────────────────────────────────────────────────────────────────

/// Échéancier : parts égales, la dernière absorbe le reste ; dates mensuelles à partir de `premiere`.
pub fn echeancier(total: i64, nb: i32, premiere: NaiveDate) -> Result<Vec<(i32, NaiveDate, i64)>, &'static str> {
    if !(2..=36).contains(&nb) {
        return Err("un plan compte de 2 à 36 échéances");
    }
    if total < i64::from(nb) {
        return Err("montant trop faible pour ce nombre d'échéances");
    }
    let part = total / i64::from(nb);
    let mut out = Vec::with_capacity(nb as usize);
    for k in 0..nb {
        let date = premiere.checked_add_months(Months::new(k as u32)).ok_or("date d'échéance invalide")?;
        let montant = if k == nb - 1 { total - part * i64::from(nb - 1) } else { part };
        out.push((k + 1, date, montant));
    }
    Ok(out)
}

/// Texte exact que le payeur lit et signe (reconstruit à l'identique à la vérification).
pub fn texte_plan(plan: Uuid, foyer: &str, total: i64, echeances: &[(i32, NaiveDate, i64)]) -> String {
    let mut t = format!(
        "PLAN D'APUREMENT ({TEXTE_VERSION})\nRéférence du plan : {plan}\nFoyer : {foyer}\nSomme reconnue due : {}\nÉchéancier :\n",
        euros(total)
    );
    for (rang, date, montant) in echeances {
        t.push_str(&format!("{rang}. {} : {}\n", date.format("%d/%m/%Y"), euros(*montant)));
    }
    t.push_str(
        "En signant, je reconnais devoir à l'établissement la somme indiquée ci-dessus et m'engage à la régler selon cet échéancier. \
Les relances sont suspendues tant que le plan est respecté. Si deux échéances ne sont pas payées, l'établissement pourra \
proposer de mettre fin au plan : cette décision est prise par une personne, motivée, jamais automatiquement. Aucun frais n'est ajouté.",
    );
    t
}

fn intention() -> String {
    "En qualité de payeur, je certifie avoir lu le plan d'apurement affiché, le reconnaître et le signer.".to_string()
}

/// Statut de chaque échéance d'après les sommes payées depuis la signature (cumul) et le jour.
pub fn etats_echeances(montants_dates: &[(NaiveDate, i64)], paye_depuis_signature: i64, jour: NaiveDate) -> Vec<&'static str> {
    let mut cumul = 0;
    montants_dates
        .iter()
        .map(|(date, m)| {
            cumul += m;
            if paye_depuis_signature >= cumul {
                "payee"
            } else if *date < jour {
                "manquee"
            } else {
                "a_venir"
            }
        })
        .collect()
}

// ── Accès base ──────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(sqlx::FromRow)]
struct LignePlan {
    id: Uuid,
    foyer_id: Uuid,
    payeur_user_id: Uuid,
    origine: String,
    etat: String,
    demande_mensuel_centimes: Option<i64>,
    demande_jour: Option<i16>,
    demande_message: Option<String>,
    total_centimes: Option<i64>,
    nb_echeances: Option<i32>,
    signe_le: Option<DateTime<Utc>>,
    revocation_proposee_le: Option<NaiveDate>,
    motif_etat: Option<String>,
    cree_le: DateTime<Utc>,
}

const COLS_PLAN: &str = "id, foyer_id, payeur_user_id, origine, etat, demande_mensuel_centimes, demande_jour, demande_message, total_centimes,
 nb_echeances, signe_le, revocation_proposee_le, motif_etat, cree_le";

async fn plan_verrouille(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LignePlan, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS_PLAN} FROM ent_fin_plan WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn echeances_rows(conn: &mut PgConnection, etab: Uuid, plan: Uuid) -> Result<Vec<(i32, NaiveDate, i64, String)>, EntDbError> {
    sqlx::query_as("SELECT rang, date_echeance, montant_centimes, etat FROM ent_fin_plan_echeance WHERE etablissement_id = $1 AND plan_id = $2 ORDER BY rang")
        .bind(etab)
        .bind(plan)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
}

async fn plan_dto(conn: &mut PgConnection, etab: Uuid, p: &LignePlan) -> Result<PlanDto, EntDbError> {
    let foyer = libelle_foyer(conn, etab, p.foyer_id).await?;
    let echeances = echeances_rows(conn, etab, p.id)
        .await?
        .into_iter()
        .map(|(rang, date_echeance, montant_centimes, etat)| EcheancePlanDto { rang, date_echeance, montant_centimes, etat })
        .collect();
    Ok(PlanDto {
        id: p.id,
        foyer_id: p.foyer_id,
        foyer,
        payeur_user_id: p.payeur_user_id,
        origine: p.origine.clone(),
        etat: p.etat.clone(),
        demande_mensuel_centimes: p.demande_mensuel_centimes,
        demande_jour: p.demande_jour,
        demande_message: p.demande_message.clone(),
        total_centimes: p.total_centimes,
        nb_echeances: p.nb_echeances,
        echeances,
        signe_le: p.signe_le,
        revocation_proposee_le: p.revocation_proposee_le,
        motif: p.motif_etat.clone(),
        cree_le: p.cree_le,
    })
}

/// Plan en cours (demandé, proposé ou actif) d'un foyer, pour la fiche du dossier.
pub(crate) async fn plan_en_cours_dto(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<Option<PlanDto>, EntDbError> {
    let p: Option<LignePlan> = sqlx::query_as(&format!(
        "SELECT {COLS_PLAN} FROM ent_fin_plan WHERE etablissement_id = $1 AND foyer_id = $2 AND etat IN ('demande', 'propose', 'actif')
          ORDER BY cree_le DESC LIMIT 1"
    ))
    .bind(etab)
    .bind(foyer)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    match p {
        Some(p) => Ok(Some(plan_dto(conn, etab, &p).await?)),
        None => Ok(None),
    }
}

/// Plans d'un payeur (vue famille).
pub(crate) async fn plans_du_payeur(conn: &mut PgConnection, etab: Uuid, payeur: Uuid, foyers: &[Uuid]) -> Result<Vec<PlanDto>, EntDbError> {
    let l: Vec<LignePlan> = sqlx::query_as(&format!(
        "SELECT {COLS_PLAN} FROM ent_fin_plan WHERE etablissement_id = $1 AND payeur_user_id = $2 AND foyer_id = ANY($3)
          ORDER BY cree_le DESC LIMIT 20"
    ))
    .bind(etab)
    .bind(payeur)
    .bind(foyers)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut out = Vec::with_capacity(l.len());
    for p in &l {
        out.push(plan_dto(conn, etab, p).await?);
    }
    Ok(out)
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

fn acte(etab: Uuid, actor: Option<Uuid>, role: &str, chemin: Chemin, action: &str, plan: Uuid, foyer: Uuid) -> Acte {
    let a = match actor {
        Some(u) => Acte::new(etab, Some(u), role, chemin, action, OBJET),
        None => Acte::systeme(etab, Chemin::Systeme, action, OBJET),
    };
    a.objet(plan).foyer(foyer)
}

async fn texte_courant(conn: &mut PgConnection, etab: Uuid, p: &LignePlan) -> Result<(String, String), EntDbError> {
    let foyer = libelle_foyer(conn, etab, p.foyer_id).await?;
    let ech: Vec<(i32, NaiveDate, i64)> = echeances_rows(conn, etab, p.id).await?.into_iter().map(|(r, d, m, _)| (r, d, m)).collect();
    let texte = texte_plan(p.id, &foyer, p.total_centimes.ok_or_else(|| conflit("plan non encore proposé"))?, &ech);
    let sha = haché(&texte, None);
    Ok((texte, sha))
}

impl PgEnt {
    /// Le **payeur** demande un plan : montant mensuel et jour du mois souhaités. Rien n'est dû pour un plan sans dette exigible.
    pub async fn demander_plan_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, b: &DemanderPlanBody) -> Result<PlanDto, EntDbError> {
        if !est_famille(role) || !self.foyer_ids_payeur(etab, actor).await?.contains(&b.foyer_id) {
            return Err(EntDbError::Forbidden);
        }
        if b.mensuel_centimes <= 0 || b.mensuel_centimes > 100_000_000 {
            return Err(invalide("montant mensuel invalide"));
        }
        if !(1..=28).contains(&b.jour) {
            return Err(invalide("jour du mois entre 1 et 28"));
        }
        let message = motif_texte(b.message.as_deref(), false)?;
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        if du_exigible(&mut tx, etab, b.foyer_id, aujourd_hui()).await? <= 0 {
            return Err(conflit("rien n'est exigible sur ce compte : aucun plan nécessaire"));
        }
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_plan WHERE etablissement_id = $1 AND foyer_id = $2 AND payeur_user_id = $3
                               AND etat IN ('demande', 'propose', 'actif'))",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existe {
            return Err(conflit("un plan est déjà en cours pour ce payeur"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_plan (id, etablissement_id, foyer_id, payeur_user_id, origine, etat, demande_mensuel_centimes, demande_jour, demande_message)
             VALUES ($1,$2,$3,$4,'famille','demande',$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(actor)
        .bind(b.mensuel_centimes)
        .bind(b.jour)
        .bind(&message)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Famille, "plan.demander", id, b.foyer_id).detail("plan demandé par le payeur")).await?;
        evt(&mut tx, etab, EVT_PLAN_DEMANDE, id, b.foyer_id, Some(actor), &[]).await?;
        let p = plan_verrouille(&mut tx, etab, id).await?;
        let d = plan_dto(&mut tx, etab, &p).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// La comptabilité **propose** un plan (réponse à une demande ou initiative) : échéancier fixé, à signer par le payeur.
    pub async fn proposer_plan_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, b: &ProposerPlanBody) -> Result<PlanDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let jour = aujourd_hui();
        if b.premiere_echeance < jour {
            return Err(invalide("la première échéance ne peut pas être passée"));
        }
        let mut tx = self.fin_tx(etab).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        if !comptes_payeurs(&mut tx, etab, b.foyer_id).await?.contains(&b.payeur_user_id) {
            return Err(invalide("le plan s'adresse à un payeur du foyer"));
        }
        let du = du_exigible(&mut tx, etab, b.foyer_id, jour).await?;
        if du <= 0 {
            return Err(conflit("rien n'est exigible sur ce compte : aucun plan nécessaire"));
        }
        let total = b.total_centimes.unwrap_or(du);
        if total <= 0 || total > du {
            return Err(invalide("le plan ne peut pas couvrir plus que le dû exigible"));
        }
        let ech = echeancier(total, b.nb_echeances, b.premiere_echeance).map_err(invalide)?;
        let id = match b.plan_id {
            Some(pid) => {
                let p = plan_verrouille(&mut tx, etab, pid).await?;
                if p.foyer_id != b.foyer_id || p.payeur_user_id != b.payeur_user_id {
                    return Err(introuvable());
                }
                if p.etat != "demande" {
                    return Err(conflit("seule une demande se transforme en proposition"));
                }
                sqlx::query("UPDATE ent_fin_plan SET etat = 'propose', total_centimes = $3, nb_echeances = $4, propose_par = $5, propose_le = now(), etat_le = now(), etat_par = $5 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(pid)
                    .bind(total)
                    .bind(b.nb_echeances)
                    .bind(actor)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                pid
            }
            None => {
                let (existe,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (SELECT 1 FROM ent_fin_plan WHERE etablissement_id = $1 AND foyer_id = $2 AND payeur_user_id = $3
                                       AND etat IN ('demande', 'propose', 'actif'))",
                )
                .bind(etab)
                .bind(b.foyer_id)
                .bind(b.payeur_user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if existe {
                    return Err(conflit("un plan est déjà en cours pour ce payeur"));
                }
                let pid = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_fin_plan (id, etablissement_id, foyer_id, payeur_user_id, origine, etat, total_centimes, nb_echeances, propose_par, propose_le)
                     VALUES ($1,$2,$3,$4,'comptabilite','propose',$5,$6,$7, now())",
                )
                .bind(pid)
                .bind(etab)
                .bind(b.foyer_id)
                .bind(b.payeur_user_id)
                .bind(total)
                .bind(b.nb_echeances)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                pid
            }
        };
        for (rang, date, montant) in &ech {
            sqlx::query("INSERT INTO ent_fin_plan_echeance (id, etablissement_id, plan_id, rang, date_echeance, montant_centimes) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(rang)
                .bind(date)
                .bind(montant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Finances, "plan.proposer", id, b.foyer_id).montant(total).detail(&format!("{} échéances", b.nb_echeances))).await?;
        let e = evt(&mut tx, etab, EVT_PLAN_PROPOSE, id, b.foyer_id, Some(actor), &[]).await?;
        notifier(
            &mut tx,
            etab,
            b.payeur_user_id,
            e,
            "paiements.plan_propose",
            "Plan d'apurement proposé",
            "Le service comptable vous propose un plan d'apurement. Lisez-le et signez-le dans votre espace « Factures » si vous l'acceptez.",
        )
        .await?;
        let p = plan_verrouille(&mut tx, etab, id).await?;
        let d = plan_dto(&mut tx, etab, &p).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Plans de l'établissement (comptabilité) : `etat` facultatif.
    pub async fn plans_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, foyer: Option<Uuid>, etat: Option<&str>) -> Result<Vec<PlanDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LignePlan> = sqlx::query_as(&format!(
            "SELECT {COLS_PLAN} FROM ent_fin_plan WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR foyer_id = $2) AND ($3::text IS NULL OR etat = $3)
              ORDER BY cree_le DESC LIMIT 300"
        ))
        .bind(etab)
        .bind(foyer)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(l.len());
        for p in &l {
            out.push(plan_dto(&mut tx, etab, p).await?);
        }
        Ok(out)
    }

    /// Ouvre le défi de signature : le texte est reconstruit côté serveur depuis le plan proposé.
    pub async fn demarrer_signature_plan_for_actor(&self, etab: Uuid, actor: Uuid, id: Uuid) -> Result<DefiSignatureDto, EntDbError> {
        let (texte, sha) = {
            let mut tx = self.fin_tx(etab).await?;
            let p = plan_verrouille(&mut tx, etab, id).await?;
            if p.payeur_user_id != actor {
                return Err(EntDbError::Forbidden);
            }
            if p.etat != "propose" {
                return Err(conflit("seul un plan proposé se signe"));
            }
            texte_courant(&mut tx, etab, &p).await?
        };
        self.signature_demarrer(etab, actor, OBJET, id, TEXTE_VERSION, &texte, &sha, &intention()).await
    }

    /// Termine la signature : défi brûlé, assertion vérifiée, texte recomparé, preuve ajoutée, plan `actif`, relances en attente
    /// annulées (le plan les suspend).
    pub async fn signer_plan_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        defi_id: Uuid,
        credential: &PublicKeyCredential,
    ) -> Result<PlanDto, EntDbError> {
        let v = self.signature_verifier(etab, actor, OBJET, id, defi_id, credential).await?;
        let mut tx = self.fin_tx(etab).await?;
        let p = plan_verrouille(&mut tx, etab, id).await?;
        verrou_foyer(&mut tx, etab, p.foyer_id).await?;
        if p.payeur_user_id != actor {
            return Err(EntDbError::Forbidden);
        }
        if p.etat != "propose" {
            return Err(conflit("seul un plan proposé se signe"));
        }
        let (texte, sha) = texte_courant(&mut tx, etab, &p).await?;
        if sha != v.texte_sha256 {
            return Err(conflit("le plan a changé depuis le défi : recommencez"));
        }
        let preuve = ecrire_preuve(&mut tx, etab, OBJET, id, actor, &texte, &v).await?;
        sqlx::query("UPDATE ent_fin_plan SET etat = 'actif', preuve_id = $3, signe_le = now(), etat_le = now(), etat_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(preuve)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        annuler_propositions_foyer(&mut tx, etab, p.foyer_id, actor, "plan d'apurement signé").await?;
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, Chemin::Famille, "plan.signer", id, p.foyer_id).detail("plan signé par passkey (preuve conservée)")).await?;
        evt(&mut tx, etab, EVT_PLAN_SIGNE, id, p.foyer_id, Some(actor), &[]).await?;
        let p2 = plan_verrouille(&mut tx, etab, id).await?;
        let d = plan_dto(&mut tx, etab, &p2).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Décisions sur un plan : `refus` (payeur ou comptabilité, demande ou proposition), `annulation` (comptabilité, motif),
    /// `revocation` (comptabilité, plan actif **dont la révocation a été proposée**, motif), `maintien` (comptabilité : on garde
    /// le plan malgré les échéances manquées).
    pub async fn decider_plan_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, decision: &str, motif: Option<&str>) -> Result<PlanDto, EntDbError> {
        if !matches!(decision, "refus" | "annulation" | "revocation" | "maintien") {
            return Err(invalide("décision : refus, annulation, revocation ou maintien"));
        }
        let staff = self.fin_exiger(etab, actor, role, Action::FacturationGerer).await.is_ok();
        let mut tx = self.fin_tx(etab).await?;
        let p = plan_verrouille(&mut tx, etab, id).await?;
        verrou_foyer(&mut tx, etab, p.foyer_id).await?;
        let payeur_du_plan = est_famille(role) && p.payeur_user_id == actor;
        if !(staff || (payeur_du_plan && decision == "refus")) {
            return Err(if est_famille(role) { introuvable() } else { EntDbError::Forbidden });
        }
        let motif = motif_texte(motif, !(decision == "refus" && payeur_du_plan))?;
        let (nouvel_etat, chemin) = match decision {
            "refus" => {
                if !matches!(p.etat.as_str(), "demande" | "propose") {
                    return Err(conflit("seule une demande ou une proposition se refuse"));
                }
                ("refuse", if payeur_du_plan { Chemin::Famille } else { Chemin::Finances })
            }
            "annulation" => {
                if !matches!(p.etat.as_str(), "demande" | "propose") {
                    return Err(conflit("seule une demande ou une proposition s'annule"));
                }
                ("annule", Chemin::Finances)
            }
            "revocation" => {
                if p.etat != "actif" {
                    return Err(conflit("seul un plan actif se révoque"));
                }
                if p.revocation_proposee_le.is_none() {
                    return Err(conflit("la révocation n'est possible qu'après deux échéances manquées (proposition du suivi)"));
                }
                ("revoque", Chemin::Finances)
            }
            _ => {
                if p.etat != "actif" || p.revocation_proposee_le.is_none() {
                    return Err(conflit("rien à maintenir : aucune révocation n'est proposée"));
                }
                ("actif", Chemin::Finances)
            }
        };
        if decision == "maintien" {
            sqlx::query("UPDATE ent_fin_plan SET revocation_proposee_le = NULL, motif_etat = $3, etat_par = $4, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(&motif)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        } else {
            sqlx::query("UPDATE ent_fin_plan SET etat = $3, motif_etat = $4, etat_par = $5, etat_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(id)
                .bind(nouvel_etat)
                .bind(&motif)
                .bind(actor)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser_tx(&mut tx, &acte(etab, Some(actor), role, chemin, &format!("plan.{decision}"), id, p.foyer_id).detail(motif.as_deref().unwrap_or("sans motif"))).await?;
        evt(&mut tx, etab, EVT_PLAN_ETAT, id, p.foyer_id, Some(actor), &[("etat", nouvel_etat.to_string())]).await?;
        let p2 = plan_verrouille(&mut tx, etab, id).await?;
        let d = plan_dto(&mut tx, etab, &p2).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Preuve de signature d'un plan, **recalculable** : le texte est reconstruit et comparé à l'empreinte conservée.
    pub async fn preuve_plan_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid) -> Result<PreuveSignatureDto, EntDbError> {
        let staff = self.fin_exiger(etab, actor, role, Action::FacturationLire).await.is_ok();
        let mut tx = self.fin_tx(etab).await?;
        let p: LignePlan = sqlx::query_as(&format!("SELECT {COLS_PLAN} FROM ent_fin_plan WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if !staff && p.payeur_user_id != actor {
            return Err(introuvable());
        }
        let r: (Uuid, String, String, String, DateTime<Utc>) = sqlx::query_as(
            "SELECT signataire_user_id, texte_version, texte_signe, texte_sha256, signe_le FROM ent_fin_signature_preuve
              WHERE etablissement_id = $1 AND objet_type = 'plan' AND objet_id = $2 ORDER BY signe_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (_, recalcule) = texte_courant(&mut tx, etab, &p).await?;
        Ok(PreuveSignatureDto {
            objet_type: OBJET.into(),
            objet_id: id,
            signataire_user_id: r.0,
            texte_version: r.1,
            texte_verifie: recalcule == r.3 && haché(&r.2, None) == r.3,
            texte_signe: r.2,
            texte_sha256: r.3,
            signe_le: r.4,
        })
    }

    /// Suivi des plans actifs : marque les échéances payées ou manquées d'après les sommes encaissées depuis la signature,
    /// **propose** la révocation à deux échéances manquées (jamais de révocation automatique), la retire si le payeur
    /// rattrape, et honore le plan quand tout est payé. `jour` injecté.
    pub async fn suivre_plans(&self, etab: Uuid, acteur: Option<(Uuid, &str)>, jour: NaiveDate) -> Result<BalayagePlansDto, EntDbError> {
        let ids: Vec<(Uuid,)> = {
            let mut tx = self.fin_tx(etab).await?;
            sqlx::query_as("SELECT id FROM ent_fin_plan WHERE etablissement_id = $1 AND etat = 'actif' ORDER BY cree_le")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
        };
        let (actor, role) = (acteur.map(|a| a.0), acteur.map(|a| a.1).unwrap_or("systeme"));
        let mut out = BalayagePlansDto::default();
        for (id,) in ids {
            let mut tx = self.fin_tx(etab).await?;
            let p = plan_verrouille(&mut tx, etab, id).await?;
            if p.etat != "actif" {
                continue;
            }
            verrou_foyer(&mut tx, etab, p.foyer_id).await?;
            let Some(signe) = p.signe_le else { continue };
            let (paye,): (i64,) = sqlx::query_as(
                "SELECT coalesce(sum(e.montant_centimes), 0)::BIGINT FROM ent_fac_encaissement e
                   JOIN ent_fac_facture f ON f.etablissement_id = e.etablissement_id AND f.id = e.facture_id
                  WHERE e.etablissement_id = $1 AND f.foyer_id = $2
                    AND e.encaisse_at >= (($3::date)::timestamp AT TIME ZONE 'Europe/Paris')",
            )
            .bind(etab)
            .bind(p.foyer_id)
            .bind(domain_eleve::horloge::date_paris(signe))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let rows = echeances_rows(&mut tx, etab, id).await?;
            let nouveaux = etats_echeances(&rows.iter().map(|(_, d, m, _)| (*d, *m)).collect::<Vec<_>>(), paye, jour);
            let mut manquees = 0_i64;
            let mut payees = 0_i64;
            for ((rang, _, _, ancien), nouveau) in rows.iter().zip(nouveaux.iter()) {
                let (ancien, nouveau): (&str, &str) = (ancien.as_str(), *nouveau);
                if nouveau == "payee" {
                    payees += 1;
                }
                if nouveau == "manquee" {
                    manquees += 1;
                }
                if ancien != nouveau && ancien != "payee" {
                    sqlx::query("UPDATE ent_fin_plan_echeance SET etat = $4 WHERE etablissement_id = $1 AND plan_id = $2 AND rang = $3")
                        .bind(etab)
                        .bind(id)
                        .bind(rang)
                        .bind(nouveau)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    match nouveau {
                        "payee" => out.echeances_payees += 1,
                        "manquee" => out.echeances_manquees += 1,
                        _ => {}
                    }
                }
            }
            if payees as usize == rows.len() {
                sqlx::query("UPDATE ent_fin_plan SET etat = 'honore', etat_le = now(), revocation_proposee_le = NULL WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                journaliser_tx(&mut tx, &acte(etab, actor, role, Chemin::Systeme, "plan.honorer", id, p.foyer_id)).await?;
                evt(&mut tx, etab, EVT_PLAN_ETAT, id, p.foyer_id, actor, &[("etat", "honore".to_string())]).await?;
                out.plans_honores += 1;
            } else if manquees >= MANQUEES_POUR_REVOCATION && p.revocation_proposee_le.is_none() {
                sqlx::query("UPDATE ent_fin_plan SET revocation_proposee_le = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(jour)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                journaliser_tx(&mut tx, &acte(etab, actor, role, Chemin::Systeme, "plan.proposer_revocation", id, p.foyer_id).detail("deux échéances manquées : décision humaine requise")).await?;
                evt(&mut tx, etab, EVT_PLAN_REVOCATION_PROPOSEE, id, p.foyer_id, actor, &[]).await?;
                out.revocations_proposees += 1;
            } else if manquees < MANQUEES_POUR_REVOCATION && p.revocation_proposee_le.is_some() {
                // Le payeur a rattrapé son retard : la proposition de révocation tombe.
                sqlx::query("UPDATE ent_fin_plan SET revocation_proposee_le = NULL WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(out)
    }

    pub async fn suivre_plans_for_actor(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<BalayagePlansDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        self.suivre_plans(etab, Some((actor, role)), aujourd_hui()).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn echeancier_parts_egales_derniere_absorbe_le_reste() {
        let e = echeancier(10_000, 3, d(2027, 1, 15)).unwrap();
        assert_eq!(e.iter().map(|x| x.2).collect::<Vec<_>>(), vec![3_333, 3_333, 3_334]);
        assert_eq!(e.iter().map(|x| x.2).sum::<i64>(), 10_000);
        assert_eq!(e[1].1, d(2027, 2, 15));
        assert_eq!(e[2].1, d(2027, 3, 15));
        // Fin de mois : le 31 janvier + 1 mois = 28 février.
        assert_eq!(echeancier(300, 2, d(2027, 1, 31)).unwrap()[1].1, d(2027, 2, 28));
    }

    #[test]
    fn echeancier_refuse_les_valeurs_incoherentes() {
        assert!(echeancier(10_000, 1, d(2027, 1, 1)).is_err());
        assert!(echeancier(10_000, 37, d(2027, 1, 1)).is_err());
        assert!(echeancier(1, 2, d(2027, 1, 1)).is_err());
    }

    #[test]
    fn texte_du_plan_est_deterministe_sans_frais() {
        let e = echeancier(9_000, 3, d(2027, 1, 15)).unwrap();
        let a = texte_plan(Uuid::nil(), "Foyer Potter", 9_000, &e);
        assert_eq!(a, texte_plan(Uuid::nil(), "Foyer Potter", 9_000, &e));
        assert!(a.contains("90,00 €") && a.contains("15/01/2027") && a.contains("Aucun frais"));
        assert_ne!(haché(&a, None), haché(&texte_plan(Uuid::nil(), "Foyer Potter", 9_001, &e), None));
    }

    #[test]
    fn etats_des_echeances_selon_le_cumul_paye() {
        let l = [(d(2027, 1, 15), 100), (d(2027, 2, 15), 100), (d(2027, 3, 15), 100)];
        assert_eq!(etats_echeances(&l, 0, d(2027, 1, 10)), vec!["a_venir"; 3]);
        assert_eq!(etats_echeances(&l, 0, d(2027, 3, 20)), vec!["manquee"; 3]);
        assert_eq!(etats_echeances(&l, 100, d(2027, 2, 20)), vec!["payee", "manquee", "a_venir"]);
        assert_eq!(etats_echeances(&l, 300, d(2027, 3, 20)), vec!["payee"; 3]);
        // Un paiement partiel ne couvre pas l'échéance suivante : cumul strict.
        assert_eq!(etats_echeances(&l, 150, d(2027, 2, 20)), vec!["payee", "manquee", "a_venir"]);
    }
}
