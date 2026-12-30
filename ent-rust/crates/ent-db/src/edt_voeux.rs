#![allow(clippy::too_many_arguments, clippy::type_complexity)]
//! Socle 10 (emploi du temps), lot T6 — **campagne de vœux des professeurs** (`docs/socles/10_EMPLOI_DU_TEMPS.md` §12.1 à
//! §12.3, §12.5, EDT-140 à EDT-146, EDT-197).
//!
//! | Action | Fonction | Droit |
//! |---|---|---|
//! | 140 créer, ouvrir une campagne | [`PgEnt::edt_voeu_campagne_creer`], [`PgEnt::edt_voeu_campagne_ouvrir`] | `edt.voeux_gerer` |
//! | 141 saisir, modifier, retirer ses vœux ; répondre « rien à demander » | [`PgEnt::edt_voeu_poser`], [`PgEnt::edt_voeu_modifier`], [`PgEnt::edt_voeu_retirer`] | `edt.voeux_saisir` |
//! | 141 reprendre ceux de l'an passé | [`PgEnt::edt_voeux_reconduction_propositions`], [`PgEnt::edt_voeu_reconduire`] | `edt.voeux_saisir` |
//! | 142 relancer les retardataires | [`PgEnt::edt_voeu_campagne_relancer`] | `edt.voeux_gerer` |
//! | 143 synthèse (sans écriture) | [`PgEnt::edt_voeux_synthese`], [`PgEnt::edt_voeux_lister_campagne`] | `edt.voeux_gerer` |
//! | 144 arbitrer | [`PgEnt::edt_voeu_arbitrer`] | `edt.voeux_arbitrer` |
//! | 145 voir le retour sur ses vœux | [`PgEnt::edt_voeux_mes`] | `edt.voeux_saisir` |
//! | 146 clore | [`PgEnt::edt_voeu_campagne_clore`] | `edt.voeux_gerer` |
//!
//! **Un professeur ne lit jamais les vœux d'un collègue** : toutes ses lectures sont filtrées sur son propre compte, quel que soit
//! le paramètre reçu. Le motif codé et le commentaire d'autrui ne sont lus que par `edt.voeux_gerer`.
//! **Aucune donnée de santé** : le motif est un code parmi cinq ; le commentaire est limité à 300 caractères (la consigne de
//! la campagne dit de ne rien y mettre de médical ni de privé).
//! **Budget** : `plafond` vœux par professeur (défaut 5) ; les indisponibilités à motif statutaire, les créneaux RCD et la
//! réponse « rien à demander » ne le consomment pas (R-E28).
//! **Figé à la clôture** : plus aucun vœu ne s'ajoute ni ne change (déclencheur de la base).
//! Limites : la relance automatique avant la clôture et l'invitation (socle 8) ne sont pas branchées à un ordonnanceur : la
//! relance est un appel (`relancer`) qui journalise et publie l'événement ; les codes de créneaux ne sont pas vérifiés contre
//! la grille ; `satisfaction` et `raison_code` sont posés par la génération (T8b), seulement lus ici.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::AggregateKind;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, publier_agg, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const EVT_CAMPAGNE_OUVERTE: &str = "edt.voeux_campagne_ouverte";
pub const EVT_CAMPAGNE_RELANCEE: &str = "edt.voeux_campagne_relancee";
pub const EVT_CAMPAGNE_CLOSE: &str = "edt.voeux_campagne_close";
pub const EVT_VOEU_ARBITRE: &str = "edt.voeu_arbitre";

