//! Paiements, lot P6a : parcours de relance gradué et situations (`25_PAIEMENTS.md` §10 ; CF-65 à CF-68 ; R-P14, R-F20 ;
//! S-176 ; CPCE L. 111-8 ; migration 5509). Les plans d'apurement signés (P6b) sont dans `paiements_plans.rs`.
//!
//! | Commande / lecture                | Qui                           | Effet                                                              |
//! |-----------------------------------|-------------------------------|--------------------------------------------------------------------|
//! | `balayer_recouvrement`            | comptabilité ou système       | ouvre/ferme les dossiers, **propose** la relance du palier atteint |
//! | `decider_relance_parcours_for_actor` | comptabilité (paliers 0–2), **direction** (3–4) | envoie ou annule une proposition       |
//! | `poser_situation_for_actor`       | comptabilité                  | situation **choisie** (jamais déduite) ; le deuil annule les propositions |
//! | `clore_situation_for_actor`       | comptabilité                  | pose la fin de la situation                                          |
//! | `dossiers_recouvrement_for_actor` | comptabilité, direction       | dossiers, paliers, situations, plan, alerte de prescription           |
//! | `mes_relances_for_actor`          | le payeur                     | relances reçues et plans                                              |
//!
//! Garanties : **toujours proposé, jamais envoyé seul** (un humain confirme ; N3 de la direction aux paliers 3 et 4) ;
//! **adressé aux seuls payeurs** du foyer (jamais l'élève, un non-payeur, un professeur) ; **aucun frais** (aucune colonne,
//! CPCE L. 111-8) ; une seule proposition par palier et par dossier (FD-04) ; une **situation** ou un **plan signé** suspend
//! toute relance ; le **deuil** n'en laisse aucune ; paliers 2 et 3 jamais un vendredi ni la veille d'un férié (S-176) ;
//! alerte de **prescription** à 18 mois (R-P14). Le recouvrement ne touche jamais à l'élève : aucun événement ne porte
//! d'élève, aucune notification ne va à un professeur, aucun document n'est retenu, aucune liste ne nomme un enfant (R-F20).
//! Le jour « du jour » est **injecté** (règle 33, fuseau de Paris). Droits : `facturation.gerer` ; `facturation.pilotage`
//! (administrateur, direction) pour les paliers 3 et 4.

use chrono::{DateTime, Datelike, Duration, Months, NaiveDate, Utc, Weekday};
use ent_auth::Action;
use ent_events::AggregateKind;
use ent_types::paiements_recouvrement::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{
    aujourd_hui, comptes_payeurs, conflit, db, echeances_couvertes, euros, introuvable, invalide, publier, verrou_foyer, FactureRow,
    SELECT_FACTURE,
};
use crate::outbox::Causalite;
use crate::paiements_mandats::notifier;
use crate::service::{EntDbError, PgEnt};

/// Événements (identifiants seulement : ni montant, ni nom, ni élève).
pub const EVT_RELANCE_PROPOSEE: &str = "paiements.relance_proposee";
pub const EVT_RELANCE_ENVOYEE: &str = "paiements.relance_envoyee";
pub const EVT_RELANCE_ANNULEE: &str = "paiements.relance_annulee";
pub const EVT_SITUATION_POSEE: &str = "paiements.situation_posee";
pub const EVT_SITUATION_CLOSE: &str = "paiements.situation_close";
pub const EVT_PRESCRIPTION_ALERTE: &str = "paiements.prescription_alerte";

/// Jours avant l'échéance où l'information (palier 0) est proposée.
const HORIZON_INFORMATION_JOURS: i64 = 3;
/// Alerte de prescription : 18 mois après la plus ancienne échéance impayée (R-P14) ; prescription : 24 mois.
const PRESCRIPTION_ALERTE_MOIS: u32 = 18;
const PRESCRIPTION_MOIS: u32 = 24;

// ── Règles pures ────────────────────────────────────────────────────────────────────────────────────────────────

/// Paliers : (rang, jours de retard à partir desquels il est atteint, libellé).
pub const PALIERS: [(i16, i64, &str); 5] = [
    (0, -HORIZON_INFORMATION_JOURS, "Information avant l'échéance"),
    (1, 7, "Rappel courtois"),
    (2, 30, "Relance et proposition de plan d'apurement"),
    (3, 60, "Mise en demeure (décision de la direction)"),
    (4, 90, "Médiation ou recouvrement (décision de la direction)"),
];

/// Palier le plus haut atteint pour `jours_retard` (négatif : échéance à venir). `None` : rien à relancer.
pub fn palier_atteint(jours_retard: i64) -> Option<i16> {
    PALIERS.iter().rev().find(|(_, seuil, _)| jours_retard >= *seuil).map(|(r, _, _)| *r)
}

pub fn libelle_palier(palier: i16) -> &'static str {
    PALIERS.iter().find(|(r, _, _)| *r == palier).map(|(_, _, l)| *l).unwrap_or("Palier inconnu")
}

