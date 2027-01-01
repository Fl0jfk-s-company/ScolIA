//! Socle 38 examens, lot EX5 : aménagements d'examen, décisions, mesures, application (`38_EXAMENS.md` §10 ; EXA-150 à 160 ;
//! R-EX9, R-EX11 à R-EX13). Migration 2764.
//!
//! - **Décision** : saisie par le secrétariat des examens ou la direction depuis la notification de l'autorité : examen, autorité,
//!   date, validité, mesures accordées ou refusées (codes du référentiel du lot EX1). Majoration de temps ≤ 1/3 (R-EX9). Le contenu
//!   est figé ; une décision modifiée est une **nouvelle** décision qui remplace l'ancienne ; le recours (dépôt, issue) s'écrit une
//!   fois. **Aucune pièce médicale, aucun diagnostic** (R-EX11) : des codes, jamais de texte libre.
//! - **Application** (R-EX13, épreuves internes) : à la date de l'épreuve, la décision en vigueur la plus récente de l'élève (ni
//!   remplacée, ni annulée en recours) donne ses mesures accordées ; à défaut, les aménagements d'évaluation du plan (PAP, PPS,
//!   socle 35) de portée examen. Les mesures demandées à titre provisoire et les mesures d'établissement viendront avec la
//!   campagne de demande (lot suivant du socle 38).
//! - Les mesures **pilotent** le placement (salle à part) et l'heure de fin de salle (majoration de temps) ; le contrôle du plan
//!   (EX3) signale toute mesure non servie.
//!
//! Droits : `examens.session_gerer`. La lecture d'une décision est celle d'une donnée de santé indirecte : jamais exposée aux
//! surveillants ni à l'affichage (R-EX12).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const DECISION_ENREGISTREE: &str = "amenagements.decision_enregistree";
    pub const MESURES_APPLIQUEES: &str = "examens.mesures_appliquees";
}

