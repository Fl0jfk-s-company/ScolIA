//! Domaine Notifications unifié (socle 2, lot S2-8, D0 / PLT-05).
//!
//! **Chaîne.** Un fait métier (événement de l'outbox, S2-0) ou une action
//! explicite (campagne, rappel de rendez-vous) produit :
//!
//! 1. une notification **dans l'ENT** (`ent_notification`, toujours, non
//!    désactivable) ;
//! 2. des **envois** par canal e-mail / SMS / push (`ent_notification_envoi`),
//!    planifiés selon les **préférences** de la personne : canal choisi, résumé
//!    quotidien (regroupement), heures calmes (fuseau de l'établissement).
//!
//! Les envois sont ensuite expédiés par l'[`Expediteur`] (boucle tokio ou appel
//! direct en test). L'effet externe est **hors** de la transaction du
//! consommateur d'événements : un consommateur reste rejouable, et un rejeu ne
//! renvoie rien (clé de dédoublonnage unique par destinataire et canal).
//!
//! **Garanties.**
//! - *Idempotence* : `UNIQUE (établissement, destinataire, canal, cle_dedup)` ;
//!   un envoi est « réclamé » (`en_attente` → `envoi`) par `FOR UPDATE SKIP LOCKED`,
//!   donc deux expéditeurs ne traitent jamais la même ligne. Un plantage entre
//!   la réclamation et le résultat laisse la ligne en `envoi` : elle passe en
//!   `echec` (motif `interrompu`) après un délai, jamais renvoyée automatiquement
//!   (au plus une fois : un SMS a un coût et ne se rattrape pas).
//! - *Droits relus à l'envoi* : un lien suspendu entre-temps annule l'envoi.
//! - *Plafonds SMS* (par personne et par jour, par établissement et par jour) :
//!   emplacement réservé sous verrou avant l'appel au fournisseur ; au plus
//!   les plafonds, jamais au-delà, même avec plusieurs expéditeurs.
//! - *SMS* : désactivé par défaut (consentement explicite), jamais regroupé.

use crate::ntf::retours::{garder_envoi, EnvoiAGarder, Garde};
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, Duration, NaiveDateTime, NaiveTime, Utc};
use ent_auth::Action;
use ent_mail::{MailSendStatus, MailService, OutgoingMail};
use ent_push::{OutgoingPush, PushPlatform, PushSendStatus, PushService};
use ent_sms::{OutgoingSms, SmsSendStatus, SmsService};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, PgPool};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use uuid::Uuid;
use crate::tenant_tx::TenantTx;

pub(crate) fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("notifications", err))
}

pub const CANAUX: [&str; 3] = ["email", "sms", "push"];

/// Heure d'envoi des résumés quotidiens (fuseau de l'établissement), en minutes.
pub const HEURE_RESUME_MIN: u16 = 7 * 60 + 30;

/// Longueur maximale d'un SMS composé (3 segments de 7 bits).
const SMS_MAX: usize = 306;

// ---------------------------------------------------------------------------
// Préférences et plafonds (valeurs et règles pures)
// ---------------------------------------------------------------------------

/// Préférences de notification d'une personne dans un établissement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preferences {
    pub email: bool,
    pub sms: bool,
    pub push: bool,
    /// `immediat` ou `quotidien` (résumé unique, e-mail et push seulement).
    pub resume: String,
    /// Heures calmes, en minutes depuis minuit (fuseau de l'établissement).
    pub calme_debut: Option<u16>,
    pub calme_fin: Option<u16>,
}

impl Default for Preferences {
    /// Défauts : e-mail et push actifs, **SMS désactivé** (consentement explicite).
    fn default() -> Self {
        Self {
            email: true,
            sms: false,
            push: true,
            resume: "immediat".into(),
            calme_debut: None,
            calme_fin: None,
        }
    }
}

impl Preferences {
    pub fn valider(&self) -> Result<(), EntDbError> {
        if !matches!(self.resume.as_str(), "immediat" | "quotidien") {
            return Err(EntDbError::SaisieInvalide("mode de résumé inconnu"));
        }
        match (self.calme_debut, self.calme_fin) {
            (None, None) => {}
            (Some(d), Some(f)) if d < 1440 && f < 1440 && d != f => {}
            _ => return Err(EntDbError::SaisieInvalide("heures calmes invalides")),
        }
        Ok(())
    }

    pub fn canal_actif(&self, canal: &str) -> bool {
        match canal {
            "email" => self.email,
            "sms" => self.sms,
            "push" => self.push,
            _ => false,
        }
    }
}

/// Plafonds anti-abus d'un établissement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plafonds {
    pub sms_par_jour: i32,
    pub sms_par_personne_jour: i32,
    pub sms_par_campagne: i32,
    pub campagnes_par_jour: i32,
}

impl Default for Plafonds {
    fn default() -> Self {
        Self {
            sms_par_jour: 200,
            sms_par_personne_jour: 3,
            sms_par_campagne: 300,
            campagnes_par_jour: 5,
        }
    }
}

/// `minute` (0..1440) est-elle dans la plage `[debut, fin)` (qui peut passer minuit) ?
pub fn dans_plage(minute: u16, debut: u16, fin: u16) -> bool {
    if debut < fin {
        debut <= minute && minute < fin
    } else {
        minute >= debut || minute < fin
    }
}

fn minute_du_jour(t: NaiveDateTime) -> u16 {
    use chrono::Timelike;
    (t.hour() * 60 + t.minute()) as u16
}

fn a_minute(date: chrono::NaiveDate, minute: u16) -> NaiveDateTime {
    date.and_time(
        NaiveTime::from_hms_opt(u32::from(minute / 60), u32::from(minute % 60), 0)
            .expect("minute valide"),
    )
}

/// Instant local (fuseau de l'établissement) auquel un envoi doit partir : résumé quotidien
/// pour un message regroupable, puis report hors des heures calmes.
pub fn echeance_locale(
    pref: &Preferences,
    canal: &str,
    regroupable: bool,
    local: NaiveDateTime,
) -> NaiveDateTime {
    let mut t = local;
    if regroupable && pref.resume == "quotidien" && canal != "sms" {
        let cible = a_minute(local.date(), HEURE_RESUME_MIN);
        t = if local < cible {
            cible
        } else {
            a_minute(local.date() + Duration::days(1), HEURE_RESUME_MIN)
        };
    }
    if let (Some(d), Some(f)) = (pref.calme_debut, pref.calme_fin) {
        if dans_plage(minute_du_jour(t), d, f) {
            let mut fin = a_minute(t.date(), f);
            if fin <= t {
                fin = a_minute(t.date() + Duration::days(1), f);
            }
            t = fin;
        }
    }
    t
}

/// Canaux réellement utilisables : voulus, choisis par la personne et joignables.
pub fn canaux_disponibles(
    pref: &Preferences,
    voulus: &[&str],
    a_email: bool,
    a_telephone: bool,
    a_push: bool,
) -> Vec<&'static str> {
    CANAUX
        .into_iter()
        .filter(|c| voulus.contains(c) && pref.canal_actif(c))
        .filter(|c| match *c {
            "email" => a_email,
            "sms" => a_telephone,
            "push" => a_push,
            _ => false,
        })
        .collect()
}

fn sms_texte(titre: &str, corps: &str) -> String {
    let t = format!("{titre} : {corps}");
    if t.chars().count() > SMS_MAX {
        t.chars().take(SMS_MAX - 1).collect::<String>() + "…"
    } else {
        t
    }
}

// ---------------------------------------------------------------------------
// Lecture / écriture des préférences et des plafonds
// ---------------------------------------------------------------------------

type LignePref = (bool, bool, bool, String, Option<i16>, Option<i16>);

fn pref_depuis(l: LignePref) -> Preferences {
    Preferences {
        email: l.0,
        sms: l.1,
        push: l.2,
        resume: l.3,
        calme_debut: l.4.map(|v| v as u16),
        calme_fin: l.5.map(|v| v as u16),
    }
}