/// Les paliers 3 et 4 sont une décision de la direction (N3).
pub fn palier_direction(palier: i16) -> bool {
    palier >= 3
}

pub fn libelle_situation(code: &str) -> &'static str {
    match code {
        "oubli" => "Oubli probable",
        "contestation" => "Contestation en cours",
        "plan" => "Plan d'apurement",
        "difficulte" => "Difficulté financière",
        "deuil" => "Deuil",
        "conflit_parental" => "Conflit parental",
        "procedure" => "Procédure en cours",
        "autre" => "Autre situation",
        _ => "Situation inconnue",
    }
}

/// Une situation ouverte suspend toute relance, sauf l'oubli, la difficulté (qui oriente vers un plan) et « autre ».
pub fn situation_suspend(code: &str) -> bool {
    matches!(code, "deuil" | "conflit_parental" | "procedure" | "contestation" | "plan")
}

pub fn situation_connue(code: &str) -> bool {
    matches!(code, "oubli" | "contestation" | "plan" | "difficulte" | "deuil" | "conflit_parental" | "procedure" | "autre")
}

fn paques(annee: i32) -> NaiveDate {
    // Algorithme de Meeus/Jones/Butcher (calendrier grégorien).
    let a = annee % 19;
    let b = annee / 100;
    let c = annee % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let mois = (h + l - 7 * m + 114) / 31;
    let jour = (h + l - 7 * m + 114) % 31 + 1;
    NaiveDate::from_ymd_opt(annee, mois as u32, jour as u32).expect("date de Pâques valide")
}

/// Jours fériés légaux en France métropolitaine.
pub fn est_ferie(d: NaiveDate) -> bool {
    let an = d.year();
    let p = paques(an);
    let fixes = [(1, 1), (1, 5), (8, 5), (14, 7), (15, 8), (1, 11), (11, 11), (25, 12)];
    if fixes.iter().any(|(j, m)| d.day() == *j && d.month() == *m) {
        return true;
    }
    [1, 39, 50].iter().any(|n| d == p + Duration::days(*n))
}

/// Un palier ne s'envoie pas un week-end ni un jour férié ; les paliers 2 et 3 (les plus anxiogènes) jamais un vendredi
/// ni la veille d'un férié (S-176) : la famille doit pouvoir joindre le service dans les heures qui suivent.
pub fn jour_envoi_autorise(jour: NaiveDate, palier: i16) -> bool {
    if matches!(jour.weekday(), Weekday::Sat | Weekday::Sun) || est_ferie(jour) {
        return false;
    }
    if matches!(palier, 2 | 3) && (jour.weekday() == Weekday::Fri || est_ferie(jour + Duration::days(1))) {
        return false;
    }
    true
}

/// Premier jour autorisé à partir de `depuis` (inclus).
pub fn prochain_jour_envoi(depuis: NaiveDate, palier: i16) -> NaiveDate {
    let mut d = depuis;
    while !jour_envoi_autorise(d, palier) {
        d += Duration::days(1);
    }
    d
}

pub fn prescription_alerte_le(plus_ancienne: NaiveDate) -> NaiveDate {
    plus_ancienne.checked_add_months(Months::new(PRESCRIPTION_ALERTE_MOIS)).unwrap_or(plus_ancienne)
}

pub fn prescription_le(plus_ancienne: NaiveDate) -> NaiveDate {
    plus_ancienne.checked_add_months(Months::new(PRESCRIPTION_MOIS)).unwrap_or(plus_ancienne)
}

fn texte_notification(palier: i16, du: i64) -> (&'static str, String) {
    let m = euros(du);
    match palier {
        0 => ("Échéance à venir", format!("Une échéance de {m} arrive à son terme dans quelques jours. Aucune action n'est nécessaire si votre règlement est déjà prévu.")),
        1 => ("Rappel de paiement", format!("Sauf erreur de notre part, {m} restent dus. Merci de régulariser, ou de nous contacter si vous rencontrez une difficulté.")),
        2 => ("Relance de paiement", format!("Sauf erreur de notre part, {m} restent dus. Si vous rencontrez une difficulté, vous pouvez demander un plan d'apurement dans votre espace « Factures » ; le service comptable vous répondra.")),
        3 => ("Mise en demeure de payer", format!("{m} restent dus malgré nos relances. Nous vous invitons à régulariser sans délai ou à contacter la direction de l'établissement.")),
        _ => ("Dossier transmis en médiation", format!("{m} restent dus. La direction de l'établissement vous contactera pour rechercher une solution amiable.")),
    }
}

// ── Accès base ──────────────────────────────────────────────────────────────────────────────────────────────────

/// Échéance impayée retenue pour la relance (échue, ou à moins de 3 jours, hors prélèvement déjà prévu).
pub(crate) struct Impaye {
    pub date: NaiveDate,
    pub reste: i64,
}