pub const NATURES_VOEU: [&str; 11] = [
    "indisponibilite",
    "demi_journee_libre",
    "pas_premiere_heure",
    "pas_derniere_heure",
    "regrouper_jours",
    "trous_max",
    "pause",
    "salle_preferee",
    "rcd_disponibilite",
    "aucun",
    "autre",
];
pub const MOTIFS: [&str; 5] = [
    "service_partage",
    "temps_partiel",
    "decharge",
    "formation",
    "autre",
];

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, PartialEq, Eq)]
pub struct Campagne {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    pub consignes: String,
    pub plafond: i16,
    pub etat: String,
    pub limite_le: Option<NaiveDate>,
    pub ouverte_le: Option<DateTime<Utc>>,
    pub close_le: Option<DateTime<Utc>>,
    pub derniere_relance_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CmdCampagne {
    pub annee_id: Uuid,
    pub libelle: String,
    #[serde(default)]
    pub consignes: Option<String>,
    #[serde(default)]
    pub plafond: Option<i16>,
    #[serde(default)]
    pub limite_le: Option<NaiveDate>,
}

/// Un vœu tel que son auteur le voit (commentaire et motif compris).
#[derive(Debug, Clone, Serialize, Deserialize, FromRow, PartialEq, Eq)]
pub struct Voeu {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub agent_user_id: Uuid,
    pub nature: String,
    pub jour_semaine: Option<i16>,
    pub creneau_code: Option<String>,
    pub creneau_fin_code: Option<String>,
    pub demi_journee: Option<String>,
    pub valeur: Option<i16>,
    pub salle_id: Option<Uuid>,
    pub priorite: i16,
    pub motif_code: Option<String>,
    pub commentaire: Option<String>,
    pub statutaire: bool,
    pub arbitrage: String,
    pub reponse: Option<String>,
    pub satisfaction: Option<String>,
    pub raison_code: Option<String>,
    pub reconduit_de_voeu_id: Option<Uuid>,
    pub retire_le: Option<DateTime<Utc>>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CmdVoeu {
    pub nature: String,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub creneau_code: Option<String>,
    #[serde(default)]
    pub creneau_fin_code: Option<String>,
    #[serde(default)]
    pub demi_journee: Option<String>,
    #[serde(default)]
    pub valeur: Option<i16>,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub priorite: Option<i16>,
    #[serde(default)]
    pub motif_code: Option<String>,
    #[serde(default)]
    pub commentaire: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Relance {
    pub concernes: i64,
    pub repondants: i64,
    /// Professeurs concernés sans aucune réponse : destinataires de la relance (socle 8).
    pub retardataires: Vec<Uuid>,
    /// Noms des retardataires, par ordre alphabétique (affichage).
    pub retardataires_noms: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DemandePlage {
    pub jour_semaine: Option<i16>,
    pub demi_journee: Option<String>,
    pub creneau_code: Option<String>,
    pub nature: String,
    pub nb: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct LigneAgent {
    pub agent_user_id: Uuid,
    pub nom: String,
    pub nb_voeux: i64,
    pub nb_statutaires: i64,
    pub nb_en_attente: i64,
}

/// Deux vœux d'un même professeur qui se contredisent (même jour et même demi-journée ou même créneau).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Contradiction {
    pub agent_user_id: Uuid,
    pub voeu_a: Uuid,
    pub voeu_b: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyntheseVoeux {
    pub campagne: Campagne,
    pub concernes: i64,
    pub repondants: i64,
    pub en_attente: i64,
    pub plages_demandees: Vec<DemandePlage>,
    pub par_agent: Vec<LigneAgent>,
    pub contradictions: Vec<Contradiction>,
}

const COLS_VOEU: &str = "id, campagne_id, agent_user_id, nature, jour_semaine, creneau_code, creneau_fin_code, demi_journee,
    valeur, salle_id, priorite, motif_code, commentaire, statutaire, arbitrage, reponse, satisfaction, raison_code,
    reconduit_de_voeu_id, retire_le, cree_le";
const COLS_CAMPAGNE: &str = "id, annee_id, libelle, consignes, plafond, etat, limite_le, ouverte_le, close_le, derniere_relance_le";

fn texte(s: &Option<String>, max: usize) -> Result<Option<String>, EntDbError> {
    match s.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if t.chars().count() <= max => Ok(Some(t.to_string())),
        _ => Err(invalide()),
    }
}

/// Voeu normalisé (sans base) : (commentaire, priorité, statutaire, arbitrage initial).
pub fn verifier_voeu(c: &CmdVoeu) -> Result<(Option<String>, i16, bool, &'static str), EntDbError> {
    if !NATURES_VOEU.contains(&c.nature.as_str()) {
        return Err(invalide());
    }
    if let Some(j) = c.jour_semaine {
        if !(1..=7).contains(&j) {
            return Err(invalide());
        }
    }
    if let Some(d) = c.demi_journee.as_deref() {
        if !matches!(d, "matin" | "apres_midi") {
            return Err(invalide());
        }
    }
    for x in [&c.creneau_code, &c.creneau_fin_code].into_iter().flatten() {
        let n = x.trim().chars().count();
        if n == 0 || n > 20 {
            return Err(invalide());
        }
    }
    let priorite = c.priorite.unwrap_or(3);
    if !(1..=5).contains(&priorite) {
        return Err(invalide());
    }
    let n = c.nature.as_str();
    if (n == "indisponibilite") != c.motif_code.is_some() {
        return Err(invalide());
    }
    if let Some(m) = c.motif_code.as_deref() {
        if !MOTIFS.contains(&m) {
            return Err(invalide());
        }
    }
    let ok = match n {
        "indisponibilite" => c.jour_semaine.is_some() || c.demi_journee.is_some(),
        "demi_journee_libre" => c.jour_semaine.is_some() && c.demi_journee.is_some(),
        "pas_premiere_heure" | "pas_derniere_heure" => c.jour_semaine.is_some(),
        "regrouper_jours" => c.valeur.is_some_and(|v| (1..=7).contains(&v)),
        "trous_max" => c.valeur.is_some_and(|v| (0..=12).contains(&v)),
        "pause" => c.valeur.is_some_and(|v| (1..=480).contains(&v)),
        "salle_preferee" => c.salle_id.is_some(),
        "rcd_disponibilite" => c.jour_semaine.is_some() && c.creneau_code.is_some(),
        _ => true,
    };
    if !ok {
        return Err(invalide());
    }
    let commentaire = texte(&c.commentaire, 300)?;
    let statutaire =
        n == "indisponibilite" && c.motif_code.as_deref().is_some_and(|m| m != "autre");
    Ok((
        commentaire,
        priorite,
        statutaire,
        if statutaire {
            "accepte_dur"
        } else {
            "en_attente"
        },
    ))
}

/// Un vœu consomme le budget s'il n'est ni statutaire, ni RCD, ni la réponse « aucun ».
fn consomme_budget(nature: &str, statutaire: bool) -> bool {
    !statutaire && nature != "rcd_disponibilite" && nature != "aucun"
}

/// Deux vœux se contredisent : une indisponibilité (ou demi-journée libre) et un créneau RCD ou une préférence de présence le
/// même jour et la même demi-journée ; ou « demi-journée libre » et « indisponibilité » inversées ne sont pas des contradictions.
pub fn se_contredisent(a: &Voeu, b: &Voeu) -> bool {
    let libre = |v: &Voeu| matches!(v.nature.as_str(), "indisponibilite" | "demi_journee_libre");
    let presence = |v: &Voeu| v.nature == "rcd_disponibilite";
    let (l, p) = if libre(a) && presence(b) {
        (a, b)
    } else if libre(b) && presence(a) {
        (b, a)
    } else {
        return false;
    };
    if l.jour_semaine.is_some() && p.jour_semaine.is_some() && l.jour_semaine != p.jour_semaine {
        return false;
    }
    match (&l.demi_journee, &p.demi_journee) {
        (Some(x), Some(y)) if x != y => return false,
        _ => {}
    }
    match (&l.creneau_code, &p.creneau_code) {
        (Some(x), Some(y)) if x != y => return false,
        _ => {}
    }
    l.jour_semaine.is_some() || p.jour_semaine.is_some()
}

async fn journal(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    campagne: Uuid,
    voeu: Option<Uuid>,
    agent: Option<Uuid>,
    evenement: &str,
    code: Option<&str>,
    par: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_edt_voeu_journal (id, etablissement_id, campagne_id, voeu_id, agent_user_id, evenement, code, par, le)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8, clock_timestamp())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(campagne)
    .bind(voeu)
    .bind(agent)
    .bind(evenement)
    .bind(code)
    .bind(par)
    .execute(&mut **tx)
    .await
    .map_err(db)?;
    Ok(())
}

async fn charger_campagne(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Campagne, EntDbError> {
    let sql = format!(
        "SELECT {COLS_CAMPAGNE} FROM ent_edt_voeu_campagne WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Le professeur est concerné : il a un service d'enseignement dans l'année (socle 6, interventions prévues).
async fn concerne(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    annee: Uuid,
    user: Uuid,
) -> Result<bool, EntDbError> {
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_service_enseignement WHERE etablissement_id = $1 AND annee_id = $2 AND prof_user_id = $3",
    )
    .bind(etab)
    .bind(annee)
    .bind(user)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    Ok(n > 0)
}

async fn professeurs_concernes(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    annee: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT prof_user_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY 1",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

async fn repondants(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT agent_user_id FROM ent_edt_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL
          ORDER BY 1",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

/// Noms affichables des comptes (nom d'usage, à défaut l'adresse).
async fn noms_agents(
    tx: &mut TenantTx<'_>,
    ids: &[Uuid],
) -> Result<BTreeMap<Uuid, String>, EntDbError> {
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, coalesce(nullif(btrim(display_name), ''), email) FROM ent_user WHERE id = ANY($1)",
    )
    .bind(ids)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

/// La campagne accepte des saisies : ouverte, et la date limite (jour de l'établissement) n'est pas passée.
async fn exiger_saisie_ouverte(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    c: &Campagne,
) -> Result<(), EntDbError> {
    if c.etat != "ouverte" {
        return Err(conflit());
    }
    if let Some(limite) = c.limite_le {
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(etab)
            .fetch_one(&mut **tx)
            .await
            .map_err(db)?;
        if jour > limite {
            return Err(conflit());
        }
    }
    Ok(())
}

async fn budget_utilise(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    campagne: Uuid,
    agent: Uuid,
    sauf: Option<Uuid>,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_edt_voeu
          WHERE etablissement_id = $1 AND campagne_id = $2 AND agent_user_id = $3 AND retire_le IS NULL
            AND NOT statutaire AND nature NOT IN ('rcd_disponibilite', 'aucun') AND ($4::uuid IS NULL OR id <> $4)",
    )
    .bind(etab)
    .bind(campagne)
    .bind(agent)
    .bind(sauf)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)
}

async fn salle_ok(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    salle: Option<Uuid>,
) -> Result<(), EntDbError> {
    if let Some(s) = salle {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_salle WHERE id = $1 AND etablissement_id = $2",
        )
        .bind(s)
        .bind(etab)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        if n == 0 {
            return Err(invalide());
        }
    }
    Ok(())
}

impl PgEnt {
    /// EDT-140 : crée une campagne (brouillon) pour une année. 409 s'il en existe déjà une non close pour cette année.
    pub async fn edt_voeu_campagne_creer(
        &self,
        a: &Acteur<'_>,
        cmd: &CmdCampagne,
    ) -> Result<Campagne, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxGerer).await?;
        let libelle = cmd.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 160 {
            return Err(invalide());
        }
        let consignes = texte(&cmd.consignes, 600)?.unwrap_or_default();
        let plafond = cmd.plafond.unwrap_or(5);
        if !(1..=20).contains(&plafond) {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_annee_scolaire WHERE id = $1 AND etablissement_id = $2",
        )
        .bind(cmd.annee_id)
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        let en_cours: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_edt_voeu_campagne WHERE etablissement_id = $1 AND annee_id = $2 AND etat <> 'close'",
        )
        .bind(e)
        .bind(cmd.annee_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if en_cours > 0 {
            return Err(conflit());
        }
        let id = Uuid::new_v4();
        let sql = format!(
            "INSERT INTO ent_edt_voeu_campagne (id, etablissement_id, annee_id, libelle, consignes, plafond, limite_le, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8) RETURNING {COLS_CAMPAGNE}"
        );
        let c: Campagne = sqlx::query_as(&sql)
            .bind(id)
            .bind(e)
            .bind(cmd.annee_id)
            .bind(libelle)
            .bind(&consignes)
            .bind(plafond)
            .bind(cmd.limite_le)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            id,
            None,
            None,
            "campagne_creee",
            None,
            a.user_id,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Campagnes de l'établissement (récentes d'abord), lisibles par la direction, le secrétariat et les professeurs.
    pub async fn edt_voeu_campagnes_lister(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<Campagne>, EntDbError> {
        let gere = self.edt_peut(a, Action::EdtVoeuxGerer).await?;
        if !gere {
            self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        // Un professeur ne voit pas les brouillons.
        let sql = format!(
            "SELECT {COLS_CAMPAGNE} FROM ent_edt_voeu_campagne WHERE etablissement_id = $1 AND ($2 OR etat <> 'brouillon')
              ORDER BY cree_le DESC, id"
        );
        sqlx::query_as(&sql)
            .bind(e)
            .bind(gere)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// EDT-140 : ouvre la campagne. Les professeurs concernés sont invités (événement, socle 8).
    pub async fn edt_voeu_campagne_ouvrir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Campagne, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, id, true).await?;
        if c.etat != "brouillon" {
            return Err(conflit());
        }
        let invites = professeurs_concernes(&mut tx, e, c.annee_id).await?;
        let sql = format!(
            "UPDATE ent_edt_voeu_campagne SET etat = 'ouverte', ouverte_le = now(), ouverte_par = $3
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_CAMPAGNE}"
        );
        let ouverte: Campagne = sqlx::query_as(&sql)
            .bind(e)
            .bind(id)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            id,
            None,
            None,
            "campagne_ouverte",
            None,
            a.user_id,
        )
        .await?;
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_CAMPAGNE_OUVERTE,
            id,
            json!({ "campagne_id": id, "annee_id": c.annee_id, "limite_le": c.limite_le, "invites": invites }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(ouverte)
    }

    /// EDT-142 : retardataires (concernés sans aucune réponse) ; journalise et publie l'événement de relance.
    pub async fn edt_voeu_campagne_relancer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Relance, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, id, true).await?;
        if c.etat != "ouverte" {
            return Err(conflit());
        }
        let concernes = professeurs_concernes(&mut tx, e, c.annee_id).await?;
        let reponses = repondants(&mut tx, e, id).await?;
        let retardataires: Vec<Uuid> = concernes
            .iter()
            .filter(|p| !reponses.contains(p))
            .copied()
            .collect();
        sqlx::query("UPDATE ent_edt_voeu_campagne SET derniere_relance_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            id,
            None,
            None,
            "relance",
            Some(&retardataires.len().to_string()),
            a.user_id,
        )
        .await?;
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_CAMPAGNE_RELANCEE,
            id,
            json!({ "campagne_id": id, "limite_le": c.limite_le, "retardataires": retardataires }),
        )
        .await?;
        let mut retardataires_noms: Vec<String> = noms_agents(&mut tx, &retardataires)
            .await?
            .into_values()
            .collect();
        retardataires_noms.sort_by_key(|n| n.to_lowercase());
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(Relance {
            concernes: concernes.len() as i64,
            repondants: concernes.len() as i64 - retardataires.len() as i64,
            retardataires,
            retardataires_noms,
        })
    }

    /// EDT-146 : clôt la campagne ; les vœux sont figés pour la génération. Rend la campagne close.
    pub async fn edt_voeu_campagne_clore(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Campagne, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, id, true).await?;
        if c.etat != "ouverte" {
            return Err(conflit());
        }
        let sql = format!(
            "UPDATE ent_edt_voeu_campagne SET etat = 'close', close_le = now(), close_par = $3
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_CAMPAGNE}"
        );
        let close: Campagne = sqlx::query_as(&sql)
            .bind(e)
            .bind(id)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            id,
            None,
            None,
            "campagne_close",
            None,
            a.user_id,
        )
        .await?;
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_CAMPAGNE_CLOSE,
            id,
            json!({ "campagne_id": id, "annee_id": c.annee_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(close)
    }

    /// EDT-141 : pose un vœu **pour soi** (jamais pour un collègue). 403 si le professeur n'est pas concerné ; 409 si la
    /// campagne n'est pas ouverte (ou sa date limite passée) ou si le budget est épuisé.
    pub async fn edt_voeu_poser(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
        cmd: &CmdVoeu,
    ) -> Result<Voeu, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        let (commentaire, priorite, statutaire, arbitrage) = verifier_voeu(cmd)?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, campagne_id, true).await?;
        if c.etat == "brouillon" {
            return Err(introuvable());
        }
        if !concerne(&mut tx, e, c.annee_id, a.user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        exiger_saisie_ouverte(&mut tx, e, &c).await?;
        salle_ok(&mut tx, e, cmd.salle_id).await?;
        let v = inserer_voeu(
            &mut tx,
            a,
            &c,
            cmd,
            commentaire,
            priorite,
            statutaire,
            arbitrage,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// EDT-141 : modifie un de SES vœux (les champs sont remplacés ; l'arbitrage repart de l'état initial). 404 si le vœu
    /// n'est pas à l'appelant : l'existence d'un vœu de collègue n'est jamais révélée.
    pub async fn edt_voeu_modifier(
        &self,
        a: &Acteur<'_>,
        voeu_id: Uuid,
        cmd: &CmdVoeu,
    ) -> Result<Voeu, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        let (commentaire, priorite, statutaire, arbitrage) = verifier_voeu(cmd)?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let campagne_id: Uuid = sqlx::query_scalar(
            "SELECT campagne_id FROM ent_edt_voeu
              WHERE etablissement_id = $1 AND id = $2 AND agent_user_id = $3 AND retire_le IS NULL FOR UPDATE",
        )
        .bind(e)
        .bind(voeu_id)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let c = charger_campagne(&mut tx, e, campagne_id, true).await?;
        exiger_saisie_ouverte(&mut tx, e, &c).await?;
        salle_ok(&mut tx, e, cmd.salle_id).await?;
        if consomme_budget(&cmd.nature, statutaire) {
            let utilises =
                budget_utilise(&mut tx, e, campagne_id, a.user_id, Some(voeu_id)).await?;
            if utilises >= i64::from(c.plafond) {
                return Err(conflit());
            }
        }
        let sql = format!(
            "UPDATE ent_edt_voeu SET nature = $4, jour_semaine = $5, creneau_code = $6, creneau_fin_code = $7,
                    demi_journee = $8, valeur = $9, salle_id = $10, priorite = $11, motif_code = $12, commentaire = $13,
                    statutaire = $14, arbitrage = $15, arbitre_par = NULL, arbitre_le = NULL, reponse = NULL, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND agent_user_id = $3 RETURNING {COLS_VOEU}"
        );
        let v: Voeu = sqlx::query_as(&sql)
            .bind(e)
            .bind(voeu_id)
            .bind(a.user_id)
            .bind(&cmd.nature)
            .bind(cmd.jour_semaine)
            .bind(cmd.creneau_code.as_deref().map(str::trim))
            .bind(cmd.creneau_fin_code.as_deref().map(str::trim))
            .bind(cmd.demi_journee.as_deref())
            .bind(cmd.valeur)
            .bind(cmd.salle_id)
            .bind(priorite)
            .bind(cmd.motif_code.as_deref())
            .bind(commentaire)
            .bind(statutaire)
            .bind(arbitrage)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            campagne_id,
            Some(voeu_id),
            Some(a.user_id),
            "voeu_modifie",
            Some(&cmd.nature),
            a.user_id,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// EDT-141 : retire un de SES vœux (la ligne reste, marquée retirée).
    pub async fn edt_voeu_retirer(&self, a: &Acteur<'_>, voeu_id: Uuid) -> Result<(), EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let campagne_id: Uuid = sqlx::query_scalar(
            "SELECT campagne_id FROM ent_edt_voeu
              WHERE etablissement_id = $1 AND id = $2 AND agent_user_id = $3 AND retire_le IS NULL FOR UPDATE",
        )
        .bind(e)
        .bind(voeu_id)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let c = charger_campagne(&mut tx, e, campagne_id, true).await?;
        exiger_saisie_ouverte(&mut tx, e, &c).await?;
        sqlx::query("UPDATE ent_edt_voeu SET retire_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(voeu_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            campagne_id,
            Some(voeu_id),
            Some(a.user_id),
            "voeu_retire",
            None,
            a.user_id,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EDT-141, EDT-145 : MES vœux d'une campagne (arbitrage, réponse, satisfaction, raison). Jamais ceux d'un autre.
    pub async fn edt_voeux_mes(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
    ) -> Result<Vec<Voeu>, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, campagne_id, false).await?;
        if c.etat == "brouillon" {
            return Err(introuvable());
        }
        let sql = format!(
            "SELECT {COLS_VOEU} FROM ent_edt_voeu
              WHERE etablissement_id = $1 AND campagne_id = $2 AND agent_user_id = $3 AND retire_le IS NULL
              ORDER BY priorite, cree_le, id"
        );
        sqlx::query_as(&sql)
            .bind(e)
            .bind(campagne_id)
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// EDT-141 : vœux de la dernière campagne close d'une AUTRE année, à proposer à la reconduction (ceux de l'appelant
    /// seulement, pas déjà reconduits dans la campagne cible).
    pub async fn edt_voeux_reconduction_propositions(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
    ) -> Result<Vec<Voeu>, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, campagne_id, false).await?;
        if c.etat == "brouillon" {
            return Err(introuvable());
        }
        let sql = format!(
            "SELECT {COLS_VOEU} FROM ent_edt_voeu v
              WHERE v.etablissement_id = $1 AND v.agent_user_id = $3 AND v.retire_le IS NULL AND v.nature <> 'aucun'
                AND v.campagne_id = (SELECT p.id FROM ent_edt_voeu_campagne p
                                      WHERE p.etablissement_id = $1 AND p.etat = 'close' AND p.annee_id <> $4
                                      ORDER BY p.close_le DESC LIMIT 1)
                AND NOT EXISTS (SELECT 1 FROM ent_edt_voeu r WHERE r.etablissement_id = $1 AND r.campagne_id = $2
                                   AND r.reconduit_de_voeu_id = v.id AND r.retire_le IS NULL)
              ORDER BY v.priorite, v.cree_le, v.id"
        );
        sqlx::query_as(&sql)
            .bind(e)
            .bind(campagne_id)
            .bind(a.user_id)
            .bind(c.annee_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// Reconduit un de mes vœux d'une campagne close d'une autre année. Une indisponibilité statutaire est reconduite
    /// **en attente** (une décision de temps partiel ou de décharge vaut pour une année : à confirmer). 409 si déjà reconduit.
    pub async fn edt_voeu_reconduire(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
        source_voeu_id: Uuid,
    ) -> Result<Voeu, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxSaisir).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let c = charger_campagne(&mut tx, e, campagne_id, true).await?;
        if c.etat == "brouillon" {
            return Err(introuvable());
        }
        if !concerne(&mut tx, e, c.annee_id, a.user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        exiger_saisie_ouverte(&mut tx, e, &c).await?;
        let sql = format!(
            "SELECT {COLS_VOEU} FROM ent_edt_voeu v
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.agent_user_id = $3 AND v.retire_le IS NULL AND v.nature <> 'aucun'
                AND EXISTS (SELECT 1 FROM ent_edt_voeu_campagne p WHERE p.id = v.campagne_id AND p.etablissement_id = $1
                               AND p.etat = 'close' AND p.annee_id <> $4)"
        );
        let src: Voeu = sqlx::query_as(&sql)
            .bind(e)
            .bind(source_voeu_id)
            .bind(a.user_id)
            .bind(c.annee_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_edt_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND reconduit_de_voeu_id = $3
                AND retire_le IS NULL",
        )
        .bind(e)
        .bind(campagne_id)
        .bind(source_voeu_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja > 0 {
            return Err(conflit());
        }
        salle_ok(&mut tx, e, src.salle_id)
            .await
            .map_err(|_| conflit())?;
        let cmd = CmdVoeu {
            nature: src.nature.clone(),
            jour_semaine: src.jour_semaine,
            creneau_code: src.creneau_code.clone(),
            creneau_fin_code: src.creneau_fin_code.clone(),
            demi_journee: src.demi_journee.clone(),
            valeur: src.valeur,
            salle_id: src.salle_id,
            priorite: Some(src.priorite),
            motif_code: src.motif_code.clone(),
            commentaire: src.commentaire.clone(),
        };
        let (commentaire, priorite, statutaire, _) = verifier_voeu(&cmd)?;
        let v = inserer_voeu(
            &mut tx,
            a,
            &c,
            &cmd,
            commentaire,
            priorite,
            statutaire,
            "en_attente",
            Some(source_voeu_id),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// EDT-143 : tous les vœux d'une campagne (motif et commentaire compris), filtrables par professeur. Direction et
    /// secrétariat seulement.
    pub async fn edt_voeux_lister_campagne(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
        agent: Option<Uuid>,
    ) -> Result<Vec<Voeu>, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        charger_campagne(&mut tx, e, campagne_id, false).await?;
        let sql = format!(
            "SELECT {COLS_VOEU} FROM ent_edt_voeu
              WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL AND ($3::uuid IS NULL OR agent_user_id = $3)
              ORDER BY agent_user_id, priorite, cree_le, id"
        );
        sqlx::query_as(&sql)
            .bind(e)
            .bind(campagne_id)
            .bind(agent)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// EDT-143 : synthèse, sans écriture : plages très demandées, vœux par professeur, vœux en attente, contradictions.
    pub async fn edt_voeux_synthese(
        &self,
        a: &Acteur<'_>,
        campagne_id: Uuid,
    ) -> Result<SyntheseVoeux, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let campagne = charger_campagne(&mut tx, e, campagne_id, false).await?;
        let concernes = professeurs_concernes(&mut tx, e, campagne.annee_id).await?;
        let reponses = repondants(&mut tx, e, campagne_id).await?;
        let sql = format!(
            "SELECT {COLS_VOEU} FROM ent_edt_voeu
              WHERE etablissement_id = $1 AND campagne_id = $2 AND retire_le IS NULL ORDER BY agent_user_id, cree_le, id"
        );
        let voeux: Vec<Voeu> = sqlx::query_as(&sql)
            .bind(e)
            .bind(campagne_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut plages: BTreeMap<(Option<i16>, Option<String>, Option<String>, String), i64> =
            BTreeMap::new();
        let mut agents: BTreeMap<Uuid, LigneAgent> = BTreeMap::new();
        let mut en_attente = 0;
        for v in voeux.iter().filter(|v| v.nature != "aucun") {
            if matches!(
                v.nature.as_str(),
                "indisponibilite"
                    | "demi_journee_libre"
                    | "pas_premiere_heure"
                    | "pas_derniere_heure"
            ) {
                *plages
                    .entry((
                        v.jour_semaine,
                        v.demi_journee.clone(),
                        v.creneau_code.clone(),
                        v.nature.clone(),
                    ))
                    .or_default() += 1;
            }
            let l = agents.entry(v.agent_user_id).or_insert(LigneAgent {
                agent_user_id: v.agent_user_id,
                nom: String::new(),
                nb_voeux: 0,
                nb_statutaires: 0,
                nb_en_attente: 0,
            });
            l.nb_voeux += 1;
            if v.statutaire {
                l.nb_statutaires += 1;
            }
            if v.arbitrage == "en_attente" {
                l.nb_en_attente += 1;
                en_attente += 1;
            }
        }
        let mut plages_demandees: Vec<DemandePlage> = plages
            .into_iter()
            .map(
                |((jour_semaine, demi_journee, creneau_code, nature), nb)| DemandePlage {
                    jour_semaine,
                    demi_journee,
                    creneau_code,
                    nature,
                    nb,
                },
            )
            .collect();
        plages_demandees.sort_by(|x, y| y.nb.cmp(&x.nb).then(x.jour_semaine.cmp(&y.jour_semaine)));
        let mut contradictions = Vec::new();
        for (i, x) in voeux.iter().enumerate() {
            for y in voeux.iter().skip(i + 1) {
                if x.agent_user_id == y.agent_user_id && se_contredisent(x, y) {
                    contradictions.push(Contradiction {
                        agent_user_id: x.agent_user_id,
                        voeu_a: x.id,
                        voeu_b: y.id,
                    });
                }
            }
        }
        let ids: Vec<Uuid> = agents.keys().copied().collect();
        let noms = noms_agents(&mut tx, &ids).await?;
        let mut par_agent: Vec<LigneAgent> = agents.into_values().collect();
        for l in &mut par_agent {
            l.nom = noms.get(&l.agent_user_id).cloned().unwrap_or_default();
        }
        par_agent.sort_by_key(|l| l.nom.to_lowercase());
        Ok(SyntheseVoeux {
            campagne,
            concernes: concernes.len() as i64,
            repondants: concernes.iter().filter(|p| reponses.contains(p)).count() as i64,
            en_attente,
            plages_demandees,
            par_agent,
            contradictions,
        })
    }

    /// EDT-144 : arbitre un vœu (`accepte_dur`, `souple`, `refuse`) ; une réponse est obligatoire pour un refus. Impossible
    /// une fois la campagne close (vœux figés). Direction seule.
    pub async fn edt_voeu_arbitrer(
        &self,
        a: &Acteur<'_>,
        voeu_id: Uuid,
        decision: &str,
        reponse: Option<&str>,
    ) -> Result<Voeu, EntDbError> {
        self.exiger_edt(a, Action::EdtVoeuxArbitrer).await?;
        if !matches!(decision, "accepte_dur" | "souple" | "refuse") {
            return Err(invalide());
        }
        let reponse = texte(&reponse.map(str::to_string), 300)?;
        if decision == "refuse" && reponse.is_none() {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let (campagne_id, agent, nature): (Uuid, Uuid, String) = sqlx::query_as(
            "SELECT campagne_id, agent_user_id, nature FROM ent_edt_voeu
              WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL FOR UPDATE",
        )
        .bind(e)
        .bind(voeu_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if nature == "aucun" {
            return Err(invalide());
        }
        let c = charger_campagne(&mut tx, e, campagne_id, true).await?;
        if c.etat != "ouverte" {
            return Err(conflit());
        }
        let sql = format!(
            "UPDATE ent_edt_voeu SET arbitrage = $3, arbitre_par = $4, arbitre_le = now(), reponse = $5, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS_VOEU}"
        );
        let v: Voeu = sqlx::query_as(&sql)
            .bind(e)
            .bind(voeu_id)
            .bind(decision)
            .bind(a.user_id)
            .bind(reponse)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(
            &mut tx,
            e,
            campagne_id,
            Some(voeu_id),
            Some(agent),
            "arbitrage",
            Some(decision),
            a.user_id,
        )
        .await?;
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_VOEU_ARBITRE,
            voeu_id,
            json!({ "campagne_id": campagne_id, "voeu_id": voeu_id, "agent_user_id": agent, "decision": decision }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(v)
    }
}

/// Insère un vœu et le journalise ; applique le budget, la réponse « aucun » et l'unicité d'une reconduction.
async fn inserer_voeu(
    tx: &mut TenantTx<'_>,
    a: &Acteur<'_>,
    c: &Campagne,
    cmd: &CmdVoeu,
    commentaire: Option<String>,
    priorite: i16,
    statutaire: bool,
    arbitrage: &str,
    reconduit_de: Option<Uuid>,
) -> Result<Voeu, EntDbError> {
    let e = a.etablissement_id;
    let reels: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_edt_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND agent_user_id = $3
            AND retire_le IS NULL AND nature <> 'aucun'",
    )
    .bind(e)
    .bind(c.id)
    .bind(a.user_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    if cmd.nature == "aucun" {
        // « Rien à demander » : incompatible avec des vœux, et une seule fois.
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_edt_voeu WHERE etablissement_id = $1 AND campagne_id = $2 AND agent_user_id = $3
                AND retire_le IS NULL AND nature = 'aucun'",
        )
        .bind(e)
        .bind(c.id)
        .bind(a.user_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        if reels > 0 || deja > 0 {
            return Err(conflit());
        }
    } else {
        if consomme_budget(&cmd.nature, statutaire) {
            let utilises = budget_utilise(tx, e, c.id, a.user_id, None).await?;
            if utilises >= i64::from(c.plafond) {
                return Err(conflit());
            }
        }
        // Un vrai vœu remplace la réponse « rien à demander ».
        sqlx::query(
            "UPDATE ent_edt_voeu SET retire_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND campagne_id = $2 AND agent_user_id = $3 AND nature = 'aucun' AND retire_le IS NULL",
        )
        .bind(e)
        .bind(c.id)
        .bind(a.user_id)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
    }
    let id = Uuid::new_v4();
    let sql = format!(
        "INSERT INTO ent_edt_voeu
           (id, etablissement_id, campagne_id, agent_user_id, nature, jour_semaine, creneau_code, creneau_fin_code,
            demi_journee, valeur, salle_id, priorite, motif_code, commentaire, statutaire, arbitrage, reconduit_de_voeu_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17) RETURNING {COLS_VOEU}"
    );
    let v: Voeu = sqlx::query_as(&sql)
        .bind(id)
        .bind(e)
        .bind(c.id)
        .bind(a.user_id)
        .bind(&cmd.nature)
        .bind(cmd.jour_semaine)
        .bind(cmd.creneau_code.as_deref().map(str::trim))
        .bind(cmd.creneau_fin_code.as_deref().map(str::trim))
        .bind(cmd.demi_journee.as_deref())
        .bind(cmd.valeur)
        .bind(cmd.salle_id)
        .bind(priorite)
        .bind(cmd.motif_code.as_deref())
        .bind(commentaire)
        .bind(statutaire)
        .bind(arbitrage)
        .bind(reconduit_de)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
    let evt = if reconduit_de.is_some() {
        "reconduit"
    } else {
        "voeu_pose"
    };
    journal(
        tx,
        e,
        c.id,
        Some(id),
        Some(a.user_id),
        evt,
        Some(&cmd.nature),
        a.user_id,
    )
    .await?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn voeu(nature: &str) -> CmdVoeu {
        CmdVoeu {
            nature: nature.into(),
            ..Default::default()
        }
    }

    fn v(nature: &str, jour: Option<i16>, dj: Option<&str>, code: Option<&str>) -> Voeu {
        Voeu {
            id: Uuid::new_v4(),
            campagne_id: Uuid::nil(),
            agent_user_id: Uuid::nil(),
            nature: nature.into(),
            jour_semaine: jour,
            creneau_code: code.map(Into::into),
            creneau_fin_code: None,
            demi_journee: dj.map(Into::into),
            valeur: None,
            salle_id: None,
            priorite: 3,
            motif_code: None,
            commentaire: None,
            statutaire: false,
            arbitrage: "en_attente".into(),
            reponse: None,
            satisfaction: None,
            raison_code: None,
            reconduit_de_voeu_id: None,
            retire_le: None,
            cree_le: Utc::now(),
        }
    }

    #[test]
    fn indisponibilite_demande_un_motif_code_parmi_cinq() {
        let mut c = voeu("indisponibilite");
        c.jour_semaine = Some(3);
        assert!(verifier_voeu(&c).is_err(), "motif obligatoire");
        c.motif_code = Some("maladie".into());
        assert!(verifier_voeu(&c).is_err(), "jamais un motif de santé");
        c.motif_code = Some("temps_partiel".into());
        let (_, _, statutaire, arb) = verifier_voeu(&c).unwrap();
        assert!(statutaire);
        assert_eq!(arb, "accepte_dur");
        c.motif_code = Some("autre".into());
        let (_, _, statutaire, arb) = verifier_voeu(&c).unwrap();
        assert!(!statutaire, "non statutaire = vœu fort à arbitrer");
        assert_eq!(arb, "en_attente");
    }

    #[test]
    fn un_motif_n_est_admis_que_pour_une_indisponibilite() {
        let mut c = voeu("pas_premiere_heure");
        c.jour_semaine = Some(1);
        c.motif_code = Some("formation".into());
        assert!(verifier_voeu(&c).is_err());
    }

    #[test]
    fn formes_par_nature() {
        let mut c = voeu("regrouper_jours");
        assert!(verifier_voeu(&c).is_err());
        c.valeur = Some(4);
        assert!(verifier_voeu(&c).is_ok());
        let mut r = voeu("rcd_disponibilite");
        r.jour_semaine = Some(2);
        assert!(verifier_voeu(&r).is_err(), "créneau requis");
        r.creneau_code = Some("M2".into());
        assert!(verifier_voeu(&r).is_ok());
        assert!(verifier_voeu(&voeu("aucun")).is_ok());
        assert!(verifier_voeu(&voeu("inconnu")).is_err());
        let mut p = voeu("pas_derniere_heure");
        p.jour_semaine = Some(1);
        p.priorite = Some(6);
        assert!(verifier_voeu(&p).is_err());
    }

    #[test]
    fn commentaire_limite_a_300_caracteres() {
        let mut c = voeu("autre");
        c.commentaire = Some("a".repeat(300));
        assert!(verifier_voeu(&c).is_ok());
        c.commentaire = Some("a".repeat(301));
        assert!(verifier_voeu(&c).is_err());
    }

    #[test]
    fn le_budget_ignore_statutaire_rcd_et_aucun() {
        assert!(consomme_budget("pas_premiere_heure", false));
        assert!(consomme_budget("indisponibilite", false));
        assert!(!consomme_budget("indisponibilite", true));
        assert!(!consomme_budget("rcd_disponibilite", false));
        assert!(!consomme_budget("aucun", false));
    }

    #[test]
    fn contradiction_indisponibilite_et_rcd() {
        let indispo = v("indisponibilite", Some(3), Some("matin"), None);
        let rcd = v("rcd_disponibilite", Some(3), None, Some("M2"));
        assert!(se_contredisent(&indispo, &rcd));
        assert!(se_contredisent(&rcd, &indispo));
        let autre_jour = v("rcd_disponibilite", Some(4), None, Some("M2"));
        assert!(!se_contredisent(&indispo, &autre_jour));
        let autre_demi = v("rcd_disponibilite", Some(3), Some("apres_midi"), Some("M2"));
        assert!(!se_contredisent(&indispo, &autre_demi));
        assert!(!se_contredisent(&indispo, &v("pause", None, None, None)));
    }
}