#[derive(Debug, Clone, Deserialize)]
pub struct MesureDecision {
    pub code: String,
    /// Majoration (fraction : 0,3333 pour un tiers) ou minutes de pause ; absente pour les autres mesures.
    pub valeur: Option<f64>,
    /// `accordee` ou `refusee`.
    pub statut: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleDecision {
    pub eleve_id: Uuid,
    pub examen_code: String,
    pub session_libelle: Option<String>,
    pub autorite: String,
    pub decide_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub mesures: Vec<MesureDecision>,
    /// Décision remplacée par celle-ci (même élève) : elle ne s'applique plus.
    pub remplace: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureDecisionVue {
    pub code: String,
    pub valeur: Option<f64>,
    pub statut: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DecisionVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub examen_code: String,
    pub session_libelle: Option<String>,
    pub autorite: String,
    pub decide_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub recours_depose_le: Option<NaiveDate>,
    pub recours_issue: Option<String>,
    pub remplacee: bool,
    pub mesures: Vec<MesureDecisionVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Recours {
    pub depose_le: NaiveDate,
    /// `maintenue`, `modifiee` ou `annulee` ; absente tant que l'issue n'est pas connue.
    pub issue: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MesureAppliqueeVue {
    pub code: String,
    pub valeur: Option<f64>,
    /// `decision` ou `pap_pps`.
    pub source: String,
    /// Signalée comme non utilisée par le candidat.
    pub non_utilisee: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MesureNonUtilisee {
    pub candidat_id: Uuid,
    pub code: String,
    /// Faux pour revenir sur le signalement.
    pub non_utilisee: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Reconduction {
    pub decide_le: NaiveDate,
    pub valable_jusqu_au: Option<NaiveDate>,
    pub session_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ApplicationVue {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub mesures: Vec<MesureAppliqueeVue>,
}

type LigneDecision = (Uuid, Uuid, String, Option<String>, String, NaiveDate, Option<NaiveDate>, Option<NaiveDate>, Option<String>, bool);

const SELECT_DECISION: &str =
    "SELECT d.id, d.eleve_id, d.examen_code, d.session_libelle, d.autorite, d.decide_le, d.valable_jusqu_au, d.recours_depose_le,
            d.recours_issue, d.remplacee_par IS NOT NULL FROM ent_exa_amenagement_decision d";

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        match d.code().as_deref() {
            Some("23514") => return refus(RefusMetier::Invalide, "Mesure refusée : la majoration de temps est exigée et ne dépasse pas un tiers, ou la mesure ne porte pas de valeur."),
            Some("23503") => return introuvable(),
            _ => {}
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Une mesure figure déjà une fois dans la décision.");
        }
    }
    db(e)
}

impl PgEnt {
    /// Enregistre une décision d'aménagement (EXA-150) ; `remplace` rend l'ancienne caduque dans la même transaction.
    pub async fn examens_decision_enregistrer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, n: NouvelleDecision) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let codes_ok = n.examen_code.len() >= 2 && n.examen_code.len() <= 40 && n.examen_code.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            && n.examen_code.as_bytes()[0].is_ascii_lowercase();
        if !codes_ok || !texte_ligne(&n.autorite, 1, 200) || n.session_libelle.as_deref().is_some_and(|s| !texte_ligne(s, 1, 120)) {
            return Err(refus(RefusMetier::Invalide, "Examen (code), autorité (200 caractères) ou session (120 caractères) invalide."));
        }
        if n.mesures.is_empty() || n.mesures.len() > 30 {
            return Err(refus(RefusMetier::Invalide, "Une décision porte de 1 à 30 mesures."));
        }
        if n.valable_jusqu_au.is_some_and(|v| v < n.decide_le) {
            return Err(refus(RefusMetier::Invalide, "La décision ne peut pas expirer avant d'être rendue."));
        }
        if n.mesures.iter().any(|m| !["accordee", "refusee"].contains(&m.statut.as_str()) || m.valeur.is_some_and(|v| !v.is_finite() || v <= 0.0)) {
            return Err(refus(RefusMetier::Invalide, "Statut ou valeur de mesure invalide."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, n.eleve_id).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_amenagement_decision (id, etablissement_id, eleve_id, examen_code, session_libelle, autorite, decide_le, valable_jusqu_au, saisie_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(n.eleve_id).bind(&n.examen_code).bind(n.session_libelle.as_deref().map(str::trim)).bind(n.autorite.trim())
            .bind(n.decide_le).bind(n.valable_jusqu_au).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        for m in &n.mesures {
            let r: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_exa_mesure_ref WHERE etablissement_id = $1 AND code = $2 AND archive_le IS NULL")
                .bind(etab).bind(&m.code).fetch_optional(&mut *tx).await.map_err(db)?;
            let r = r.ok_or_else(|| refus(RefusMetier::Invalide, "Mesure inconnue du référentiel (ajoutez-la d'abord, avec son motif)."))?;
            sqlx::query("INSERT INTO ent_exa_amenagement_mesure (id, etablissement_id, decision_id, mesure_ref_id, valeur, statut) VALUES ($1, $2, $3, $4, $5::float8::numeric(6,4), $6)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(r).bind(m.valeur).bind(&m.statut).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        if let Some(old) = n.remplace {
            let ok = sqlx::query("UPDATE ent_exa_amenagement_decision SET remplacee_par = $3 WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $4 AND remplacee_par IS NULL")
                .bind(etab).bind(old).bind(id).bind(n.eleve_id).execute(&mut *tx).await.map_err(db)?.rows_affected();
            if ok == 0 {
                return Err(introuvable());
            }
        }
        exa_evenement(&mut tx, etab, types::DECISION_ENREGISTREE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Les décisions d'un élève, de la plus récente à la plus ancienne.
    pub async fn examens_decisions_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<DecisionVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve).await?;
        let l: Vec<LigneDecision> = sqlx::query_as(&format!("{SELECT_DECISION} WHERE d.etablissement_id = $1 AND d.eleve_id = $2 ORDER BY d.decide_le DESC, d.saisie_le DESC LIMIT 50"))
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v = Vec::with_capacity(l.len());
        for (id, eleve_id, examen_code, session_libelle, autorite, decide_le, valable_jusqu_au, recours_depose_le, recours_issue, remplacee) in l {
            let m: Vec<(String, Option<f64>, String)> = sqlx::query_as(
                "SELECT r.code, m.valeur::float8, m.statut FROM ent_exa_amenagement_mesure m JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                  WHERE m.etablissement_id = $1 AND m.decision_id = $2 ORDER BY r.code")
                .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            // EXA-485 : chaque lecture d'une décision d'aménagement est journalisée (lecteur, date), jamais le contenu.
            sqlx::query("INSERT INTO ent_exa_amenagement_lecture (id, etablissement_id, decision_id, lecteur_id) VALUES ($1, $2, $3, $4)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(db)?;
            v.push(DecisionVue { id, eleve_id, examen_code, session_libelle, autorite, decide_le, valable_jusqu_au, recours_depose_le, recours_issue, remplacee,
                                 mesures: m.into_iter().map(|(code, valeur, statut)| MesureDecisionVue { code, valeur, statut }).collect() });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Recours (EXA-153) : dépôt, puis issue ; chacun une fois. Un recours « annulée » retire la décision de l'application.
    pub async fn examens_decision_recours_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, r: Recours) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if r.issue.as_deref().is_some_and(|i| !["maintenue", "modifiee", "annulee"].contains(&i)) {
            return Err(refus(RefusMetier::Invalide, "L'issue est maintenue, modifiée ou annulée."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, depose, issue): (Uuid, Option<NaiveDate>, Option<String>) = sqlx::query_as(
            "SELECT eleve_id, recours_depose_le, recours_issue FROM ent_exa_amenagement_decision WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve).await?;
        if issue.is_some() || (depose.is_some() && depose != Some(r.depose_le)) {
            return Err(refus(RefusMetier::Conflit, "Le recours est déjà instruit."));
        }
        sqlx::query("UPDATE ent_exa_amenagement_decision SET recours_depose_le = $3, recours_issue = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(r.depose_le).bind(&r.issue).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::DECISION_ENREGISTREE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Calcule les mesures appliquées aux candidats d'une épreuve prévue (EXA-155, R-EX13) ; remplace le calcul précédent.
    /// Rend le nombre de candidats qui ont au moins une mesure. À refaire avant de placer.
    pub async fn examens_mesures_appliquer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (debut, etat): (chrono::DateTime<chrono::Utc>, String) = sqlx::query_as("SELECT debut, etat FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(epreuve).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "prevue" {
            return Err(refus(RefusMetier::Conflit, "Cette épreuve est annulée."));
        }
        let jour = crate::examens_ex2::jour_local(&mut tx, etab, debut).await?;
        sqlx::query("DELETE FROM ent_exa_mesure_application WHERE etablissement_id = $1 AND candidat_id IN (SELECT id FROM ent_exa_candidat WHERE etablissement_id = $1 AND epreuve_id = $2)")
            .bind(etab).bind(epreuve).execute(&mut *tx).await.map_err(db)?;
        // 1. La décision en vigueur la plus récente de l'élève (ni remplacée, ni annulée en recours, valable ce jour).
        sqlx::query(
            "INSERT INTO ent_exa_mesure_application (id, etablissement_id, candidat_id, mesure_ref_id, valeur, source)
             SELECT gen_random_uuid(), c.etablissement_id, c.id, m.mesure_ref_id, m.valeur, 'decision'
               FROM ent_exa_candidat c
               JOIN LATERAL (SELECT d.id FROM ent_exa_amenagement_decision d
                              WHERE d.etablissement_id = c.etablissement_id AND d.eleve_id = c.eleve_id AND d.remplacee_par IS NULL
                                AND COALESCE(d.recours_issue, '') <> 'annulee' AND d.decide_le <= $3 AND (d.valable_jusqu_au IS NULL OR d.valable_jusqu_au >= $3)
                              ORDER BY d.decide_le DESC, d.saisie_le DESC, d.id LIMIT 1) dd ON true
               JOIN ent_exa_amenagement_mesure m ON m.etablissement_id = c.etablissement_id AND m.decision_id = dd.id AND m.statut = 'accordee'
              WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'")
            .bind(etab).bind(epreuve).bind(jour).execute(&mut *tx).await.map_err(db)?;
        // 2. À défaut de décision en vigueur : les aménagements du plan (PAP, PPS) de portée examen, pour les codes du référentiel.
        sqlx::query(
            "INSERT INTO ent_exa_mesure_application (id, etablissement_id, candidat_id, mesure_ref_id, valeur, source)
             SELECT gen_random_uuid(), c.etablissement_id, c.id, r.id, NULL, 'pap_pps'
               FROM ent_exa_candidat c
               JOIN ent_amenagement a ON a.etablissement_id = c.etablissement_id AND a.eleve_id = c.eleve_id AND a.actif AND a.retire_at IS NULL
                                     AND a.portee IN ('examen', 'les_deux') AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
               JOIN ent_exa_mesure_ref r ON r.etablissement_id = c.etablissement_id AND r.code = a.code AND r.archive_le IS NULL AND r.parametre_unite = 'aucun'
              WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL AND c.statut = 'inscrit'
                AND NOT EXISTS (SELECT 1 FROM ent_exa_mesure_application x WHERE x.etablissement_id = c.etablissement_id AND x.candidat_id = c.id)
             ON CONFLICT (etablissement_id, candidat_id, mesure_ref_id) DO NOTHING")
            .bind(etab).bind(epreuve).bind(jour).execute(&mut *tx).await.map_err(db)?;
        crate::examens_ex3::recaler_fin_des_salles(&mut tx, etab, epreuve).await?;
        let n: i64 = sqlx::query_scalar("SELECT count(DISTINCT m.candidat_id) FROM ent_exa_mesure_application m JOIN ent_exa_candidat c ON c.etablissement_id = m.etablissement_id AND c.id = m.candidat_id
                                         WHERE m.etablissement_id = $1 AND c.epreuve_id = $2").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        exa_evenement(&mut tx, etab, types::MESURES_APPLIQUEES, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Mesures appliquées par candidat (gestion seulement ; jamais le motif ni la décision, R-EX12).
    pub async fn examens_mesures_appliquees_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid) -> Result<Vec<ApplicationVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let l: Vec<(Uuid, Uuid, String, String, String, Option<f64>, String, bool)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, e.nom, e.prenom, r.code, m.valeur::float8, m.source,
                    EXISTS (SELECT 1 FROM ent_exa_mesure_non_utilisee n WHERE n.etablissement_id = m.etablissement_id AND n.candidat_id = m.candidat_id AND n.mesure_ref_id = m.mesure_ref_id)
               FROM ent_exa_mesure_application m
               JOIN ent_exa_candidat c ON c.etablissement_id = m.etablissement_id AND c.id = m.candidat_id
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
               JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
              WHERE m.etablissement_id = $1 AND c.epreuve_id = $2 AND c.retire_le IS NULL ORDER BY e.nom, e.prenom, c.id, r.code LIMIT 3000")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v: Vec<ApplicationVue> = Vec::new();
        for (candidat_id, eleve_id, nom, prenom, code, valeur, source, non_utilisee) in l {
            if v.last().map(|a| a.candidat_id) != Some(candidat_id) {
                if self.eleve_cache_au_tiers_conn(&mut tx, etab, acteur, role, eleve_id).await? {
                    continue;
                }
                v.push(ApplicationVue { candidat_id, eleve_id, nom, prenom, mesures: vec![] });
            }
            if let Some(a) = v.last_mut().filter(|a| a.candidat_id == candidat_id) {
                a.mesures.push(MesureAppliqueeVue { code, valeur, source, non_utilisee });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Signale (ou retire) qu'une mesure appliquée n'a pas été utilisée.
    pub async fn examens_mesure_non_utilisee_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, epreuve: Uuid, n: MesureNonUtilisee) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mesure: Uuid = sqlx::query_scalar(
            "SELECT m.mesure_ref_id FROM ent_exa_mesure_application m
               JOIN ent_exa_candidat c ON c.etablissement_id = m.etablissement_id AND c.id = m.candidat_id AND c.epreuve_id = $2
               JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id AND r.code = $4
              WHERE m.etablissement_id = $1 AND m.candidat_id = $3")
            .bind(etab).bind(epreuve).bind(n.candidat_id).bind(&n.code).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if n.non_utilisee {
            sqlx::query("INSERT INTO ent_exa_mesure_non_utilisee (etablissement_id, candidat_id, mesure_ref_id, signale_par) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
                .bind(etab).bind(n.candidat_id).bind(mesure).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        } else {
            sqlx::query("DELETE FROM ent_exa_mesure_non_utilisee WHERE etablissement_id = $1 AND candidat_id = $2 AND mesure_ref_id = $3")
                .bind(etab).bind(n.candidat_id).bind(mesure).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Reconduit une décision en vigueur : mêmes mesures, nouvelles dates ; l'ancienne devient caduque.
    pub async fn examens_decision_reconduire_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, r: Reconduction) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<(Uuid, String, Option<String>, String, bool)> = sqlx::query_as(
            "SELECT eleve_id, examen_code, session_libelle, autorite, remplacee_par IS NOT NULL OR COALESCE(recours_issue, '') = 'annulee'
               FROM ent_exa_amenagement_decision WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (eleve_id, examen_code, session, autorite, caduque) = d.ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, acteur, role, eleve_id).await?;
        if caduque {
            return Err(refus(RefusMetier::Conflit, "Cette décision n'est plus en vigueur : saisissez-en une nouvelle."));
        }
        let mesures: Vec<(String, Option<f64>, String)> = sqlx::query_as(
            "SELECT r.code, m.valeur::float8, m.statut FROM ent_exa_amenagement_mesure m JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
              WHERE m.etablissement_id = $1 AND m.decision_id = $2 ORDER BY r.code")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        // L'enregistrement ordinaire porte les contrôles et le remplacement, dans une seule transaction.
        self.examens_decision_enregistrer_for_actor(etab, acteur, role, NouvelleDecision {
            eleve_id,
            examen_code,
            session_libelle: r.session_libelle.or(session),
            autorite,
            decide_le: r.decide_le,
            valable_jusqu_au: r.valable_jusqu_au,
            mesures: mesures.into_iter().map(|(code, valeur, statut)| MesureDecision { code, valeur, statut }).collect(),
            remplace: Some(id),
        }).await
    }
}