pub(crate) async fn impayes_du_foyer(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, jour: NaiveDate) -> Result<Vec<Impaye>, EntDbError> {
    let factures: Vec<FactureRow> = sqlx::query_as(&format!(
        "{SELECT_FACTURE} WHERE f.etablissement_id = $1 AND f.foyer_id = $2 AND f.statut = 'emise' AND f.type_piece = 'facture'
         ORDER BY f.emise_at"
    ))
    .bind(etab)
    .bind(foyer)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let limite = jour + Duration::days(HORIZON_INFORMATION_JOURS);
    let mut out = Vec::new();
    for f in &factures {
        for (e, c) in echeances_couvertes(conn, etab, f).await? {
            if c < e.montant_centimes && e.date_echeance <= limite && !matches!(e.prelevement.as_deref(), Some("prevu") | Some("exporte")) {
                out.push(Impaye { date: e.date_echeance, reste: e.montant_centimes - c });
            }
        }
    }
    Ok(out)
}

/// Dû **exigible** (échéances échues non couvertes) : base d'un plan d'apurement.
pub(crate) async fn du_exigible(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, jour: NaiveDate) -> Result<i64, EntDbError> {
    Ok(impayes_du_foyer(conn, etab, foyer, jour).await?.iter().filter(|i| i.date <= jour).map(|i| i.reste).sum())
}