pub(crate) async fn preferences_de(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Preferences, EntDbError> {
    let l: Option<LignePref> = sqlx::query_as(
        "SELECT canal_email, canal_sms, canal_push, resume, calme_debut, calme_fin
           FROM ent_preference_notification
          WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.map(pref_depuis).unwrap_or_default())
}

pub(crate) async fn plafonds_de(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Plafonds, EntDbError> {
    let l: Option<(i32, i32, i32, i32)> = sqlx::query_as(
        "SELECT sms_par_jour, sms_par_personne_jour, sms_par_campagne, campagnes_par_jour
           FROM ent_notification_plafond WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.map(|l| Plafonds {
        sms_par_jour: l.0,
        sms_par_personne_jour: l.1,
        sms_par_campagne: l.2,
        campagnes_par_jour: l.3,
    })
    .unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Planification des envois
// ---------------------------------------------------------------------------

/// Un message à distribuer à une personne (tous canaux confondus).
pub(crate) struct EnvoiAPlanifier<'a> {
    pub etablissement_id: Uuid,
    pub user_id: Uuid,
    pub kind: &'a str,
    pub titre: &'a str,
    pub corps: &'a str,
    pub eleve_id: Option<Uuid>,
    pub notification_id: Option<Uuid>,
    pub source_type: &'static str,
    pub source_id: Uuid,
    pub cle_dedup: String,
    pub droit_requis: Option<&'static str>,
    pub regroupable: bool,
    /// Canaux voulus par l'émetteur (campagne : sa sélection ; événement : tous).
    pub canaux_voulus: &'a [&'a str],
}

/// Contacts d'une personne dans un établissement (membre uniquement).
pub(crate) struct Contacts {
    pub email: Option<String>,
    pub telephone: Option<String>,
    pub push: bool,
}

pub(crate) async fn contacts_de(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Option<Contacts>, EntDbError> {
    let l: Option<(String, Option<String>)> = sqlx::query_as(
        "SELECT u.email, u.telephone
           FROM ent_user u
           JOIN ent_membership m ON m.user_id = u.id AND m.etablissement_id = $1
          WHERE u.id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((email, tel)) = l else {
        return Ok(None);
    };
    let push: Option<(i32,)> = sqlx::query_as(
        "SELECT 1 FROM ent_push_device
          WHERE etablissement_id = $1 AND user_id = $2 AND revoked_at IS NULL
            AND ent_push_actif(revoked_at, session_id, last_seen_at, user_id, etablissement_id) LIMIT 1",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Some(Contacts {
        email: Some(email).filter(|e| !e.trim().is_empty()),
        telephone: tel.filter(|t| !ent_sms::normalize_phone(t).is_empty()),
        push: push.is_some(),
    }))
}

/// Contacts à retenir pour une nature d'envoi. Alerte d'astreinte : le SMS part au « téléphone de service » saisi sur la
/// semaine en cours de la personne, à défaut au numéro de son compte.
pub(crate) async fn contacts_envoi(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    kind: &str,
) -> Result<Option<Contacts>, EntDbError> {
    let Some(mut contacts) = contacts_de(conn, etab, user).await? else {
        return Ok(None);
    };
    if kind == crate::materiel_astreinte::KIND_ALERTE {
        let service: Option<String> = sqlx::query_scalar(
            "SELECT s.telephone_service FROM ent_astreinte_semaine s
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE s.etablissement_id = $1 AND p.user_id = $2 AND s.annulee_le IS NULL
                AND ent_aujourdhui_etab($1) BETWEEN s.debut AND s.fin AND s.telephone_service IS NOT NULL",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(t) = service.filter(|t| !ent_sms::normalize_phone(t).is_empty()) {
            contacts.telephone = Some(t);
        }
    }
    Ok(Some(contacts))
}

/// Natures assez importantes pour un SMS de repli (EQ079) : cours annulé, convocation, document à signer.
pub(crate) fn important_pour_repli_sms(kind: &str) -> bool {
    kind.contains("convocation")
        || kind.starts_with("edt_annulation")
        || kind == "examens.epreuve_annulee"
        || kind == "documents.signature_rappel"
}

/// Planifie les envois d'un message selon les préférences de la personne.
/// Retourne le nombre d'envois nouvellement créés (0 si déjà planifiés).
pub(crate) async fn planifier_envois(
    conn: &mut PgConnection,
    e: &EnvoiAPlanifier<'_>,
    maintenant: DateTime<Utc>,
) -> Result<usize, EntDbError> {
    let Some(contacts) = contacts_envoi(conn, e.etablissement_id, e.user_id, e.kind).await? else {
        return Ok(0);
    };
    let (pref, we) =
        crate::notification_reglages::pour_nature(conn, e.etablissement_id, e.user_id, e.kind).await?;
    let mut canaux = canaux_disponibles(
        &pref,
        e.canaux_voulus,
        contacts.email.is_some(),
        contacts.telephone.is_some(),
        contacts.push,
    );
    // EQ079 : la personne qui n'a choisi que le SMS reçoit tout de même un avis neutre pour l'important.
    let repli_sms = canaux.is_empty()
        && important_pour_repli_sms(e.kind)
        && contacts.telephone.is_some()
        && pref.canal_actif("sms")
        && !pref.canal_actif("email")
        && !pref.canal_actif("push")
        && crate::structure_etab::structure::booleen(conn, e.etablissement_id, "notifications.sms_repli").await?;
    if repli_sms {
        canaux = vec!["sms"];
    }
    let (titre, corps) = if repli_sms {
        ("ScolIA", "Un message important vous attend dans ScolIA.")
    } else {
        (e.titre, e.corps)
    };
    // Socle 8 N0b (E8) : heures locales dans le fuseau de l'établissement (Europe/Paris par
    // défaut), plus en dur : résumé à 7 h 30 et heures calmes sont ceux de l'établissement.
    let (fuseau, local): (String, NaiveDateTime) = sqlx::query_as(
        "SELECT f.fuseau, ($2::timestamptz AT TIME ZONE f.fuseau)
           FROM (SELECT COALESCE(
                    (SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1),
                    'Europe/Paris') AS fuseau) f",
    )
    .bind(e.etablissement_id)
    .bind(maintenant)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    // Heures calmes de l'établissement, seulement s'il a demandé à les appliquer à tous les envois.
    let calme = if !crate::notification_reglages::jamais_retardee(e.kind)
        && crate::ntf::reglages::registre_notifications(conn, e.etablissement_id)
            .await
            .map_err(db)?
            .get("notifications.calme_tous_avis")
            .and_then(|v| v.as_bool())
            == Some(true)
    {
        Some(crate::ntf::reglages::lire_parametre(conn, e.etablissement_id).await.map_err(db)?.calme)
    } else {
        None
    };
    // EQ058 : un personnel en absence validée n'est pas dérangé ; l'e-mail attend son retour, rien d'urgent n'est retenu.
    let retour: Option<NaiveDateTime> = if !crate::notification_reglages::jamais_retardee(e.kind)
        && !e.kind.starts_with("absence_personnel.")
        && !e.kind.starts_with("paie.")
        && crate::structure_etab::structure::booleen(conn, e.etablissement_id, "notifications.silence_absents").await?
    {
        sqlx::query_scalar(
            "SELECT max(a.fin) AT TIME ZONE $3
               FROM ent_absp_absence a
               JOIN ent_agent g ON g.etablissement_id = a.etablissement_id AND g.id = a.agent_id
               JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE a.etablissement_id = $1 AND p.user_id = $2 AND a.cause = 'rh'
                AND a.etat IN ('validee', 'prise_en_compte', 'traitee') AND a.debut <= $4 AND a.fin > $4",
        )
        .bind(e.etablissement_id)
        .bind(e.user_id)
        .bind(&fuseau)
        .bind(maintenant)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?
    } else {
        None
    };
    if retour.is_some() {
        canaux.retain(|c| *c == "email");
    }
    let mut crees = 0usize;
    for canal in canaux {
        let regroupable = e.regroupable && canal != "sms";
        let mut cible =
            crate::notification_reglages::echeance_avec_we(&pref, we, canal, regroupable, local);
        if let Some(c) = calme {
            cible = crate::notification_reglages::hors_des_deux_calmes(&pref, we, canal, cible, c);
        }
        if let Some(r) = retour {
            cible = cible.max(r);
        }
        let r = sqlx::query(
            "INSERT INTO ent_notification_envoi
                (id, etablissement_id, destinataire_user_id, canal, kind, titre, corps, eleve_id,
                 notification_id, source_type, source_id, cle_dedup, droit_requis, regroupable,
                 planifie_pour)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,
                     CASE WHEN $15::timestamp = $16::timestamp THEN $17::timestamptz
                          ELSE $15::timestamp AT TIME ZONE $18 END)
             ON CONFLICT (etablissement_id, destinataire_user_id, canal, cle_dedup) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(e.etablissement_id)
        .bind(e.user_id)
        .bind(canal)
        .bind(e.kind)
        .bind(titre)
        .bind(corps)
        .bind(e.eleve_id)
        .bind(e.notification_id)
        .bind(e.source_type)
        .bind(e.source_id)
        .bind(&e.cle_dedup)
        .bind(e.droit_requis)
        .bind(regroupable)
        .bind(cible)
        .bind(local)
        .bind(maintenant)
        .bind(&fuseau)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        crees += r.rows_affected() as usize;
    }
    Ok(crees)
}

/// Alerte de sûreté (socle 14) : un **push immédiat**, quelles que soient les préférences et les heures calmes de la
/// personne (un avis de mise en sûreté différé ou coupé ne sert à rien). Seul appelant : `accueil_ac4`. Sans appareil
/// joignable, rien n'est écrit. L'avis de l'ENT, lui, passe par [`notifier_personne`].
pub(crate) async fn planifier_push_immediat(
    conn: &mut PgConnection,
    etablissement_id: Uuid,
    user_id: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
    cle_dedup: &str,
    source_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    let Some(contacts) = contacts_envoi(conn, etablissement_id, user_id, kind).await? else {
        return Ok(false);
    };
    if !contacts.push {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO ent_notification_envoi
            (id, etablissement_id, destinataire_user_id, canal, kind, titre, corps, source_type, source_id, cle_dedup,
             regroupable, planifie_pour)
         VALUES ($1,$2,$3,'push',$4,$5,$6,'systeme',$7,$8,false,$9)
         ON CONFLICT (etablissement_id, destinataire_user_id, canal, cle_dedup)
         DO UPDATE SET planifie_pour = LEAST(ent_notification_envoi.planifie_pour, EXCLUDED.planifie_pour)",
    )
    .bind(Uuid::new_v4())
    .bind(etablissement_id)
    .bind(user_id)
    .bind(kind)
    .bind(titre)
    .bind(corps)
    .bind(source_id)
    .bind(cle_dedup)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(true)
}

/// Notification complète d'une personne : dans l'ENT (toujours, idempotente sur
/// `source_event_id`) puis envois externes planifiés selon ses préférences.
pub(crate) async fn notifier_personne(
    conn: &mut PgConnection,
    e: EnvoiAPlanifier<'_>,
    source_event_id: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<usize, EntDbError> {
    notifier_personne_selon(conn, e, source_event_id, maintenant, false).await
}

/// Comme [`notifier_personne`] ; avec `maj_corps` (avis **regroupé**), si l'avis existe déjà (même `source_event_id`), son
/// texte est mis à jour au lieu de rester figé sur le premier événement du groupe :
/// - **dans l'ENT** (suites 3, F1, D-069) : quand le texte change (le nombre d'élèves a augmenté), l'avis est remis à
///   **non lu** (`lu_le = NULL`). Le lire une fois ne doit pas cacher qu'un autre élève s'est ajouté dans la même minute ;
///   un avis relu à l'identique (même texte) reste lu ;
/// - **envoi externe** (F2) : le texte n'est mis à jour que tant que l'envoi est `en_attente`. Un envoi déjà parti
///   (`envoye` et tout autre statut) n'est **jamais réécrit** (on ne falsifie pas un message remis) et aucun avis
///   rectificatif n'est émis : l'avis de l'ENT, lui, porte le nombre à jour et repasse non lu.
pub(crate) async fn notifier_personne_selon(
    conn: &mut PgConnection,
    mut e: EnvoiAPlanifier<'_>,
    source_event_id: Uuid,
    maintenant: DateTime<Utc>,
    maj_corps: bool,
) -> Result<usize, EntDbError> {
    let conflit = if maj_corps {
        "ON CONFLICT (source_event_id, destinataire_user_id, kind) DO UPDATE SET corps = EXCLUDED.corps, lu_le = NULL \
          WHERE ent_notification.corps IS DISTINCT FROM EXCLUDED.corps"
    } else {
        "ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING"
    };
    let notif: Option<(Uuid,)> = sqlx::query_as(&format!(
        "INSERT INTO ent_notification
            (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps,
             source_event_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         {conflit}
         RETURNING id"
    ))
    .bind(Uuid::new_v4())
    .bind(e.etablissement_id)
    .bind(e.user_id)
    .bind(e.eleve_id)
    .bind(e.kind)
    .bind(e.titre)
    .bind(e.corps)
    .bind(source_event_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if maj_corps {
        // L'envoi externe de la même clé, tant qu'il n'est pas parti, porte lui aussi le nombre à jour.
        sqlx::query(
            "UPDATE ent_notification_envoi SET corps = $4 \
              WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND cle_dedup = $3 \
                AND statut = 'en_attente' AND corps IS DISTINCT FROM $4",
        )
        .bind(e.etablissement_id)
        .bind(e.user_id)
        .bind(&e.cle_dedup)
        .bind(e.corps)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    e.notification_id = notif.map(|n| n.0);
    planifier_envois(conn, &e, maintenant).await
}

/// Socle 8 N3 : notification dans l'ENT puis envois externes **aux instants décidés par la brique** (heures
/// calmes, résumé, préférences : `ntf::temps`). Les préférences de l'ancien moteur ne sont pas relues ici ;
/// seule la joignabilité du compte l'est (adresse, numéro, appareil). Idempotent (clés de dédoublonnage).
pub(crate) async fn notifier_personne_cibles(
    conn: &mut PgConnection,
    mut e: EnvoiAPlanifier<'_>,
    source_event_id: Uuid,
    cibles: &[(String, DateTime<Utc>, bool)],
) -> Result<usize, EntDbError> {
    let notif: Option<(Uuid,)> = sqlx::query_as(
        "INSERT INTO ent_notification
            (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING
         RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(e.etablissement_id)
    .bind(e.user_id)
    .bind(e.eleve_id)
    .bind(e.kind)
    .bind(e.titre)
    .bind(e.corps)
    .bind(source_event_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    e.notification_id = notif.map(|n| n.0);
    let Some(contacts) = contacts_envoi(conn, e.etablissement_id, e.user_id, e.kind).await? else {
        return Ok(0);
    };
    let mut crees = 0usize;
    for (canal, quand, regroupable) in cibles {
        let joignable = match canal.as_str() {
            "email" => contacts.email.is_some(),
            "sms" => contacts.telephone.is_some(),
            "push" => contacts.push,
            _ => false,
        };
        if !joignable {
            continue;
        }
        let r = sqlx::query(
            "INSERT INTO ent_notification_envoi
                (id, etablissement_id, destinataire_user_id, canal, kind, titre, corps, eleve_id,
                 notification_id, source_type, source_id, cle_dedup, droit_requis, regroupable, planifie_pour)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15)
             ON CONFLICT (etablissement_id, destinataire_user_id, canal, cle_dedup) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(e.etablissement_id)
        .bind(e.user_id)
        .bind(canal)
        .bind(e.kind)
        .bind(e.titre)
        .bind(e.corps)
        .bind(e.eleve_id)
        .bind(e.notification_id)
        .bind(e.source_type)
        .bind(e.source_id)
        .bind(&e.cle_dedup)
        .bind(e.droit_requis)
        .bind(*regroupable && canal != "sms")
        .bind(quand)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        crees += r.rows_affected() as usize;
    }
    Ok(crees)
}

// ---------------------------------------------------------------------------
// API de service (préférences, plafonds, traçabilité)
// ---------------------------------------------------------------------------

/// Envoi tel que vu par la personne ou l'administrateur (sans adresse ni numéro).
#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct EnvoiVu {
    pub id: Uuid,
    pub canal: String,
    pub kind: String,
    pub titre: String,
    pub statut: String,
    pub motif: Option<String>,
    pub source_type: String,
    pub source_id: Uuid,
    pub planifie_pour: DateTime<Utc>,
    pub traite_le: Option<DateTime<Utc>>,
}

const COLONNES_ENVOI_VU: &str =
    "id, canal, kind, titre, statut, motif, source_type, source_id, planifie_pour, traite_le";

/// Communications de masse (annonce, campagne) : SMS, push **et e-mail** sans contenu (M0a D4,
/// M0b D27) ; le texte complet reste dans l'ENT, derrière l'authentification : une boîte e-mail
/// partagée ou un téléphone verrouillé ne laisse rien lire. Les formulaires, autorisations et
/// consentements (socle 18, FD-08, R-FC37) en font partie : le titre (« Consentement suivi
/// psychologique ») ne quitte jamais l'ENT.
pub(crate) fn canal_externe_neutre(kind: &str) -> bool {
    // `internat_retour_demande` (contre-revue I4 suites 2, M2) : le titre de sortie est saisi librement et peut nommer un
    // élève ; l'avis externe reste neutre, le détail est dans l'ENT.
    // Finances des familles (`fin.facture`, `fin.rejet`, `fin.recu`, `fin.relance`…) : montants, dettes et rejets de
    // prélèvement ne s'affichent ni sur un écran verrouillé ni dans une boîte partagée ; le détail se lit dans l'ENT.
    // `internat_sortie_…` : accords et rappels des sorties d'internat (titre saisi librement) : détail dans l'ENT.
    kind.starts_with("fin.")
        || kind.starts_with("paiements.")
        || kind.starts_with("internat_sortie_")
        || matches!(
            kind,
            "campagne" | "annonce" | "messagerie_famille" | "messagerie_collegue" | "messagerie_classe" | "regle_revision" | "bilan_cycle" | "messagerie_courriel" | "formulaire" | "internat_retour_demande" | "inclusion_accueil" | "inclusion_accueil_fin" | "session_message" | "session_annulee"
        )
}
/// Écran que l'appli ouvre au toucher d'un push (`cible`) : la messagerie pour les messages, les fils de classe pour les leurs, sinon « Mes notifications ».
/// Aucune donnée personnelle : seulement un nom d'écran (objet JSON de textes, exigé par FCM).
pub(crate) fn donnees_ouverture_push(kind: &str) -> String {
    let cible = match kind {
        "messagerie_classe" => "fils_classe",
        k if k.starts_with("messagerie") => "messagerie",
        _ => "notifications",
    };
    format!("{{\"cible\":\"{cible}\"}}")
}
const SUJET_NEUTRE_EMAIL: &str = "Message de l'établissement";
const TEXTE_NEUTRE_EMAIL: &str =
    "Un nouveau message de l'établissement est disponible dans ScolIA. Connectez-vous pour le lire.";
const TITRE_NEUTRE_PUSH: &str = "Message de l'établissement";
const TEXTE_NEUTRE_PUSH: &str = "Nouveau message — ouvrez ScolIA pour le lire.";
const TEXTE_NEUTRE_SMS: &str = "ScolIA : nouveau message de l'établissement. Connectez-vous pour le lire.";

impl PgEnt {
    /// Préférences de la personne connectée (défauts si jamais enregistrées).
    pub async fn mes_preferences_notification(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
    ) -> Result<Preferences, EntDbError> {
        let mut c = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        preferences_de(&mut c, etablissement_id, user_id).await
    }

    /// Enregistre les préférences de la personne connectée (jamais celles d'une autre).
    pub async fn definir_preferences_notification(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        pref: Preferences,
    ) -> Result<Preferences, EntDbError> {
        pref.valider()?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        // La personne doit être membre de l'établissement de sa session.
        let membre: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if membre.is_none() {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query(
            "INSERT INTO ent_preference_notification
                (etablissement_id, user_id, canal_email, canal_sms, canal_push, resume,
                 calme_debut, calme_fin, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8, now())
             ON CONFLICT (etablissement_id, user_id) DO UPDATE SET
                canal_email = EXCLUDED.canal_email, canal_sms = EXCLUDED.canal_sms,
                canal_push = EXCLUDED.canal_push, resume = EXCLUDED.resume,
                calme_debut = EXCLUDED.calme_debut, calme_fin = EXCLUDED.calme_fin,
                updated_at = now()",
        )
        .bind(etablissement_id)
        .bind(user_id)
        .bind(pref.email)
        .bind(pref.sms)
        .bind(pref.push)
        .bind(&pref.resume)
        .bind(pref.calme_debut.map(|v| v as i16))
        .bind(pref.calme_fin.map(|v| v as i16))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Socle 8 N3 : l'ancien réglage est reflété dans les préférences de la brique (une seule vérité).
        crate::ntf::reglages::refleter_ancien_reglage(&mut tx, etablissement_id, user_id, &pref, Utc::now())
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(pref)
    }

    /// Mes envois récents (traçabilité côté personne : sans adresse ni numéro).
    pub async fn mes_envois_notification(
        &self,
        etablissement_id: Uuid,
        user_id: Uuid,
        limite: i64,
    ) -> Result<Vec<EnvoiVu>, EntDbError> {
        sqlx::query_as(&format!(
            "SELECT {COLONNES_ENVOI_VU} FROM ent_notification_envoi
              WHERE etablissement_id = $1 AND destinataire_user_id = $2
              ORDER BY created_at DESC LIMIT $3"
        ))
        .bind(etablissement_id)
        .bind(user_id)
        .bind(limite.clamp(1, 200))
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await
        .map_err(db)
    }

    /// Plafonds de l'établissement (lecture : `notifications.gerer`).
    pub async fn plafonds_notification_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Plafonds, EntDbError> {
        self.exiger_action_etab(etablissement_id, acteur, role, Action::NotificationsGerer)
            .await?;
        let mut c = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        plafonds_de(&mut c, etablissement_id).await
    }

    pub async fn definir_plafonds_notification(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        p: Plafonds,
    ) -> Result<Plafonds, EntDbError> {
        self.exiger_action_etab(etablissement_id, acteur, role, Action::NotificationsGerer)
            .await?;
        if [p.sms_par_jour, p.sms_par_personne_jour, p.sms_par_campagne, p.campagnes_par_jour]
            .iter()
            .any(|v| !(0..=100_000).contains(v))
        {
            return Err(EntDbError::SaisieInvalide("plafond hors limites"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await?;
        sqlx::query(
            "INSERT INTO ent_notification_plafond
                (etablissement_id, sms_par_jour, sms_par_personne_jour, sms_par_campagne,
                 campagnes_par_jour, updated_by, updated_at)
             VALUES ($1,$2,$3,$4,$5,$6, now())
             ON CONFLICT (etablissement_id) DO UPDATE SET
                sms_par_jour = EXCLUDED.sms_par_jour,
                sms_par_personne_jour = EXCLUDED.sms_par_personne_jour,
                sms_par_campagne = EXCLUDED.sms_par_campagne,
                campagnes_par_jour = EXCLUDED.campagnes_par_jour,
                updated_by = EXCLUDED.updated_by, updated_at = now()",
        )
        .bind(etablissement_id)
        .bind(p.sms_par_jour)
        .bind(p.sms_par_personne_jour)
        .bind(p.sms_par_campagne)
        .bind(p.campagnes_par_jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(p)
    }

    /// Envois d'une source (campagne, rendez-vous…) — traçabilité pour l'émetteur
    /// ou pour `notifications.gerer`. Sans adresse ni numéro.
    pub async fn envois_de_source_for_actor(
        &self,
        etablissement_id: Uuid,
        acteur: Uuid,
        role: &str,
        source_type: &str,
        source_id: Uuid,
    ) -> Result<Vec<EnvoiVu>, EntDbError> {
        self.exiger_action_etab(etablissement_id, acteur, role, Action::NotificationsGerer)
            .await?;
        sqlx::query_as(&format!(
            "SELECT {COLONNES_ENVOI_VU} FROM ent_notification_envoi
              WHERE etablissement_id = $1 AND source_type = $2 AND source_id = $3
              ORDER BY created_at LIMIT 1000"
        ))
        .bind(etablissement_id)
        .bind(source_type)
        .bind(source_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await
        .map_err(db)
    }

    /// Synthèse par statut des envois d'une source (campagne).
    pub async fn bilan_envois_source(
        &self,
        etablissement_id: Uuid,
        source_type: &str,
        source_id: Uuid,
    ) -> Result<Vec<(String, String, i64)>, EntDbError> {
        sqlx::query_as(
            "SELECT canal, statut, count(*) FROM ent_notification_envoi
              WHERE etablissement_id = $1 AND source_type = $2 AND source_id = $3
              GROUP BY canal, statut ORDER BY canal, statut",
        )
        .bind(etablissement_id)
        .bind(source_type)
        .bind(source_id)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etablissement_id).await?)
        .await
        .map_err(db)
    }

    /// Expéditeur des envois planifiés, branché sur les services de l'ENT
    /// (e-mail, SMS, push : simulés par défaut, réels seulement si configurés).
    pub fn expediteur(&self, config: ConfigExpedition) -> Expediteur {
        Expediteur::nouveau(
            self.pool().clone(),
            self.mailer().clone(),
            self.sms().clone(),
            self.push().clone(),
            config,
        )
    }
}

// ---------------------------------------------------------------------------
// Expéditeur
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ConfigExpedition {
    pub taille_lot: i64,
    /// Une ligne `envoi` plus ancienne que ce délai est déclarée interrompue.
    pub perime_apres: std::time::Duration,
    pub intervalle: std::time::Duration,
    /// Restreint l'expédition à un établissement (tests, rattrapage ciblé).
    pub etablissement: Option<Uuid>,
    /// Attente maximale, côté base, du contrôle d'existence d'**un** message (une annulation en cours le verrouille).
    /// Au-delà, l'avis est **remis en attente** pour le passage suivant : une annulation qui traîne n'interrompt pas le lot.
    /// L'attente **cumulée de tout le lot** est en outre bornée par `perime_apres` (voir [`BudgetVerrou`]).
    pub attente_verrou: std::time::Duration,
}

impl Default for ConfigExpedition {
    fn default() -> Self {
        Self {
            taille_lot: 100,
            perime_apres: std::time::Duration::from_secs(15 * 60),
            intervalle: std::time::Duration::from_secs(5),
            etablissement: None,
            attente_verrou: std::time::Duration::from_secs(5),
        }
    }
}

/// Résultat d'un passage de l'expéditeur.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BilanExpedition {
    pub reclames: usize,
    pub envoyes: usize,
    pub simules: usize,
    pub echecs: usize,
    pub ignores: usize,
    pub plafonnes: usize,
    pub regroupes: usize,
    pub interrompus: usize,
    /// Avis remis en `en_attente` : le contrôle d'existence de leur message a échoué (erreur de base, verrou d'une
    /// annulation trop long) ; ils repartent après un report de `planifie_pour` (au moins `attente_verrou`), qui laisse
    /// passer les avis libres derrière eux.
    pub reportes: usize,
    /// Établissements dont le passage a échoué (R-09) : les suivants ont été traités.
    pub etablissements_en_echec: usize,
}

pub struct Expediteur {
    pool: PgPool,
    mailer: MailService,
    sms: SmsService,
    push: PushService,
    config: ConfigExpedition,
    arret: AtomicBool,
}

#[derive(Debug, sqlx::FromRow, Clone)]
struct EnvoiReclame {
    id: Uuid,
    etablissement_id: Uuid,
    destinataire_user_id: Uuid,
    canal: String,
    kind: String,
    titre: String,
    corps: String,
    eleve_id: Option<Uuid>,
    droit_requis: Option<String>,
    regroupable: bool,
    source_type: Option<String>,
    source_id: Option<Uuid>,
    cle_dedup: Option<String>,
}

/// Avis de conversation encore utile : il reste un message non lu pour ce destinataire, toujours autorisé à lire.
/// Les autres avis passent.
async fn avis_de_conversation_encore_utile(
    pool: &sqlx::PgPool,
    conn: &mut PgConnection,
    e: &EnvoiReclame,
) -> Result<bool, EntDbError> {
    let Some(source) = e.source_id else {
        return Ok(true);
    };
    if e.kind == "messagerie_courriel" {
        // Relu à l'envoi (heures calmes : il peut partir bien après sa planification).
        return Ok(crate::msg_repo::PgMsgRepo::new(pool.clone())
            .courriel_secours_utile(e.etablissement_id, source, e.destinataire_user_id)
            .await
            .map_err(db)?
            .is_some());
    }
    let requete = if e.kind == crate::msg_col::KIND_AVIS_COLLEGUE {
        "SELECT EXISTS (
            SELECT 1 FROM ent_col_membre m
              JOIN ent_membership ms ON ms.user_id = m.user_id AND ms.etablissement_id = m.etablissement_id
              JOIN ent_col_msg x ON x.etablissement_id = m.etablissement_id AND x.conv_id = m.conv_id
             WHERE m.etablissement_id = $1 AND m.conv_id = $2 AND m.user_id = $3 AND m.parti_le IS NULL
               AND m.avis = 'tout' AND x.cree_le > m.lu_le AND x.auteur_user_id <> $3 AND x.retire_le IS NULL
               AND ent_acces_ouvert($3, $1)
               AND m.conv_id IN (SELECT conv_id FROM ent_col_visibles($1, $3, ms.role)))"
    } else {
        return Ok(true);
    };
    let (utile,): (bool,) = sqlx::query_as(requete)
        .bind(e.etablissement_id)
        .bind(source)
        .bind(e.destinataire_user_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    Ok(utile)
}

/// Préfixes de `cle_dedup` des avis dont la source (`source_id`) est un **message** : avis d'un différé (`msg-avis:`),
/// nouveau message à une famille (`msgfam:`) ou à une boîte (`msgboite:`). Les autres avis de messagerie ont une autre
/// source (la relance « réponse attendue », `msgreponse:`, porte un **fil**) et ne sont pas soumis au contrôle d'existence.
const PREFIXES_AVIS_DE_MESSAGE: &[&str] = &["msg-avis:", "msgfam:", "msgboite:"];

#[derive(Clone)]
enum Issue {
    Envoye(Option<String>),
    Simule(Option<String>),
    Echec(String),
    Ignore(&'static str),
    Plafonne(&'static str),
    /// Garde-fou nocturne (R-N54) : l'envoi repart en file pour cet instant.
    Reporte(DateTime<Utc>),
}

/// Attente de verrou **cumulée d'un lot** (contre-revue, F1). Les avis d'un lot sont réclamés (`envoi`, `tentative_le`)
/// en même temps : si les attentes de verrou, avis après avis, dépassaient ensemble `perime_apres`, le passage suivant
/// déclarerait « interrompus » des avis que ce lot est encore en train de traiter. Le budget est donc **partagé** : chaque
/// contrôle reçoit `min(attente_verrou, budget restant)`, et ce qu'il a réellement attendu est déduit. Budget épuisé,
/// un contrôle n'attend plus que [`ATTENTE_MINIMALE`] (`lock_timeout` ne peut pas être nul : 0 = sans limite) : l'avis
/// libre est contrôlé normalement, l'avis verrouillé est reporté aussitôt. Reste donc, au plus, [`ATTENTE_MINIMALE`] par
/// contrôle après l'épuisement, pas une attente de verrou.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct BudgetVerrou {
    restant: std::time::Duration,
    /// Palier des faibles n° 2 (seconde partie du faible 3 de la contre-revue E1 passe 5) : début du lot, mesuré sur
    /// l'horloge monotone (une durée écoulée, jamais une date) ; le report d'un avis se compte depuis l'instant réel
    /// du report (`maintenant` du passage + temps écoulé), pas depuis le début du passage.
    debut: std::time::Instant,
}

/// Attente d'un contrôle une fois le budget épuisé.
pub(crate) const ATTENTE_MINIMALE: std::time::Duration = std::time::Duration::from_millis(1);

impl BudgetVerrou {
    pub(crate) fn nouveau(total: std::time::Duration) -> Self {
        Self {
            restant: total,
            debut: std::time::Instant::now(),
        }
    }

    /// Temps écoulé depuis le début du lot.
    pub(crate) fn ecoule(&self) -> std::time::Duration {
        self.debut.elapsed()
    }

    /// Attente à accorder au prochain contrôle.
    pub(crate) fn accorder(&self, par_avis: std::time::Duration) -> std::time::Duration {
        par_avis.min(self.restant).max(ATTENTE_MINIMALE)
    }

    /// Déduit le temps passé par un contrôle.
    pub(crate) fn consommer(&mut self, ecoule: std::time::Duration) {
        self.restant = self.restant.saturating_sub(ecoule);
    }

    #[cfg(all(test, feature = "labo"))]
    pub(crate) fn restant(&self) -> std::time::Duration {
        self.restant
    }
}

/// Dernier message dont l'existence vient d'être relue : valable pour les avis **consécutifs** du même message.
#[derive(Default)]
struct ControleMessage {
    derniere: Option<(Uuid, bool)>,
    /// Palier des faibles, lot 3 (faible 2 de la contre-revue E1 passe 5) : message dont le contrôle d'existence a déjà
    /// échoué **dans ce lot** (verrou d'une annulation trop long, erreur de base) ; gardé jusqu'à la fin du lot, même si un
    /// autre message passe ensuite. Les avis suivants du même message sont reportés sans nouvelle attente : 500 avis d'un
    /// message verrouillé ne coûtent plus 500 attentes de verrou.
    en_echec: Option<Uuid>,
    /// Palier des faibles n° 2 : avis du message `en_echec` à reporter. Ils sont reportés **ensemble**, en une seule
    /// transaction à la fin de la boucle ([`Expediteur::reporter_en_attente`]), au lieu d'une transaction par avis.
    a_reporter: Vec<Uuid>,
}

/// Palier des faibles, lot 3 (faible 3 de la contre-revue E1 passe 5, D-069) : un avis dont le contrôle d'existence échoue
/// encore plus de 24 h après son **premier** échec de contrôle (`controle_echec_depuis`, 495) ne reboucle plus sans fin.
/// Il passe en `echec` (motif `controle_existence_impossible`), comme un envoi interrompu : jamais renvoyé automatiquement.
pub const REPORT_CONTROLE_MAX: Duration = Duration::hours(24);

impl Expediteur {
    pub fn nouveau(
        pool: PgPool,
        mailer: MailService,
        sms: SmsService,
        push: PushService,
        config: ConfigExpedition,
    ) -> Self {
        Self {
            pool,
            mailer,
            sms,
            push,
            config,
            arret: AtomicBool::new(false),
        }
    }

    pub fn arreter(&self) {
        self.arret.store(true, Ordering::SeqCst);
    }

    /// Boucle d'expédition en tâche tokio.
    pub fn lancer(self: Arc<Self>) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            tracing::info!("expéditeur de notifications démarré");
            // Passe 5, faible 4 : base indisponible = une ligne par minute et par cause (et non toutes les 5 s).
            let mut limiteur = crate::journal_limite::LimiteurJournal::default();
            while !self.arret.load(Ordering::SeqCst) {
                // L'instant vient de la base (comme `planifie_pour`), jamais de l'horloge de l'application.
                let maintenant = match self.maintenant_base().await {
                    Ok(m) => m,
                    Err(e) => {
                        if limiteur.autoriser(
                            "heure_base",
                            std::time::Instant::now(),
                            crate::journal_limite::INTERVALLE_JOURNAL,
                        ) {
                            tracing::warn!(error = %e, "expéditeur : heure de la base illisible");
                        }
                        tokio::time::sleep(self.config.intervalle).await;
                        continue;
                    }
                };
                match self.expedier(maintenant).await {
                    // Un lot plein enchaîne sans attendre, sauf si des avis ont été reportés (erreur persistante).
                    Ok(b) if b.reclames as i64 >= self.config.taille_lot && b.reportes == 0 => continue,
                    Ok(_) => {}
                    Err(e) => {
                        if limiteur.autoriser(
                            "passage_echec",
                            std::time::Instant::now(),
                            crate::journal_limite::INTERVALLE_JOURNAL,
                        ) {
                            tracing::warn!(error = %e, "expéditeur : passage en échec");
                        }
                    }
                }
                tokio::time::sleep(self.config.intervalle).await;
            }
        })
    }

    /// L'heure de la base (règle 33 : jamais l'horloge de l'application pour décider d'un envoi).
    async fn maintenant_base(&self) -> Result<DateTime<Utc>, EntDbError> {
        sqlx::query_scalar("SELECT now()").fetch_one(&self.pool).await.map_err(db)
    }

    /// Un passage : récupère les envois échus et les expédie.
    ///
    /// Worker transverse nommé (`ContexteSysteme::WorkerEnvoi`, docs/securite/RLS_STRICTE.md §4) :
    /// un passage **par établissement**, chacun dans son contexte (RLS stricte) ; un seul
    /// établissement si la configuration en désigne un.
    pub async fn expedier(&self, maintenant: DateTime<Utc>) -> Result<BilanExpedition, EntDbError> {
        let etabs = match self.config.etablissement {
            Some(e) => vec![e],
            None => crate::tenant_tx::etablissements_systeme(&self.pool, crate::tenant_tx::ContexteSysteme::WorkerEnvoi)
                .await
                .map_err(db)?,
        };
        // F6 : la borne `xmin` du flux est observée aussi hors du flux (alerte d'exploitation de gel).
        if let Some(etab) = etabs.first() {
            crate::msg_repo::PgMsgRepo::new(self.pool.clone())
                .observer_borne_hors_flux(*etab)
                .await;
        }
        let mut total = BilanExpedition::default();
        for etab in etabs {
            // R-09 : un établissement en erreur ne bloque pas l'expédition des suivants.
            let b = match self.expedier_etab(etab, maintenant).await {
                Ok(b) => b,
                Err(e) => {
                    crate::tenant_tx::signaler_echec_etablissement("expedition_notifications", &e);
                    total.etablissements_en_echec += 1;
                    continue;
                }
            };
            total.reclames += b.reclames;
            total.envoyes += b.envoyes;
            total.simules += b.simules;
            total.echecs += b.echecs;
            total.ignores += b.ignores;
            total.plafonnes += b.plafonnes;
            total.regroupes += b.regroupes;
            total.interrompus += b.interrompus;
            total.reportes += b.reportes;
        }
        Ok(total)
    }

    async fn expedier_etab(&self, etab: Uuid, maintenant: DateTime<Utc>) -> Result<BilanExpedition, EntDbError> {
        let mut bilan = BilanExpedition::default();
        // 0. Socle 8 N1 : avis échus (délai de confirmation écoulé), remis dans l'ENT ; les canaux externes sont
        // transmis à l'ancien moteur, expédié aux étapes suivantes du même passage.
        crate::ntf::expedition::expedier_avis_dus(&self.pool, etab, maintenant).await?;
        // 0c. N8 : relance par SMS des avis restés non lus, dans la fenêtre horaire.
        crate::ntf::expedition::relancer_non_lus(&self.pool, etab, maintenant).await?;
        // 0d. N13 : purge quotidienne, si l'établissement a validé ses durées.
        crate::ntf::pilotage::purger_si_du(&self.pool, etab, maintenant).await?;
        // 0a. N9 : diffusions dont le délai d'annulation est écoulé.
        crate::ntf::diffusion_db::executer_dues(&self.pool, etab, maintenant).await?;
        // 0b. N2 : personnes sans compte (e-mail direct, adresse lue dans leur fiche au dernier moment).
        let directes = crate::ntf::expedition::reserver_remises_sans_compte(
            &self.pool,
            etab,
            maintenant,
            self.config.taille_lot,
        )
        .await?;
        for r in directes {
            let issue = self.envoyer_remise_directe(&r).await;
            match &issue {
                crate::ntf::expedition::IssueDirecte::Envoye => bilan.envoyes += 1,
                crate::ntf::expedition::IssueDirecte::Simule => bilan.simules += 1,
                crate::ntf::expedition::IssueDirecte::Ignore(_) => bilan.ignores += 1,
                crate::ntf::expedition::IssueDirecte::Echec(_) => bilan.echecs += 1,
            }
            crate::ntf::expedition::finaliser_remise_directe(&self.pool, etab, r.remise_id, issue, maintenant).await?;
        }
        // 1. Lignes abandonnées en cours d'envoi : échec (jamais renvoyées).
        let mut tx = TenantTx::begin(&self.pool, etab).await.map_err(db)?;
        let perimes = sqlx::query(
            "UPDATE ent_notification_envoi
                SET statut = 'echec', motif = 'interrompu', traite_le = $1
              WHERE statut = 'envoi' AND tentative_le < $2
                AND ($3::uuid IS NULL OR etablissement_id = $3)",
        )
        .bind(maintenant)
        .bind(
            maintenant
                - Duration::from_std(self.config.perime_apres).unwrap_or(Duration::minutes(15)),
        )
        .bind(Some(etab))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        bilan.interrompus = perimes.rows_affected() as usize;

        // 2. Réclamation atomique des envois échus, après mise de côté de ceux que la suspension générale couvre.
        let mut claim = TenantTx::begin(&self.pool, etab).await.map_err(db)?;
        crate::regles_pilotage::retenir_envois_geles(&mut claim, etab, maintenant).await?;
        let lot: Vec<EnvoiReclame> = sqlx::query_as(
            "UPDATE ent_notification_envoi e
                SET statut = 'envoi', tentative_le = $1
              WHERE e.id IN (
                    SELECT id FROM ent_notification_envoi
                     WHERE statut = 'en_attente' AND planifie_pour <= $1
                       AND ($2::uuid IS NULL OR etablissement_id = $2)
                     ORDER BY planifie_pour, created_at
                     LIMIT $3
                     FOR UPDATE SKIP LOCKED)
              RETURNING e.id, e.etablissement_id, e.destinataire_user_id, e.canal, e.kind,
                        e.titre, e.corps, e.eleve_id,
                        e.droit_requis, e.regroupable, e.source_type, e.source_id, e.cle_dedup",
        )
        .bind(maintenant)
        .bind(Some(etab))
        .bind(self.config.taille_lot)
        .fetch_all(&mut *claim)
        .await
        .map_err(db)?;
        claim.commit().await.map_err(db)?;
        bilan.reclames = lot.len();

        // 3. Droits relus, puis regroupement en résumé ou envoi individuel.
        let mut a_envoyer: Vec<EnvoiReclame> = Vec::new();
        for e in lot {
            if !self.droit_toujours_valide(&e).await? {
                self.finaliser(&e, Issue::Ignore("droit_retire"), None, &mut bilan, maintenant)
                    .await?;
                continue;
            }
            a_envoyer.push(e);
        }
        let mut individuels: Vec<EnvoiReclame> = Vec::new();
        let mut groupes: std::collections::BTreeMap<(Uuid, Uuid, String), Vec<EnvoiReclame>> =
            Default::default();
        for e in a_envoyer {
            // Les avis de publications reportés au soir sont toujours groupés, quelle que soit la préférence.
            let resume = e.regroupable && e.canal != "sms" && (e.cle_dedup.as_deref().is_some_and(|c| c.starts_with("pub:")) || {
                let mut c = TenantTx::begin(&self.pool, e.etablissement_id).await.map_err(db)?;
                preferences_de(&mut c, e.etablissement_id, e.destinataire_user_id)
                    .await?
                    .resume
                    == "quotidien"
            });
            if resume {
                groupes
                    .entry((e.etablissement_id, e.destinataire_user_id, e.canal.clone()))
                    .or_default()
                    .push(e);
            } else {
                individuels.push(e);
            }
        }
        // M-1, contrôle juste avant l'envoi : un avis de messagerie dont le message n'existe plus (annulé avant sa remise)
        // ne part jamais. L'existence se relit par message, **à l'instant de son envoi** (les avis d'un même message
        // se suivent : une lecture pour eux), et non plus en tête du lot, des minutes avant la fin des envois.
        individuels.sort_by_key(|e| e.source_id);
        // F1 : une seule borne d'attente de verrou pour tout le lot (individuels et groupes). Contre-revue du pilote
        // (Moyen B) : la **moitié** de `perime_apres`, car les envois eux-mêmes et les étapes déjà faites consomment aussi
        // le délai après lequel un autre passage reprendrait l'avis réclamé.
        let mut budget = BudgetVerrou::nouveau(self.config.perime_apres / 2);
        let mut controle = ControleMessage::default();
        for e in individuels {
            if !self.controler_avant_envoi(&e, &mut controle, &mut budget, &mut bilan, maintenant).await? {
                continue;
            }
            let issue = self.expedier_un(&e, &e.titre, &e.corps, false, maintenant).await?;
            self.finaliser(&e, issue, None, &mut bilan, maintenant).await?;
        }
        self.reporter_en_attente(etab, &mut controle, &budget, &mut bilan, maintenant).await;
        for ((_, _, _), mut membres) in groupes {
            membres.sort_by_key(|e| e.source_id);
            let mut controle = ControleMessage::default();
            let mut vivants = Vec::with_capacity(membres.len());
            for e in membres {
                if self.controler_avant_envoi(&e, &mut controle, &mut budget, &mut bilan, maintenant).await? {
                    vivants.push(e);
                }
            }
            self.reporter_en_attente(etab, &mut controle, &budget, &mut bilan, maintenant).await;
            let membres = vivants;
            if membres.is_empty() {
                continue;
            }
            let premier = membres[0].clone();
            let n = membres.len();
            let (titre, corps) = if n == 1 {
                (premier.titre.clone(), premier.corps.clone())
            } else {
                (
                    format!("Résumé de vos notifications ({n})"),
                    membres
                        .iter()
                        .map(|m| format!("- {}", m.titre))
                        .collect::<Vec<_>>()
                        .join("\n"),
                )
            };
            let issue = self.expedier_un(&premier, &titre, &corps, n > 1, maintenant).await?;
            let reussi = matches!(issue, Issue::Envoye(_) | Issue::Simule(_));
            // Un seul envoi réel pour tout le groupe : les membres sont « regroupés ».
            let resume_id = (reussi && n > 1).then(Uuid::new_v4);
            for e in &membres {
                self.finaliser(e, issue.clone(), resume_id, &mut bilan, maintenant)
                    .await?;
            }
        }
        Ok(bilan)
    }

    /// N2 : envoi d'une remise à une personne sans compte (e-mail ; l'adresse vient de sa fiche).
    async fn envoyer_remise_directe(
        &self,
        r: &crate::ntf::expedition::RemiseDirecte,
    ) -> crate::ntf::expedition::IssueDirecte {
        use crate::ntf::expedition::IssueDirecte;
        if !self.mailer.is_ready() {
            return IssueDirecte::Ignore("canal_non_configure");
        }
        // Opposition, adresse en échec, canal suspendu (N5, N6). Une erreur de lecture n'envoie rien.
        match self
            .garder(
                r.etablissement_id,
                "email",
                &r.destination,
                "",
                None,
                &r.kind,
                Utc::now(),
            )
            .await
        {
            Ok(Garde::Passe) => {}
            Ok(Garde::Ecarte(m) | Garde::Plafonne(m)) => return IssueDirecte::Ignore(m),
            Ok(Garde::Reporte(_)) => return IssueDirecte::Ignore("nuit"),
            Err(err) => return IssueDirecte::Echec(err.to_string()),
        }
        let (texte, html, entetes) =
            crate::ntf::courriel::composer_simple(&r.sujet, &r.corps, r.desabonnement.as_deref());
        let recu = self
            .mailer
            .send_compose(
                OutgoingMail {
                    to: r.destination.clone(),
                    subject: r.sujet.clone(),
                    body_text: texte,
                    attachments: Vec::new(),
                },
                html,
                entetes,
            )
            .await;
        let (statut, erreur, mid) = match recu {
            Ok(x) => (x.status, x.error, x.message_id),
            Err(err) => (MailSendStatus::Failed, Some(err.to_string()), None),
        };
        let _ = crate::mail_repo::PgMailRepo::new(self.pool.clone())
            .insert(crate::mail_repo::InsertMailOutbox {
                etablissement_id: r.etablissement_id,
                eleve_id: r.eleve_id,
                kind: r.kind.clone(),
                to_email: r.destination.clone(),
                subject: r.sujet.clone(),
                body_text: r.corps.clone(),
                status: statut,
                error: erreur.clone(),
                source_aggregate: Some("ntf_remise".into()),
                source_id: Some(r.remise_id),
                message_id: mid,
            })
            .await;
        match statut {
            MailSendStatus::Sent => IssueDirecte::Envoye,
            MailSendStatus::DryRun => IssueDirecte::Simule,
            MailSendStatus::SkippedNoConfig => IssueDirecte::Ignore("canal_non_configure"),
            MailSendStatus::Failed => IssueDirecte::Echec(erreur.unwrap_or_else(|| "échec d'envoi".into())),
        }
    }

    /// Contrôle d'existence **juste avant l'envoi** de `e`. Vrai : l'avis peut partir. Faux : il est déjà finalisé
    /// (`ignore`, `message_annule`) ou remis en `en_attente` (erreur de base pendant le contrôle : le lot continue).
    async fn controler_avant_envoi(
        &self,
        e: &EnvoiReclame,
        controle: &mut ControleMessage,
        budget: &mut BudgetVerrou,
        bilan: &mut BilanExpedition,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        // Palier des faibles n° 2 (contre-revue) : les avis mis de côté d'un message en échec sont reportés dès qu'on passe
        // à un autre message (les avis sont triés par message) : jamais laissés en `envoi` pendant l'envoi d'un autre avis,
        // qui peut échouer et interrompre le lot.
        if !controle.a_reporter.is_empty() && e.source_id != controle.en_echec {
            self.reporter_en_attente(e.etablissement_id, controle, budget, bilan, maintenant).await;
        }
        // `Err(None)` : contrôle non refait (même message déjà en échec dans ce lot, faible 2) ; `Err(Some(_))` : échec.
        let existe: Result<bool, Option<EntDbError>> = match (controle.derniere, controle.en_echec) {
            // Seul « inexistant » se garde : une ligne supprimée ne revient pas. « Existe » se relit avant chaque
            // envoi (contre-revue, F3 : une annulation pendant le lot rattrape aussi le SMS qui suit le push).
            (Some((id, false)), _) if e.source_id == Some(id) => Ok(false),
            // Faible 2 : même message déjà en échec dans ce lot : report immédiat, sans nouvelle attente de verrou.
            (_, Some(id)) if e.source_id == Some(id) => Err(None),
            _ => self.message_source_existe(e, budget).await.map_err(Some),
        };
        match existe {
            Ok(existe) => {
                if let (Some(id), false) = (e.source_id, existe) {
                    controle.derniere = Some((id, false));
                }
                if !existe {
                    self.finaliser(e, Issue::Ignore("message_annule"), None, bilan, maintenant).await?;
                }
                Ok(existe)
            }
            Err(err) => {
                controle.derniere = None;
                controle.en_echec = e.source_id;
                // Contre-revue du pilote (passe 5, F1) : un message verrouillé visé par des centaines d'avis ne journalise pas
                // une ligne par avis : au plus une par minute et **par nature d'erreur** (faible 5 : un verrou tenu ne
                // masque pas une panne d'une autre nature), avec le nombre de lignes écartées depuis la précédente.
                if let Some(err) = &err {
                    // Le verrou tenu (55P03) et une base indisponible sont tous deux classés `Infrastructure` ; une
                    // erreur d'une autre classe (sérialisation, donnée) a sa propre cause.
                    let cause = match err {
                        EntDbError::Domain(domain_eleve::DomainError::Infrastructure) => {
                            "controle_existence_message_base"
                        }
                        _ => "controle_existence_message_autre",
                    };
                    if let Some(supprimees) = crate::journal_limite::autoriser_global_compte(cause) {
                        tracing::warn!(error = %err, avis = %e.id, supprimees, "expéditeur : contrôle d'existence du message impossible, avis reporté (journal limité à une ligne par minute)");
                    }
                }
                // Palier des faibles n° 2 : les avis suivants du même message (contrôle non refait) sont reportés
                // ensemble à la fin de la boucle ; le premier échec, lui, est reporté tout de suite.
                if err.is_none() {
                    controle.a_reporter.push(e.id);
                } else {
                    self.reporter(e.etablissement_id, &[e.id], budget, bilan, maintenant).await;
                }
                Ok(false)
            }
        }
    }

    /// Reporte ensemble les avis mis de côté par [`Self::controler_avant_envoi`] (même message déjà en échec dans la
    /// boucle) : une seule transaction pour eux.
    async fn reporter_en_attente(
        &self,
        etab: Uuid,
        controle: &mut ControleMessage,
        budget: &BudgetVerrou,
        bilan: &mut BilanExpedition,
        maintenant: DateTime<Utc>,
    ) {
        let ids = std::mem::take(&mut controle.a_reporter);
        if !ids.is_empty() {
            self.reporter(etab, &ids, budget, bilan, maintenant).await;
        }
    }

    /// Report d'avis dont le contrôle d'existence a échoué (une transaction pour tous). Contre-revue, M2 : un échec du
    /// report lui-même n'interrompt pas le lot ; il est journalisé, les avis restent `envoi` et le passage suivant les
    /// traite comme des envois interrompus.
    async fn reporter(
        &self,
        etab: Uuid,
        ids: &[Uuid],
        budget: &BudgetVerrou,
        bilan: &mut BilanExpedition,
        maintenant: DateTime<Utc>,
    ) {
        // Instant réel du report : le passage a pu durer (envois, attentes de verrou) depuis `maintenant`.
        let instant = maintenant + Duration::from_std(budget.ecoule()).unwrap_or(Duration::zero());
        let reporte: Result<Vec<String>, EntDbError> = async {
            let mut tx = TenantTx::begin(&self.pool, etab).await?;
            let statuts: Vec<String> = sqlx::query_scalar(
                // Passe 5, faible 1 : `planifie_pour` est **reporté** (jamais avancé) d'au moins l'attente de
                // verrou. Sans cela, ≥ `taille_lot` avis verrouillés gardaient leur place en tête de file
                // (`ORDER BY planifie_pour`) et le lot tournait à vide, les avis libres derrière restant affamés.
                // Faible 3 : au-delà de `REPORT_CONTROLE_MAX` depuis le **premier** échec de contrôle (495,
                // point fixe, jamais avancé), l'avis passe en échec. Contre-revue : pas depuis `created_at`, sinon
                // un avis planifié loin devant serait perdu au premier échec. Palier des faibles n° 2 : le **report**
                // (`$3`) se compte depuis l'instant réel du report (début du passage + temps écoulé), pas depuis le
                // début du passage ; les horodatages (`$5`) restent l'instant du passage (horloge injectée).
                "UPDATE ent_notification_envoi
                    SET statut = CASE WHEN controle_echec_depuis < $4 THEN 'echec' ELSE 'en_attente' END,
                        motif = CASE WHEN controle_echec_depuis < $4 THEN 'controle_existence_impossible' ELSE motif END,
                        traite_le = CASE WHEN controle_echec_depuis < $4 THEN $5 ELSE traite_le END,
                        controle_echec_depuis = COALESCE(controle_echec_depuis, $5),
                        tentative_le = NULL,
                        planifie_pour = GREATEST(planifie_pour, $3)
                  WHERE etablissement_id = $1 AND id = ANY($2) AND statut = 'envoi'
                  RETURNING statut",
            )
            .bind(etab)
            .bind(ids)
            .bind(
                instant
                    + Duration::from_std(self.config.attente_verrou.max(self.config.intervalle))
                        .unwrap_or(Duration::seconds(5)),
            )
            .bind(maintenant - REPORT_CONTROLE_MAX)
            .bind(maintenant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            Ok(statuts)
        }
        .await;
        match reporte {
            Ok(statuts) => {
                let echecs = statuts.iter().filter(|s| s.as_str() == "echec").count();
                bilan.echecs += echecs;
                bilan.reportes += statuts.len() - echecs;
            }
            Err(err) => {
                tracing::error!(error = %err, avis = ids.len(), "expéditeur : report d'avis impossible, avis laissés en envoi")
            }
        }
    }

    /// Le message d'un avis `messagerie*` existe-t-il encore ? Lu `FOR KEY SHARE` : une annulation en cours
    /// (`FOR UPDATE` du message) est **attendue**, puis la ligne a disparu et l'avis est écarté. Les autres avis (sans
    /// message pour source) passent. Reste la fenêtre entre cette lecture et l'envoi lui-même, que l'annulation ne peut
    /// plus rattraper (l'avis est déjà `envoi`) ; elle est documentée dans la livraison.
    async fn message_source_existe(&self, e: &EnvoiReclame, budget: &mut BudgetVerrou) -> Result<bool, EntDbError> {
        let Some(id) = e.source_id else {
            return Ok(true);
        };
        // La source n'est un message que pour les avis dont la clé l'annonce (le `kind` ne suffit pas : la relance
        // « réponse attendue » est aussi `messagerie_famille`, mais sa source est un fil).
        let de_message = e.source_type.as_deref() == Some("systeme")
            && e.cle_dedup.as_deref().is_some_and(|c| PREFIXES_AVIS_DE_MESSAGE.iter().any(|p| c.starts_with(p)));
        if !de_message {
            return Ok(true);
        }
        // F1 : l'attente accordée vient du budget du lot ; ce qui a été réellement passé (attente de verrou comprise,
        // y compris sur une erreur de délai) y est déduit. Mesure d'une durée écoulée, jamais une date.
        let attente = budget.accorder(self.config.attente_verrou);
        let debut = std::time::Instant::now();
        let r = crate::msg_repo::PgMsgRepo::new(self.pool.clone())
            .message_existe_sous_verrou(e.etablissement_id, id, attente)
            .await;
        budget.consommer(debut.elapsed());
        r.map_err(Into::into)
    }

    async fn droit_toujours_valide(&self, e: &EnvoiReclame) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(&self.pool, e.etablissement_id).await?;
        // Le destinataire doit encore être membre de l'établissement.
        let membre: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(e.etablissement_id)
        .bind(e.destinataire_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if membre.is_none() {
            return Ok(false);
        }
        if !avis_de_conversation_encore_utile(&self.pool, &mut tx, e).await? {
            return Ok(false);
        }
        let Some(droit) = e.droit_requis.as_deref() else {
            return Ok(true);
        };
        let Some(eleve) = e.eleve_id else {
            return Ok(false);
        };
        // Rubrique choisie dans une liste fermée (jamais d'entrée libre dans le SQL). Sans rubrique : la règle famille
        // (aucune interdiction en cours). Un message ou une annonce suit la sienne, relue à l'envoi.
        let vue = match droit {
            "peut_voir_vs" => "(SELECT * FROM ent_eleve_lien_rubrique WHERE rubrique = 'vie_scolaire')",
            "peut_voir_notes" => "(SELECT * FROM ent_eleve_lien_rubrique WHERE rubrique = 'notes')",
            "lien" if e.kind.starts_with("messagerie") => {
                "(SELECT * FROM ent_eleve_lien_rubrique WHERE rubrique = 'messagerie')"
            }
            "lien" if matches!(e.kind.as_str(), "annonce" | "campagne") => {
                "(SELECT * FROM ent_eleve_lien_rubrique WHERE rubrique = 'annonces')"
            }
            "lien" => "ent_eleve_lien_famille",
            _ => return Ok(false),
        };
        let ok: Option<(i32,)> = sqlx::query_as(&format!(
            "SELECT 1 FROM {vue} l
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.user_id = $3
                AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                                 WHERE nps.etablissement_id = l.etablissement_id AND nps.personne_id = l.personne_id
                                   AND nps.ne_pas_solliciter)
              LIMIT 1"
        ))
        .bind(e.etablissement_id)
        .bind(eleve)
        .bind(e.destinataire_user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ok.is_some())
    }

    /// Garde-fous relus juste avant un envoi externe (socle 8, N5 et N6).
    #[allow(clippy::too_many_arguments)]
    async fn garder(
        &self,
        etab: Uuid,
        canal: &str,
        destination: &str,
        texte: &str,
        avis_id: Option<Uuid>,
        kind: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Garde, EntDbError> {
        let mut tx = TenantTx::begin(&self.pool, etab).await.map_err(db)?;
        let envoi = EnvoiAGarder {
            canal,
            destination,
            texte,
            avis_id,
            kind,
        };
        let verdict = garder_envoi(&mut tx, etab, envoi, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(verdict)
    }

    /// Envoie un message sur le canal de `e`. Réserve d'abord l'emplacement SMS.
    async fn expedier_un(
        &self,
        e: &EnvoiReclame,
        titre: &str,
        corps: &str,
        resume: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<Issue, EntDbError> {
        let mut c = TenantTx::begin(&self.pool, e.etablissement_id).await.map_err(db)?;
        let Some(contacts) = contacts_envoi(&mut c, e.etablissement_id, e.destinataire_user_id, &e.kind).await?
        else {
            return Ok(Issue::Ignore("destinataire_inconnu"));
        };
        drop(c);
        let avis_id = (e.source_type.as_deref() == Some("evenement"))
            .then_some(e.source_id)
            .flatten();
        match e.canal.as_str() {
            "email" => {
                let Some(to) = contacts.email else {
                    return Ok(Issue::Ignore("sans_adresse"));
                };
                if !self.mailer.is_ready() {
                    return Ok(Issue::Ignore("canal_non_configure"));
                }
                match self
                    .garder(
                        e.etablissement_id,
                        "email",
                        &to,
                        "",
                        avis_id,
                        &e.kind,
                        maintenant,
                    )
                    .await?
                {
                    Garde::Passe => {}
                    Garde::Ecarte(m) => return Ok(Issue::Ignore(m)),
                    Garde::Plafonne(m) => return Ok(Issue::Plafonne(m)),
                    Garde::Reporte(quand) => return Ok(Issue::Reporte(quand)),
                }
                let (sujet, texte): (&str, &str) = if canal_externe_neutre(&e.kind) {
                    (SUJET_NEUTRE_EMAIL, TEXTE_NEUTRE_EMAIL)
                } else {
                    (titre, corps)
                };
                // Désabonnement en un clic, sauf pour les alertes qu'on ne peut pas refuser. Un résumé coupe tout
                // l'e-mail (ses avis n'ont pas forcément la même ligne de réglage).
                let lien = if crate::notification_reglages::alerte_urgente(&e.kind)
                    || crate::notification_reglages::avis_obligatoire(&e.kind)
                {
                    None
                } else {
                    let ligne = (!resume).then(|| crate::notification_reglages::ligne_de(&e.kind)).flatten();
                    let mut c = TenantTx::begin(&self.pool, e.etablissement_id).await.map_err(db)?;
                    let jeton = crate::ntf::desabonnement::creer_pour_compte(
                        &mut c,
                        e.etablissement_id,
                        e.destinataire_user_id,
                        ligne,
                        maintenant,
                    )
                    .await
                    .map_err(db)?;
                    c.commit().await.map_err(db)?;
                    Some(format!(
                        "{}/notifications/desabonnement/{}/{jeton}",
                        crate::inscriptions_reactions::base_publique().trim_end_matches('/'),
                        e.etablissement_id
                    ))
                };
                let (corps_complet, html, entetes) =
                    crate::ntf::courriel::composer_simple(sujet, texte, lien.as_deref());
                let r = self
                    .mailer
                    .send_compose(
                        OutgoingMail {
                            to: to.clone(),
                            subject: sujet.to_string(),
                            body_text: corps_complet,
                            attachments: Vec::new(),
                        },
                        html,
                        entetes,
                    )
                    .await;
                let (statut, erreur, mid) = match r {
                    Ok(r) => (r.status, r.error, r.message_id),
                    Err(err) => (MailSendStatus::Failed, Some(err.to_string()), None),
                };
                let _ = crate::mail_repo::PgMailRepo::new(self.pool.clone())
                    .insert(crate::mail_repo::InsertMailOutbox {
                        etablissement_id: e.etablissement_id,
                        eleve_id: e.eleve_id,
                        kind: e.kind.clone(),
                        to_email: to,
                        subject: sujet.to_string(),
                        body_text: texte.to_string(),
                        status: statut,
                        error: erreur.clone(),
                        source_aggregate: Some("notification_envoi".into()),
                        source_id: Some(e.id),
                        message_id: mid.clone(),
                    })
                    .await;
                Ok(match statut {
                    MailSendStatus::Sent => Issue::Envoye(mid),
                    MailSendStatus::DryRun => Issue::Simule(mid),
                    MailSendStatus::SkippedNoConfig => Issue::Ignore("canal_non_configure"),
                    MailSendStatus::Failed => {
                        Issue::Echec(erreur.unwrap_or_else(|| "échec d'envoi".into()))
                    }
                })
            }
            "sms" => {
                let Some(tel) = contacts.telephone else {
                    return Ok(Issue::Ignore("sans_telephone"));
                };
                if !self.sms.is_ready() {
                    return Ok(Issue::Ignore("canal_non_configure"));
                }
                let texte = if canal_externe_neutre(&e.kind) {
                    TEXTE_NEUTRE_SMS.to_string()
                } else {
                    sms_texte(titre, corps)
                };
                match self
                    .garder(
                        e.etablissement_id,
                        "sms",
                        &tel,
                        &texte,
                        avis_id,
                        &e.kind,
                        maintenant,
                    )
                    .await?
                {
                    Garde::Passe => {}
                    Garde::Ecarte(m) => return Ok(Issue::Ignore(m)),
                    Garde::Plafonne(m) => return Ok(Issue::Plafonne(m)),
                    Garde::Reporte(quand) => return Ok(Issue::Reporte(quand)),
                }
                if let Some(motif) = self.reserver_sms(e, maintenant).await? {
                    return Ok(Issue::Plafonne(motif));
                }
                let r = self
                    .sms
                    .send(OutgoingSms {
                        to: tel,
                        body: texte.clone(),
                    })
                    .await;
                let (statut, erreur, mid, to) = match r {
                    Ok(r) => (r.status, r.error, r.message_id, r.to),
                    Err(err) => (SmsSendStatus::Failed, Some(err.to_string()), None, String::new()),
                };
                if !to.is_empty() {
                    let _ = crate::sms_repo::PgSmsRepo::new(self.pool.clone())
                        .insert(crate::sms_repo::InsertSmsOutbox {
                            etablissement_id: e.etablissement_id,
                            eleve_id: e.eleve_id,
                            kind: e.kind.clone(),
                            to_phone: to,
                            body: texte,
                            status: statut,
                            error: erreur.clone(),
                            source_aggregate: Some("notification_envoi".into()),
                            source_id: Some(e.id),
                            message_id: mid.clone(),
                        })
                        .await;
                }
                Ok(match statut {
                    SmsSendStatus::Sent => Issue::Envoye(mid),
                    SmsSendStatus::DryRun => Issue::Simule(mid),
                    SmsSendStatus::SkippedNoConfig => Issue::Ignore("canal_non_configure"),
                    SmsSendStatus::Failed => {
                        Issue::Echec(erreur.unwrap_or_else(|| "échec d'envoi".into()))
                    }
                })
            }
            "push" => {
                let appareils: Vec<(Uuid, String)> = sqlx::query_as(
                    "SELECT id, platform FROM ent_push_device
                      WHERE etablissement_id = $1 AND user_id = $2 AND revoked_at IS NULL
                        AND ent_push_actif(revoked_at, session_id, last_seen_at, user_id, etablissement_id)
                      ORDER BY last_seen_at DESC LIMIT 5",
                )
                .bind(e.etablissement_id)
                .bind(e.destinataire_user_id)
                .fetch_all(&mut *TenantTx::begin(&self.pool, e.etablissement_id).await?)
                .await
                .map_err(db)?;
                if appareils.is_empty() {
                    return Ok(Issue::Ignore("sans_appareil"));
                }
                if !self.push.is_ready() {
                    return Ok(Issue::Ignore("canal_non_configure"));
                }
                if let Garde::Ecarte(m) = self
                    .garder(
                        e.etablissement_id,
                        "push",
                        "",
                        "",
                        avis_id,
                        &e.kind,
                        maintenant,
                    )
                    .await?
                {
                    return Ok(Issue::Ignore(m));
                }
                let (mut envoye, mut simule, mut derniere) = (None, None, None);
                // M0a (D4) : un push (Apple, Google, écran verrouillé) ne porte jamais le contenu
                // d'une communication de masse.
                for (appareil_id, plateforme) in appareils {
                    let Some(pf) = PushPlatform::parse(&plateforme) else {
                        continue;
                    };
                    // Téléphones (Android, iOS) : texte toujours neutre, quel que soit le type d'avis ; le détail se
                    // lit dans l'appli, derrière l'authentification. Le navigateur garde la règle ci-dessus.
                    let mobile = matches!(pf, PushPlatform::Android | PushPlatform::Ios);
                    let (titre, corps): (&str, &str) = if mobile || canal_externe_neutre(&e.kind) {
                        (TITRE_NEUTRE_PUSH, TEXTE_NEUTRE_PUSH)
                    } else {
                        (titre, corps)
                    };
                    // Données d'ouverture au toucher : un écran de l'appli, jamais un contenu.
                    let data_json = mobile.then(|| donnees_ouverture_push(&e.kind));
                    // Règle 1/3 : jeton relu sur la ligne active à l'envoi ; révoquée entre-temps : rien.
                    let Some(token) = crate::push_repo::PgPushRepo::new(self.pool.clone())
                        .relire_jeton(e.etablissement_id, appareil_id)
                        .await?
                    else {
                        continue;
                    };
                    let web =
                        crate::msg_col::cles_web_de(&self.pool, e.etablissement_id, appareil_id)
                            .await
                            .map_err(db)?;
                    let r = self
                        .push
                        .send(OutgoingPush {
                            token,
                            platform: pf,
                            title: titre.to_string(),
                            body: corps.chars().take(240).collect(),
                            data_json,
                            web,
                        })
                        .await;
                    let (statut, erreur, mid) = match r {
                        Ok(r) => (r.status, r.error, r.message_id),
                        Err(err) => (PushSendStatus::Failed, Some(err.to_string()), None),
                    };
                    let _ = crate::push_repo::PgPushRepo::new(self.pool.clone())
                        .insert_outbox(crate::push_repo::InsertPushOutbox {
                            etablissement_id: e.etablissement_id,
                            eleve_id: e.eleve_id,
                            user_id: Some(e.destinataire_user_id),
                            kind: e.kind.clone(),
                            title: titre.to_string(),
                            body: corps.chars().take(240).collect(),
                            platform: Some(plateforme),
                            device_id: Some(appareil_id),
                            status: statut,
                            error: erreur.clone(),
                            source_aggregate: Some("notification_envoi".into()),
                            source_id: Some(e.id),
                            message_id: mid.clone(),
                        })
                        .await;
                    // Abonnement disparu chez le fournisseur : l'appareil ne sera plus sollicité.
                    if erreur.as_deref() == Some(ent_push::ABONNEMENT_EXPIRE) {
                        let mut tx = TenantTx::begin(&self.pool, e.etablissement_id).await?;
                        sqlx::query(
                            "UPDATE ent_push_device SET revoked_at = now(), revoque_motif = 'expire'
                              WHERE etablissement_id = $1 AND id = $2 AND revoked_at IS NULL",
                        )
                        .bind(e.etablissement_id)
                        .bind(appareil_id)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                        tx.commit().await.map_err(db)?;
                    }
                    match statut {
                        PushSendStatus::Sent => envoye = Some(mid),
                        PushSendStatus::DryRun => simule = Some(mid),
                        PushSendStatus::Failed => derniere = erreur,
                        PushSendStatus::SkippedNoConfig => {}
                    }
                }
                Ok(if let Some(m) = envoye {
                    Issue::Envoye(m)
                } else if let Some(m) = simule {
                    Issue::Simule(m)
                } else if let Some(err) = derniere {
                    Issue::Echec(err)
                } else {
                    Issue::Ignore("canal_non_configure")
                })
            }
            _ => Ok(Issue::Ignore("canal_inconnu")),
        }
    }

    /// Réserve un emplacement dans les plafonds SMS du jour, sous verrou
    /// d'établissement. `Some(motif)` : plafond atteint (rien n'est envoyé).
    async fn reserver_sms(
        &self,
        e: &EnvoiReclame,
        maintenant: DateTime<Utc>,
    ) -> Result<Option<&'static str>, EntDbError> {
        let mut tx = TenantTx::begin(&self.pool, e.etablissement_id).await.map_err(db)?;
        // Verrou transactionnel par établissement : les réservations sont sérialisées.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 8))")
            .bind(e.etablissement_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let plafonds = plafonds_de(&mut tx, e.etablissement_id).await?;
        // Début du jour de l'établissement → instant UTC.
        let (debut_jour,): (DateTime<Utc>,) = sqlx::query_as(
            "WITH f AS (SELECT COALESCE(
                    (SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $2),
                    'Europe/Paris') AS z)
             SELECT (date_trunc('day', $1::timestamptz AT TIME ZONE f.z) AT TIME ZONE f.z) FROM f",
        )
        .bind(maintenant)
        .bind(e.etablissement_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (etab_jour, perso_jour): (i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE destinataire_user_id = $3)
               FROM ent_notification_envoi
              WHERE etablissement_id = $1 AND canal = 'sms' AND plafond_reserve
                AND tentative_le >= $2",
        )
        .bind(e.etablissement_id)
        .bind(debut_jour)
        .bind(e.destinataire_user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if perso_jour >= i64::from(plafonds.sms_par_personne_jour) {
            tx.rollback().await.map_err(db)?;
            return Ok(Some("plafond_personne"));
        }
        // Une part du plafond du jour reste aux envois qui ne peuvent pas attendre (absence, santé, sécurité).
        let mut limite = i64::from(plafonds.sms_par_jour);
        if !crate::notification_reglages::jamais_retardee(&e.kind) {
            let part = crate::structure_etab::structure::entier(&mut tx, e.etablissement_id, "notifications.sms_reserve_urgences_pct").await?;
            limite -= limite * part / 100;
        }
        if etab_jour >= limite {
            tx.rollback().await.map_err(db)?;
            return Ok(Some("plafond_etablissement"));
        }
        sqlx::query(
            "UPDATE ent_notification_envoi SET plafond_reserve = true
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e.etablissement_id)
        .bind(e.id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let plafond = i64::from(plafonds.sms_par_jour);
        if plafond > 0
            && (etab_jour + 1) * 100 >= plafond * 80
            && crate::structure_etab::structure::booleen(&mut tx, e.etablissement_id, "notifications.alerte_budget_sms").await?
        {
            let direction: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role IN ('direction', 'admin')",
            )
            .bind(e.etablissement_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let corps = format!("{} SMS sur {plafond} sont déjà partis aujourd'hui.", etab_jour + 1);
            crate::notif_modules::notifier_comptes(
                &mut tx,
                &crate::notif_modules::Avis {
                    etablissement_id: e.etablissement_id,
                    kind: "notifications.budget_sms",
                    titre: "Plafond de SMS bientôt atteint",
                    corps: &corps,
                    eleve_id: None,
                    objet_id: e.etablissement_id,
                    cle: format!("budget_sms:{}:{}", e.etablissement_id, debut_jour.date_naive()),
                },
                &direction,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(None)
    }

    async fn finaliser(
        &self,
        e: &EnvoiReclame,
        issue: Issue,
        resume_id: Option<Uuid>,
        bilan: &mut BilanExpedition,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if let Issue::Reporte(quand) = issue {
            bilan.reportes += 1;
            let mut tx = TenantTx::begin(&self.pool, e.etablissement_id).await?;
            sqlx::query(
                "UPDATE ent_notification_envoi SET statut = 'en_attente', tentative_le = NULL, planifie_pour = $3
                  WHERE etablissement_id = $1 AND id = $2 AND statut = 'envoi'",
            )
            .bind(e.etablissement_id)
            .bind(e.id)
            .bind(quand)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
            return Ok(());
        }
        let (statut, motif, mid) = match issue {
            Issue::Reporte(_) => return Ok(()),
            Issue::Envoye(m) | Issue::Simule(m) if resume_id.is_some() => {
                bilan.regroupes += 1;
                ("regroupe", None, m)
            }
            Issue::Envoye(m) => {
                bilan.envoyes += 1;
                ("envoye", None, m)
            }
            Issue::Simule(m) => {
                bilan.simules += 1;
                ("simule", None, m)
            }
            Issue::Echec(err) => {
                bilan.echecs += 1;
                // Message borné : aucun détail de fournisseur au-delà de 200 caractères.
                ("echec", Some(err.chars().take(200).collect::<String>()), None)
            }
            Issue::Ignore(m) => {
                bilan.ignores += 1;
                ("ignore", Some(m.to_string()), None)
            }
            Issue::Plafonne(m) => {
                bilan.plafonnes += 1;
                ("plafonne", Some(m.to_string()), None)
            }
        };
        let mut tx = TenantTx::begin(&self.pool, e.etablissement_id).await?;
        sqlx::query(
            "UPDATE ent_notification_envoi
                SET statut = $3, motif = $4, message_id = $5, resume_id = $6, traite_le = $7
              WHERE etablissement_id = $1 AND id = $2 AND statut = 'envoi'",
        )
        .bind(e.etablissement_id)
        .bind(e.id)
        .bind(statut)
        .bind(&motif)
        .bind(mid)
        .bind(resume_id)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Un garde-fou a retenu l'envoi : un avis important ne se perd pas, la vie scolaire appelle.
        if let (Some("evenement"), Some(avis), Some(m)) =
            (e.source_type.as_deref(), e.source_id, motif.as_deref())
        {
            if crate::ntf::retours::MOTIFS_DE_GARDE.contains(&m) {
                crate::ntf::retours::signaler_a_prevenir(
                    &mut tx,
                    e.etablissement_id,
                    avis,
                    e.destinataire_user_id,
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;

    fn t(h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2026, 11, 6)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn plages_passant_minuit() {
        // 21:00 → 07:00
        assert!(dans_plage(22 * 60, 21 * 60, 7 * 60));
        assert!(dans_plage(3 * 60, 21 * 60, 7 * 60));
        assert!(!dans_plage(12 * 60, 21 * 60, 7 * 60));
        assert!(!dans_plage(7 * 60, 21 * 60, 7 * 60), "borne de fin exclue");
        // plage dans la journée
        assert!(dans_plage(13 * 60, 12 * 60, 14 * 60));
        assert!(!dans_plage(14 * 60, 12 * 60, 14 * 60));
    }

    #[test]
    fn echeance_immediate_sans_regle() {
        let p = Preferences::default();
        assert_eq!(echeance_locale(&p, "email", true, t(10, 0)), t(10, 0));
    }

    #[test]
    fn echeance_heures_calmes_reporte_au_matin() {
        let p = Preferences {
            calme_debut: Some(21 * 60),
            calme_fin: Some(7 * 60),
            ..Preferences::default()
        };
        // 22:00 → lendemain 07:00
        let lendemain = t(7, 0) + Duration::days(1);
        assert_eq!(echeance_locale(&p, "push", false, t(22, 0)), lendemain);
        // 03:00 → le jour même 07:00
        assert_eq!(echeance_locale(&p, "push", false, t(3, 0)), t(7, 0));
        // 10:00 : hors plage
        assert_eq!(echeance_locale(&p, "sms", false, t(10, 0)), t(10, 0));
    }

    #[test]
    fn echeance_resume_quotidien() {
        let p = Preferences {
            resume: "quotidien".into(),
            ..Preferences::default()
        };
        // Avant 07:30 : le matin même ; après : le lendemain matin.
        assert_eq!(echeance_locale(&p, "email", true, t(6, 0)), t(7, 30));
        assert_eq!(
            echeance_locale(&p, "email", true, t(9, 0)),
            t(7, 30) + Duration::days(1)
        );
        // Non regroupable ou SMS : immédiat.
        assert_eq!(echeance_locale(&p, "email", false, t(9, 0)), t(9, 0));
        assert_eq!(echeance_locale(&p, "sms", true, t(9, 0)), t(9, 0));
    }

    #[test]
    fn resume_dans_les_heures_calmes_attend_leur_fin() {
        // Calme 6:00 → 9:00 recouvre l'heure du résumé (7:30) : envoi à 9:00.
        let p = Preferences {
            resume: "quotidien".into(),
            calme_debut: Some(6 * 60),
            calme_fin: Some(9 * 60),
            ..Preferences::default()
        };
        assert_eq!(echeance_locale(&p, "email", true, t(5, 0)), t(9, 0));
    }

    #[test]
    fn canaux_selon_preferences_et_joignabilite() {
        let mut p = Preferences::default();
        let tous = ["email", "sms", "push"];
        // SMS désactivé par défaut même si joignable.
        assert_eq!(canaux_disponibles(&p, &tous, true, true, true), ["email", "push"]);
        p.sms = true;
        p.email = false;
        assert_eq!(canaux_disponibles(&p, &tous, true, true, true), ["sms", "push"]);
        // Sans téléphone ni appareil : rien de plus.
        assert!(canaux_disponibles(&p, &tous, true, false, false).is_empty());
        // L'émetteur restreint les canaux.
        assert_eq!(canaux_disponibles(&p, &["push"], true, true, true), ["push"]);
    }

    #[test]
    fn preferences_validees() {
        assert!(Preferences::default().valider().is_ok());
        let p = Preferences {
            resume: "hebdo".into(),
            ..Default::default()
        };
        assert!(p.valider().is_err());
        let p = Preferences {
            calme_debut: Some(60),
            calme_fin: None,
            ..Preferences::default()
        };
        assert!(p.valider().is_err());
        let p = Preferences {
            calme_debut: Some(1440),
            calme_fin: Some(60),
            ..Preferences::default()
        };
        assert!(p.valider().is_err());
        let p = Preferences {
            calme_debut: Some(60),
            calme_fin: Some(60),
            ..Preferences::default()
        };
        assert!(p.valider().is_err());
    }

    #[test]
    fn sms_borne() {
        let long = "x".repeat(1000);
        let s = sms_texte("Titre", &long);
        assert!(s.chars().count() <= SMS_MAX);
        assert!(s.starts_with("Titre : "));
    }
}

#[cfg(test)]
mod tests_push_mobile {
    use super::donnees_ouverture_push;

    #[test]
    fn le_toucher_ouvre_un_ecran_sans_contenu() {
        assert_eq!(donnees_ouverture_push("messagerie_famille"), r#"{"cible":"messagerie"}"#);
        assert_eq!(donnees_ouverture_push("messagerie_classe"), r#"{"cible":"fils_classe"}"#);
        assert_eq!(donnees_ouverture_push("absence_constatee"), r#"{"cible":"notifications"}"#);
        assert_eq!(donnees_ouverture_push("fin.facture"), r#"{"cible":"notifications"}"#);
    }
}