pub(crate) async fn libelle_foyer(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<String, EntDbError> {
    let l: Option<(Option<String>,)> = sqlx::query_as("SELECT libelle FROM ent_foyer WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(foyer)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    Ok(l.and_then(|x| x.0).filter(|s| !s.trim().is_empty()).unwrap_or_else(|| format!("Foyer {}", &foyer.simple().to_string()[..8])))
}

async fn foyer_existe(conn: &mut PgConnection, etab: Uuid, foyer: Uuid) -> Result<(), EntDbError> {
    let (b,): (bool,) = sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_foyer WHERE etablissement_id = $1 AND id = $2)")
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    if b {
        Ok(())
    } else {
        Err(introuvable())
    }
}

/// Motif de suspension des relances d'un foyer à `jour` : situation ouverte qui suspend, ou plan d'apurement signé.
pub(crate) async fn suspension(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, jour: NaiveDate) -> Result<Option<String>, EntDbError> {
    let codes: Vec<(String,)> = sqlx::query_as(
        "SELECT code FROM ent_fin_situation WHERE etablissement_id = $1 AND foyer_id = $2 AND fin_le IS NULL AND debut_le <= $3
          ORDER BY debut_le",
    )
    .bind(etab)
    .bind(foyer)
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((c,)) = codes.iter().find(|(c,)| situation_suspend(c)) {
        return Ok(Some(libelle_situation(c).to_string()));
    }
    let (plan,): (bool,) =
        sqlx::query_as("SELECT EXISTS (SELECT 1 FROM ent_fin_plan WHERE etablissement_id = $1 AND foyer_id = $2 AND etat = 'actif')")
            .bind(etab)
            .bind(foyer)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
    Ok(plan.then(|| "Plan d'apurement signé".to_string()))
}

pub(crate) async fn evt(conn: &mut PgConnection, etab: Uuid, nom: &str, objet: Uuid, foyer: Uuid, actor: Option<Uuid>, extra: &[(&str, String)]) -> Result<Uuid, EntDbError> {
    let mut p = serde_json::Map::new();
    p.insert("objet_id".into(), json!(objet));
    p.insert("foyer_id".into(), json!(foyer));
    for (k, v) in extra {
        p.insert((*k).into(), json!(v));
    }
    // Jamais d'élève (`eleve_id` None), jamais de montant : le recouvrement ne nomme pas un enfant (R-F20).
    let e = publier(conn, etab, nom, AggregateKind::Facture, objet, None, serde_json::Value::Object(p), actor, Causalite::default()).await?;
    Ok(e.id)
}

fn acte_systeme_ou(etab: Uuid, actor: Option<Uuid>, role: &str, action: &str, objet_type: &str) -> Acte {
    match actor {
        Some(a) => Acte::new(etab, Some(a), role, Chemin::Finances, action, objet_type),
        None => Acte::systeme(etab, Chemin::Systeme, action, objet_type),
    }
}

#[derive(sqlx::FromRow)]
struct LigneDossier {
    id: Uuid,
    foyer_id: Uuid,
    etat: String,
    ouvert_le: NaiveDate,
    plus_ancienne_echeance: NaiveDate,
    prescription_alerte_le: Option<NaiveDate>,
}

const COLS_DOSSIER: &str = "id, foyer_id, etat, ouvert_le, plus_ancienne_echeance, prescription_alerte_le";

#[derive(sqlx::FromRow)]
struct LigneRelance {
    id: Uuid,
    dossier_id: Uuid,
    foyer_id: Uuid,
    palier: i16,
    etat: String,
    montant_du_centimes: i64,
    jours_retard: i32,
    envoi_prevu_le: NaiveDate,
    propose_le: DateTime<Utc>,
    decide_le: Option<DateTime<Utc>>,
    motif_decision: Option<String>,
}

const COLS_RELANCE: &str =
    "id, dossier_id, foyer_id, palier, etat, montant_du_centimes, jours_retard, envoi_prevu_le, propose_le, decide_le, motif_decision";

async fn relance_dto(conn: &mut PgConnection, etab: Uuid, r: &LigneRelance, foyer: &str, jour: NaiveDate) -> Result<RelanceParcoursDto, EntDbError> {
    let suspendue_par = if r.etat == "proposee" { suspension(conn, etab, r.foyer_id, jour).await? } else { None };
    Ok(RelanceParcoursDto {
        id: r.id,
        dossier_id: r.dossier_id,
        foyer_id: r.foyer_id,
        foyer: foyer.to_string(),
        palier: r.palier,
        palier_libelle: libelle_palier(r.palier).to_string(),
        etat: r.etat.clone(),
        montant_du_centimes: r.montant_du_centimes,
        jours_retard: r.jours_retard,
        envoi_prevu_le: r.envoi_prevu_le,
        propose_le: r.propose_le,
        decide_le: r.decide_le,
        decision_direction_requise: palier_direction(r.palier),
        motif_decision: r.motif_decision.clone(),
        suspendue: suspendue_par.is_some(),
        suspendue_par,
    })
}

#[derive(sqlx::FromRow)]
struct LigneSituation {
    id: Uuid,
    foyer_id: Uuid,
    code: String,
    debut_le: NaiveDate,
    fin_le: Option<NaiveDate>,
    motif: String,
    cree_le: DateTime<Utc>,
}

const COLS_SITUATION: &str = "id, foyer_id, code, debut_le, fin_le, motif, cree_le";

fn situation_dto(s: LigneSituation) -> SituationDto {
    SituationDto {
        id: s.id,
        foyer_id: s.foyer_id,
        libelle: libelle_situation(&s.code).to_string(),
        suspend_relances: situation_suspend(&s.code),
        code: s.code,
        debut_le: s.debut_le,
        fin_le: s.fin_le,
        motif: s.motif,
        cree_le: s.cree_le,
    }
}

async fn dossier_dto(conn: &mut PgConnection, etab: Uuid, d: &LigneDossier, jour: NaiveDate) -> Result<DossierRecouvrementDto, EntDbError> {
    let foyer = libelle_foyer(conn, etab, d.foyer_id).await?;
    let relances: Vec<LigneRelance> = sqlx::query_as(&format!(
        "SELECT {COLS_RELANCE} FROM ent_fin_relance_parcours WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY palier"
    ))
    .bind(etab)
    .bind(d.id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut rel = Vec::with_capacity(relances.len());
    for r in &relances {
        rel.push(relance_dto(conn, etab, r, &foyer, jour).await?);
    }
    let situations: Vec<LigneSituation> = sqlx::query_as(&format!(
        "SELECT {COLS_SITUATION} FROM ent_fin_situation WHERE etablissement_id = $1 AND foyer_id = $2 ORDER BY debut_le DESC, cree_le DESC LIMIT 20"
    ))
    .bind(etab)
    .bind(d.foyer_id)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let du: i64 = if d.etat == "ouvert" { impayes_du_foyer(conn, etab, d.foyer_id, jour).await?.iter().map(|i| i.reste).sum() } else { 0 };
    let plan = crate::paiements_plans::plan_en_cours_dto(conn, etab, d.foyer_id).await?;
    Ok(DossierRecouvrementDto {
        id: d.id,
        foyer_id: d.foyer_id,
        foyer,
        etat: d.etat.clone(),
        ouvert_le: d.ouvert_le,
        plus_ancienne_echeance: d.plus_ancienne_echeance,
        montant_du_centimes: du,
        palier_courant: relances.iter().map(|r| r.palier).max(),
        prescription_alerte: d.etat == "ouvert" && jour >= prescription_alerte_le(d.plus_ancienne_echeance),
        prescription_le: prescription_le(d.plus_ancienne_echeance),
        situations: situations.into_iter().map(situation_dto).collect(),
        plan,
        relances: rel,
    })
}

// ── Balayage ────────────────────────────────────────────────────────────────────────────────────────────────────

impl PgEnt {
    /// Ouvre, met à jour et ferme les dossiers, et **propose** (jamais n'envoie) la relance du palier atteint. Idempotent :
    /// un second passage le même jour ne crée rien (une proposition par palier et par dossier). `acteur` absent : le système.
    pub async fn balayer_recouvrement(&self, etab: Uuid, acteur: Option<(Uuid, &str)>, jour: NaiveDate) -> Result<BalayageRelancesDto, EntDbError> {
        let foyers: Vec<(Uuid,)> = {
            let mut tx = self.fin_tx(etab).await?;
            sqlx::query_as(
                "SELECT DISTINCT f.foyer_id FROM ent_fac_facture f
                   JOIN ent_fac_echeance e ON e.etablissement_id = f.etablissement_id AND e.facture_id = f.id
                  WHERE f.etablissement_id = $1 AND f.statut = 'emise' AND f.type_piece = 'facture' AND e.date_echeance <= $2::date + 3
                 UNION
                 SELECT foyer_id FROM ent_fin_dossier_recouvrement WHERE etablissement_id = $1 AND etat = 'ouvert'",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let mut out = BalayageRelancesDto::default();
        for (foyer,) in foyers {
            let mut tx = self.fin_tx(etab).await?;
            verrou_foyer(&mut tx, etab, foyer).await?;
            traiter_foyer(&mut tx, etab, foyer, jour, acteur, &mut out).await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(out)
    }

    /// Balayage lancé par la comptabilité (`POST /paiements/recouvrement/balayage`).
    pub async fn balayer_recouvrement_for_actor(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<BalayageRelancesDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        self.balayer_recouvrement(etab, Some((actor, role)), aujourd_hui()).await
    }

    /// Dossiers de recouvrement (comptabilité, direction). `etat` : `ouvert` (défaut), `clos` ou `tous`.
    pub async fn dossiers_recouvrement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        foyer: Option<Uuid>,
        etat: Option<&str>,
    ) -> Result<Vec<DossierRecouvrementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let etat = etat.unwrap_or("ouvert");
        if !matches!(etat, "ouvert" | "clos" | "tous") {
            return Err(invalide("état : ouvert, clos ou tous"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LigneDossier> = sqlx::query_as(&format!(
            "SELECT {COLS_DOSSIER} FROM ent_fin_dossier_recouvrement
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR foyer_id = $2) AND ($3 = 'tous' OR etat = $3)
              ORDER BY ouvert_le DESC, id LIMIT 300"
        ))
        .bind(etab)
        .bind(foyer)
        .bind(etat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jour = aujourd_hui();
        let mut out = Vec::with_capacity(lignes.len());
        for l in &lignes {
            out.push(dossier_dto(&mut tx, etab, l, jour).await?);
        }
        Ok(out)
    }

    /// Envoie ou annule une proposition de relance. **Aucune relance ne part sans ce geste humain** ; les paliers 3 et 4
    /// sont une décision de la direction.
    pub async fn decider_relance_parcours_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        confirmer: bool,
        motif: Option<&str>,
    ) -> Result<RelanceParcoursDto, EntDbError> {
        self.decider_relance_parcours(etab, actor, role, id, confirmer, motif, aujourd_hui()).await
    }

    pub async fn decider_relance_parcours(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        confirmer: bool,
        motif: Option<&str>,
        jour: NaiveDate,
    ) -> Result<RelanceParcoursDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif trop long"));
        }
        if !confirmer && motif.is_none() {
            return Err(invalide("un motif est obligatoire pour annuler une relance"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let r: LigneRelance = sqlx::query_as(&format!(
            "SELECT {COLS_RELANCE} FROM ent_fin_relance_parcours WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if palier_direction(r.palier) {
            self.fin_exiger(etab, actor, role, Action::FacturationPilotage).await?;
        }
        verrou_foyer(&mut tx, etab, r.foyer_id).await?;
        if r.etat != "proposee" {
            return Err(conflit("relance déjà traitée"));
        }
        let foyer = libelle_foyer(&mut tx, etab, r.foyer_id).await?;
        if confirmer {
            if suspension(&mut tx, etab, r.foyer_id, jour).await?.is_some() {
                return Err(conflit("relance suspendue par une situation ou un plan d'apurement signé"));
            }
            if jour < r.envoi_prevu_le {
                return Err(conflit("envoi trop tôt : attendre le jour prévu de la proposition"));
            }
            if !jour_envoi_autorise(jour, r.palier) {
                return Err(conflit("jour d'envoi non autorisé pour ce palier : ni week-end, ni férié ; jamais un vendredi ni la veille d'un férié aux paliers 2 et 3"));
            }
            let du: i64 = impayes_du_foyer(&mut tx, etab, r.foyer_id, jour).await?.iter().map(|i| i.reste).sum();
            if du <= 0 {
                return Err(conflit("plus rien n'est dû : le compte est régularisé"));
            }
            if comptes_payeurs(&mut tx, etab, r.foyer_id).await?.is_empty() {
                return Err(conflit("aucun payeur identifié sur ce foyer : relance impossible"));
            }
            sqlx::query(
                "UPDATE ent_fin_relance_parcours SET etat = 'envoyee', decide_par = $3, decide_le = now(), decision_direction = $4,
                        montant_du_centimes = $5, motif_decision = $6
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(palier_direction(r.palier))
            .bind(du)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let e = evt(&mut tx, etab, EVT_RELANCE_ENVOYEE, id, r.foyer_id, Some(actor), &[("palier", r.palier.to_string())]).await?;
            let (titre, corps) = texte_notification(r.palier, du);
            // Adressé aux seuls payeurs du foyer : jamais l'élève, un non-payeur ou un professeur (R-F20).
            for payeur in comptes_payeurs(&mut tx, etab, r.foyer_id).await? {
                notifier(&mut tx, etab, payeur, e, "paiements.relance", titre, &corps).await?;
            }
        } else {
            sqlx::query(
                "UPDATE ent_fin_relance_parcours SET etat = 'annulee', decide_par = $3, decide_le = now(), motif_decision = $4
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            evt(&mut tx, etab, EVT_RELANCE_ANNULEE, id, r.foyer_id, Some(actor), &[("palier", r.palier.to_string())]).await?;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, if confirmer { "relance_parcours.envoyer" } else { "relance_parcours.annuler" }, "relance")
                .objet(id)
                .foyer(r.foyer_id)
                .detail(&format!("palier {} ({})", r.palier, libelle_palier(r.palier))),
        )
        .await?;
        let l: LigneRelance =
            sqlx::query_as(&format!("SELECT {COLS_RELANCE} FROM ent_fin_relance_parcours WHERE etablissement_id = $1 AND id = $2"))
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let d = relance_dto(&mut tx, etab, &l, &foyer, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    // ── Situations ──────────────────────────────────────────────────────────────────────────────────────────────

    /// La comptabilité **choisit** une situation (jamais déduite). Un deuil annule les relances en attente : une famille en
    /// deuil n'est jamais relancée.
    pub async fn poser_situation_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, b: &PoserSituationBody) -> Result<SituationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        if !situation_connue(&b.code) {
            return Err(invalide("situation inconnue"));
        }
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(invalide("un motif de 300 caractères au plus est obligatoire"));
        }
        let jour = aujourd_hui();
        let debut = b.debut_le.unwrap_or(jour);
        let mut tx = self.fin_tx(etab).await?;
        foyer_existe(&mut tx, etab, b.foyer_id).await?;
        verrou_foyer(&mut tx, etab, b.foyer_id).await?;
        let (existe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_fin_situation WHERE etablissement_id = $1 AND foyer_id = $2 AND code = $3 AND fin_le IS NULL)",
        )
        .bind(etab)
        .bind(b.foyer_id)
        .bind(&b.code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existe {
            return Err(conflit("cette situation est déjà ouverte pour ce foyer"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_situation (id, etablissement_id, foyer_id, code, debut_le, motif, choisie_par) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.foyer_id)
        .bind(&b.code)
        .bind(debut)
        .bind(motif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if b.code == "deuil" {
            annuler_propositions(&mut tx, etab, b.foyer_id, actor, "situation posée : deuil").await?;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "situation.poser", "situation")
                .objet(id)
                .foyer(b.foyer_id)
                .detail(&format!("situation {} choisie par la comptabilité", b.code)),
        )
        .await?;
        evt(&mut tx, etab, EVT_SITUATION_POSEE, id, b.foyer_id, Some(actor), &[("code", b.code.clone())]).await?;
        let s: LigneSituation = sqlx::query_as(&format!("SELECT {COLS_SITUATION} FROM ent_fin_situation WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(situation_dto(s))
    }

    /// Pose la fin d'une situation (historique conservé).
    pub async fn clore_situation_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, id: Uuid, motif: Option<&str>) -> Result<SituationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer).await?;
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif trop long"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let (foyer, fin): (Uuid, Option<NaiveDate>) =
            sqlx::query_as("SELECT foyer_id, fin_le FROM ent_fin_situation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
        verrou_foyer(&mut tx, etab, foyer).await?;
        if fin.is_some() {
            return Err(conflit("situation déjà close"));
        }
        sqlx::query(
            "UPDATE ent_fin_situation SET fin_le = GREATEST(debut_le, $3), close_par = $4, close_motif = $5 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(aujourd_hui())
        .bind(actor)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(etab, Some(actor), role, Chemin::Finances, "situation.clore", "situation").objet(id).foyer(foyer),
        )
        .await?;
        evt(&mut tx, etab, EVT_SITUATION_CLOSE, id, foyer, Some(actor), &[]).await?;
        let s: LigneSituation = sqlx::query_as(&format!("SELECT {COLS_SITUATION} FROM ent_fin_situation WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(situation_dto(s))
    }

    /// Situations d'un foyer (comptabilité).
    pub async fn situations_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, foyer: Uuid) -> Result<Vec<SituationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire).await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<LigneSituation> = sqlx::query_as(&format!(
            "SELECT {COLS_SITUATION} FROM ent_fin_situation WHERE etablissement_id = $1 AND foyer_id = $2 ORDER BY debut_le DESC, cree_le DESC"
        ))
        .bind(etab)
        .bind(foyer)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(situation_dto).collect())
    }

    /// Vue du payeur : les relances qui lui ont été envoyées et ses plans. Un non-payeur ne voit rien.
    pub async fn mes_relances_for_actor(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<MesRelancesDto, EntDbError> {
        if !matches!(ent_auth::Role::parse(role), Some(ent_auth::Role::Parent | ent_auth::Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        let foyers = self.foyer_ids_payeur(etab, actor).await?;
        let mut tx = self.fin_tx(etab).await?;
        let lignes: Vec<LigneRelance> = sqlx::query_as(&format!(
            "SELECT {COLS_RELANCE} FROM ent_fin_relance_parcours WHERE etablissement_id = $1 AND foyer_id = ANY($2) AND etat = 'envoyee'
              ORDER BY decide_le DESC LIMIT 50"
        ))
        .bind(etab)
        .bind(&foyers)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let jour = aujourd_hui();
        let mut relances = Vec::with_capacity(lignes.len());
        for r in lignes {
            let (difficulte,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_fin_situation WHERE etablissement_id = $1 AND foyer_id = $2 AND code = 'difficulte' AND fin_le IS NULL)",
            )
            .bind(etab)
            .bind(r.foyer_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            relances.push(RelanceFamilleDto {
                id: r.id,
                foyer_id: r.foyer_id,
                palier: r.palier,
                palier_libelle: libelle_palier(r.palier).to_string(),
                montant_du_centimes: r.montant_du_centimes,
                decide_le: r.decide_le,
                plan_possible: r.palier >= 2 || difficulte,
            });
        }
        let _ = jour;
        let plans = crate::paiements_plans::plans_du_payeur(&mut tx, etab, actor, &foyers).await?;
        Ok(MesRelancesDto { relances, plans })
    }
}

async fn annuler_propositions(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, actor: Uuid, motif: &str) -> Result<i64, EntDbError> {
    let r = sqlx::query(
        "UPDATE ent_fin_relance_parcours SET etat = 'annulee', decide_par = $3, decide_le = now(), motif_decision = $4
          WHERE etablissement_id = $1 AND foyer_id = $2 AND etat = 'proposee'",
    )
    .bind(etab)
    .bind(foyer)
    .bind(actor)
    .bind(motif)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(r.rows_affected() as i64)
}

pub(crate) async fn annuler_propositions_foyer(conn: &mut PgConnection, etab: Uuid, foyer: Uuid, actor: Uuid, motif: &str) -> Result<i64, EntDbError> {
    annuler_propositions(conn, etab, foyer, actor, motif).await
}

async fn traiter_foyer(
    conn: &mut PgConnection,
    etab: Uuid,
    foyer: Uuid,
    jour: NaiveDate,
    acteur: Option<(Uuid, &str)>,
    out: &mut BalayageRelancesDto,
) -> Result<(), EntDbError> {
    let (actor, role) = (acteur.map(|a| a.0), acteur.map(|a| a.1).unwrap_or("systeme"));
    let impayes = impayes_du_foyer(conn, etab, foyer, jour).await?;
    let ouvert: Option<LigneDossier> = sqlx::query_as(&format!(
        "SELECT {COLS_DOSSIER} FROM ent_fin_dossier_recouvrement WHERE etablissement_id = $1 AND foyer_id = $2 AND etat = 'ouvert' FOR UPDATE"
    ))
    .bind(etab)
    .bind(foyer)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let du: i64 = impayes.iter().map(|i| i.reste).sum();
    let Some(plus_ancienne) = impayes.iter().map(|i| i.date).min().filter(|_| du > 0) else {
        // Rien n'est plus dû : le dossier se ferme (régularisation) et ses propositions tombent.
        if let Some(d) = ouvert {
            sqlx::query(
                "UPDATE ent_fin_dossier_recouvrement SET etat = 'clos', clos_le = $3, clos_motif = 'compte régularisé' WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(d.id)
            .bind(jour)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            annuler_propositions(conn, etab, foyer, actor.unwrap_or_else(Uuid::nil), "compte régularisé").await?;
            journaliser_tx(conn, &acte_systeme_ou(etab, actor, role, "recouvrement.clore", "dossier_recouvrement").objet(d.id).foyer(foyer).detail("compte régularisé"))
                .await?;
            out.dossiers_clos += 1;
        }
        return Ok(());
    };
    let dossier = match ouvert {
        Some(d) => d,
        None => {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_fin_dossier_recouvrement (id, etablissement_id, foyer_id, ouvert_le, plus_ancienne_echeance) VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(id)
            .bind(etab)
            .bind(foyer)
            .bind(jour)
            .bind(plus_ancienne)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            journaliser_tx(conn, &acte_systeme_ou(etab, actor, role, "recouvrement.ouvrir", "dossier_recouvrement").objet(id).foyer(foyer)).await?;
            out.dossiers_ouverts += 1;
            LigneDossier { id, foyer_id: foyer, etat: "ouvert".into(), ouvert_le: jour, plus_ancienne_echeance: plus_ancienne, prescription_alerte_le: None }
        }
    };
    // Alerte de prescription (R-P14) : levée une fois.
    if jour >= prescription_alerte_le(dossier.plus_ancienne_echeance) && dossier.prescription_alerte_le.is_none() {
        sqlx::query("UPDATE ent_fin_dossier_recouvrement SET prescription_alerte_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(dossier.id)
            .bind(jour)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        evt(conn, etab, EVT_PRESCRIPTION_ALERTE, dossier.id, foyer, actor, &[]).await?;
        journaliser_tx(conn, &acte_systeme_ou(etab, actor, role, "recouvrement.prescription_alerte", "dossier_recouvrement").objet(dossier.id).foyer(foyer)
            .detail("plus ancienne échéance impayée à 18 mois : agir avant la prescription"))
        .await?;
        out.alertes_prescription += 1;
    }
    let retard = (jour - plus_ancienne).num_days();
    let Some(palier) = palier_atteint(retard) else { return Ok(()) };
    if suspension(conn, etab, foyer, jour).await?.is_some() {
        out.suspendus += 1;
        return Ok(());
    }
    // Une proposition par palier et par dossier ; on propose le palier atteint s'il n'existe pas déjà (FD-04).
    let id = Uuid::new_v4();
    let r = sqlx::query(
        "INSERT INTO ent_fin_relance_parcours (id, etablissement_id, dossier_id, foyer_id, palier, montant_du_centimes, jours_retard, envoi_prevu_le)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
         ON CONFLICT (etablissement_id, dossier_id, palier) DO NOTHING",
    )
    .bind(id)
    .bind(etab)
    .bind(dossier.id)
    .bind(foyer)
    .bind(palier)
    .bind(du)
    .bind(retard as i32)
    .bind(prochain_jour_envoi(jour, palier))
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    if r.rows_affected() == 1 {
        evt(conn, etab, EVT_RELANCE_PROPOSEE, id, foyer, actor, &[("palier", palier.to_string())]).await?;
        journaliser_tx(conn, &acte_systeme_ou(etab, actor, role, "relance_parcours.proposer", "relance").objet(id).foyer(foyer)
            .detail(&format!("palier {palier} proposé (aucun envoi sans confirmation humaine)")))
        .await?;
        out.propositions += 1;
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
    fn paliers_selon_le_retard() {
        assert_eq!(palier_atteint(-4), None);
        assert_eq!(palier_atteint(-3), Some(0));
        assert_eq!(palier_atteint(0), Some(0));
        assert_eq!(palier_atteint(6), Some(0));
        assert_eq!(palier_atteint(7), Some(1));
        assert_eq!(palier_atteint(30), Some(2));
        assert_eq!(palier_atteint(60), Some(3));
        assert_eq!(palier_atteint(90), Some(4));
        assert_eq!(palier_atteint(400), Some(4));
        assert!(!palier_direction(2) && palier_direction(3) && palier_direction(4));
    }

    #[test]
    fn jours_feries_francais() {
        assert!(est_ferie(d(2027, 1, 1)));
        assert!(est_ferie(d(2027, 3, 29)), "lundi de Pâques 2027");
        assert!(est_ferie(d(2027, 5, 6)), "Ascension 2027");
        assert!(est_ferie(d(2027, 5, 17)), "lundi de Pentecôte 2027");
        assert!(est_ferie(d(2026, 12, 25)));
        assert!(!est_ferie(d(2026, 12, 18)));
        assert_eq!(paques(2026), d(2026, 4, 5));
    }

    #[test]
    fn jamais_un_vendredi_ni_la_veille_d_un_ferie_pour_les_paliers_2_et_3() {
        // Vendredi 18 décembre 2026.
        assert!(!jour_envoi_autorise(d(2026, 12, 18), 2));
        assert!(!jour_envoi_autorise(d(2026, 12, 18), 3));
        assert!(jour_envoi_autorise(d(2026, 12, 18), 1), "le vendredi reste permis aux paliers 0, 1 et 4");
        // Jeudi 24 décembre 2026 : veille de Noël.
        assert!(!jour_envoi_autorise(d(2026, 12, 24), 2));
        assert!(jour_envoi_autorise(d(2026, 12, 24), 1));
        // Week-end et férié : jamais.
        assert!(!jour_envoi_autorise(d(2026, 12, 19), 0));
        assert!(!jour_envoi_autorise(d(2026, 12, 25), 1));
        // Jeudi 17 décembre : permis.
        assert!(jour_envoi_autorise(d(2026, 12, 17), 3));
        // Prochain jour : le vendredi 18 passe au lundi 21.
        assert_eq!(prochain_jour_envoi(d(2026, 12, 18), 2), d(2026, 12, 21));
    }

    #[test]
    fn prescription_alerte_a_18_mois_prescription_a_24() {
        let p = d(2025, 1, 31);
        assert_eq!(prescription_alerte_le(p), d(2026, 7, 31));
        assert_eq!(prescription_le(p), d(2027, 1, 31));
    }

    #[test]
    fn seules_les_situations_de_blocage_suspendent() {
        for c in ["deuil", "conflit_parental", "procedure", "contestation", "plan"] {
            assert!(situation_suspend(c), "{c}");
        }
        for c in ["oubli", "difficulte", "autre"] {
            assert!(!situation_suspend(c), "{c}");
        }
        assert!(situation_connue("deuil") && !situation_connue("faillite"));
    }

    #[test]
    fn aucun_texte_de_relance_ne_parle_de_frais_ni_ne_nomme_l_eleve() {
        for p in 0..=4 {
            let (titre, corps) = texte_notification(p, 12_345);
            let t = format!("{titre} {corps}").to_lowercase();
            assert!(!t.contains("frais") && !t.contains("pénalit") && !t.contains("majoration"), "palier {p}");
            assert!(t.contains("123,45"), "palier {p}");
        }
    }
}
