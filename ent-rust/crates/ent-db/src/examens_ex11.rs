//! Socle 38 examens, lot EX11 : CCF, chef-d'œuvre, procès-verbaux (`38_EXAMENS.md` §12.3 ; EXA-300 à 308, R-EX21, R-EX22). Migration 2770.
//!
//! - **Habilitation** : la direction déclare qui peut évaluer en CCF (discipline, période). Une situation n'accepte que des évaluateurs habilités.
//! - **Situations** : CCF, élaboration ou oral de chef-d'œuvre, avec grille de critères ; une situation de **remplacement** (absence
//!   justifiée) partage la lignée de l'originale : **une seule note est retenue par candidat et par lignée**.
//! - **Évaluation** : par un évaluateur de la situation, sur la grille (la note sur 20 est calculée) ; absence justifiée ou dispense
//!   (décision seulement, jamais de pièce médicale) avec un motif.
//! - **PV** : arrêté seulement si la grille est complète pour tous les candidats ; il fige la situation et porte une empreinte ;
//!   chaque évaluateur le signe ; la transmission à l'application nationale n'est qu'une **déclaration** (R-EX22).
//! - **Chef-d'œuvre** : le calcul 50/50 (élaboration, oral) est **affiché** pour information (R-EX21), jamais publié.
//! - Le socle 51 (PBA3, CCF de BTS) appelle ces fonctions : une seule mécanique.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CCF_SITUATION: &str = "examens.ccf_situation";
    pub const CCF_NOTE: &str = "examens.ccf_note";
    pub const CCF_PV: &str = "examens.ccf_pv";
}

const GENRES: [&str; 3] = ["ccf", "chef_oeuvre_elaboration", "chef_oeuvre_oral"];

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleHabilitation {
    pub user_id: Uuid,
    pub discipline: String,
    pub valide_du: NaiveDate,
    pub valide_au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HabilitationVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub discipline: String,
    pub valide_du: NaiveDate,
    pub valide_au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CritereGrille {
    pub libelle: String,
    pub maximum: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleSituation {
    /// Absent : `ccf`.
    pub genre: Option<String>,
    pub libelle: String,
    pub discipline: String,
    pub prevue_le: DateTime<Utc>,
    /// Situation remplacée (absence justifiée) : la lignée et l'épreuve sont reprises.
    pub remplace_id: Option<Uuid>,
    pub criteres: Vec<CritereGrille>,
    pub evaluateurs: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CritereVue {
    pub id: Uuid,
    pub libelle: String,
    pub maximum: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SituationVue {
    pub id: Uuid,
    pub genre: String,
    pub libelle: String,
    pub discipline: String,
    pub prevue_le: DateTime<Utc>,
    pub remplace_id: Option<Uuid>,
    pub etat: String,
    pub pv_arrete_le: Option<DateTime<Utc>>,
    pub transmission_declaree_le: Option<DateTime<Utc>>,
    pub evaluateurs: Vec<Uuid>,
    pub signatures: Vec<Uuid>,
    /// Candidats inscrits sans évaluation dans cette situation.
    pub candidats_manquants: i64,
    /// Grille de la situation (identifiants nécessaires pour saisir une évaluation par critère).
    pub criteres: Vec<CritereVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PointsCritere {
    pub critere_id: Uuid,
    pub points: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EvaluationCcf {
    /// `evalue` (grille obligatoire), `absent_justifie` ou `dispense` (motif obligatoire).
    pub statut: String,
    #[serde(default)]
    pub points: Vec<PointsCritere>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChefOeuvre {
    pub elaboration: Option<f64>,
    pub oral: Option<f64>,
    /// Moyenne 50/50 affichée quand les deux notes existent ; information, non publiée.
    pub moyenne_affichee: Option<f64>,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(RefusMetier::Conflit, "Opération impossible : évaluateur non habilité, candidat non inscrit, procès-verbal arrêté ou état incompatible.");
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà enregistré, ou une note est déjà retenue pour ce candidat dans cette lignée de situations.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

fn arrondi(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

impl PgEnt {
    /// La gestion, ou un évaluateur de la situation ; rend l'épreuve et l'état.
    async fn exa_ccf_acces(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
        evaluateur_seul: bool,
    ) -> Result<(Uuid, String), EntDbError> {
        let r: Option<(Uuid, String)> = sqlx::query_as("SELECT epreuve_id, etat FROM ent_exa_ccf_situation WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(situation).fetch_optional(&mut *conn).await.map_err(db)?;
        let Some(r) = r else {
            return Err(EntDbError::Forbidden);
        };
        let eval: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_ccf_evaluateur WHERE etablissement_id = $1 AND situation_id = $2 AND user_id = $3)").bind(etab).bind(situation).bind(acteur).fetch_one(&mut *conn).await.map_err(db)?;
        if eval {
            return Ok(r);
        }
        if evaluateur_seul {
            return Err(EntDbError::Forbidden);
        }
        self.exa_gestion(etab, acteur, role).await?;
        Ok(r)
    }

    // ── Habilitations ──

    pub async fn examens_ccf_habilitation_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleHabilitation,
    ) -> Result<Uuid, EntDbError> {
        self.exa_parametrage(etab, acteur, role).await?;
        if n.discipline.len() < 2
            || n.discipline.len() > 40
            || !n
                .discipline
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || !n.discipline.as_bytes()[0].is_ascii_lowercase()
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Discipline : code en minuscules (ex. eps).",
            ));
        }
        if n.valide_au.is_some_and(|a| a < n.valide_du) {
            return Err(refus(RefusMetier::Invalide, "La fin précède le début."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))").bind(etab).bind(n.user_id).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(refus(
                RefusMetier::Invalide,
                "Une habilitation concerne un membre du personnel.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_ccf_habilitation (id, etablissement_id, user_id, discipline, valide_du, valide_au, declare_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(n.user_id).bind(&n.discipline).bind(n.valide_du).bind(n.valide_au).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_ccf_habilitations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<HabilitationVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as("SELECT id, user_id, discipline, valide_du, valide_au FROM ent_exa_ccf_habilitation WHERE etablissement_id = $1 ORDER BY discipline, valide_du DESC LIMIT 500").bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, user_id, discipline, valide_du, valide_au)| HabilitationVue {
                    id,
                    user_id,
                    discipline,
                    valide_du,
                    valide_au,
                },
            )
            .collect())
    }

    // ── Situations (EXA-300) ──

    /// Crée une situation : la gestion, ou une personne habilitée à la discipline qui y siège comme évaluateur.
    pub async fn examens_ccf_situation_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        n: NouvelleSituation,
    ) -> Result<Uuid, EntDbError> {
        let genre = n.genre.clone().unwrap_or_else(|| "ccf".into());
        let lib = n.libelle.trim();
        if !GENRES.contains(&genre.as_str()) || lib.is_empty() || lib.chars().count() > 200 {
            return Err(refus(
                RefusMetier::Invalide,
                "Genre inconnu, ou libellé de 1 à 200 caractères.",
            ));
        }
        if n.criteres.is_empty()
            || n.criteres.len() > 20
            || n.criteres.iter().any(|c| {
                c.libelle.trim().is_empty()
                    || !c.maximum.is_finite()
                    || c.maximum <= 0.0
                    || c.maximum > 999.0
            })
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Une grille compte de 1 à 20 critères, chacun avec un maximum positif.",
            ));
        }
        let mut evaluateurs = n.evaluateurs.clone();
        evaluateurs.sort();
        evaluateurs.dedup();
        if evaluateurs.is_empty() {
            return Err(refus(
                RefusMetier::Invalide,
                "Désignez au moins un évaluateur.",
            ));
        }
        match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => {}
            Err(EntDbError::Forbidden) if evaluateurs.contains(&acteur) => {}
            Err(e) => return Err(e),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 AND etat = 'prevue')").bind(etab).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        let lignee = match n.remplace_id {
            Some(r) => sqlx::query_scalar::<_, Uuid>("SELECT lignee_id FROM ent_exa_ccf_situation WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(r).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?,
            None => id,
        };
        sqlx::query("INSERT INTO ent_exa_ccf_situation (id, etablissement_id, epreuve_id, genre, libelle, discipline, prevue_le, lignee_id, remplace_id, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(id).bind(etab).bind(epreuve).bind(&genre).bind(lib).bind(&n.discipline).bind(n.prevue_le).bind(lignee).bind(n.remplace_id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        for (i, c) in n.criteres.iter().enumerate() {
            sqlx::query("INSERT INTO ent_exa_ccf_critere (id, etablissement_id, situation_id, libelle, maximum, ordre) VALUES ($1, $2, $3, $4, $5::float8, $6)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(c.libelle.trim()).bind(c.maximum).bind(i as i16).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        for e in evaluateurs {
            sqlx::query("INSERT INTO ent_exa_ccf_evaluateur (id, etablissement_id, situation_id, user_id, ajoute_par) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(e).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        exa_evenement(&mut tx, etab, types::CCF_SITUATION, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Évalue un candidat (EXA-302) : un évaluateur de la situation ; la note sur 20 est calculée depuis la grille.
    pub async fn examens_ccf_evaluer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
        candidat: Uuid,
        e: EvaluationCcf,
    ) -> Result<Option<f64>, EntDbError> {
        let motif = e.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300)
            || !["evalue", "absent_justifie", "dispense"].contains(&e.statut.as_str())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Statut inconnu, ou motif de 300 caractères au plus.",
            ));
        }
        if e.statut != "evalue" && motif.is_none() {
            return Err(refus(RefusMetier::Invalide, "Une absence justifiée ou une dispense porte un motif (décision seulement, aucune pièce médicale)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, etat) = self
            .exa_ccf_acces(&mut tx, etab, acteur, role, situation, true)
            .await?;
        if etat != "prevue" {
            return Err(refus(
                RefusMetier::Conflit,
                "Procès-verbal arrêté : la situation est figée.",
            ));
        }
        let lignee: Uuid = sqlx::query_scalar(
            "SELECT lignee_id FROM ent_exa_ccf_situation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(situation)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let grille: Vec<(Uuid, f64)> = sqlx::query_as("SELECT id, maximum::float8 FROM ent_exa_ccf_critere WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY ordre").bind(etab).bind(situation).fetch_all(&mut *tx).await.map_err(db)?;
        let note = if e.statut == "evalue" {
            if e.points.len() != grille.len() {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Grille incomplète : un nombre de points pour chaque critère.",
                ));
            }
            let mut p_tot = 0.0;
            let mut m_tot = 0.0;
            for (cid, max) in &grille {
                let p = e
                    .points
                    .iter()
                    .find(|p| p.critere_id == *cid)
                    .ok_or_else(|| {
                        refus(
                            RefusMetier::Invalide,
                            "Grille incomplète : un critère n'a pas de points.",
                        )
                    })?;
                if !p.points.is_finite() || p.points < 0.0 || p.points > *max {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "Les points d'un critère vont de 0 à son maximum.",
                    ));
                }
                p_tot += p.points;
                m_tot += max;
            }
            Some(arrondi(p_tot / m_tot * 20.0))
        } else {
            None
        };
        let existant: Option<Uuid> = sqlx::query_scalar("SELECT id FROM ent_exa_ccf_evaluation WHERE etablissement_id = $1 AND situation_id = $2 AND candidat_id = $3 FOR NO KEY UPDATE").bind(etab).bind(situation).bind(candidat).fetch_optional(&mut *tx).await.map_err(db)?;
        let eid = match existant {
            Some(id) => {
                sqlx::query("UPDATE ent_exa_ccf_evaluation SET statut = $3, note = $4::float8, motif = $5, evalue_par = $6, evalue_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab).bind(id).bind(&e.statut).bind(note).bind(motif).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
                sqlx::query("DELETE FROM ent_exa_ccf_evaluation_critere WHERE etablissement_id = $1 AND evaluation_id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query("INSERT INTO ent_exa_ccf_evaluation (id, etablissement_id, situation_id, lignee_id, candidat_id, statut, note, motif, evalue_par) VALUES ($1, $2, $3, $4, $5, $6, $7::float8, $8, $9)")
                    .bind(id).bind(etab).bind(situation).bind(lignee).bind(candidat).bind(&e.statut).bind(note).bind(motif).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
                id
            }
        };
        if note.is_some() {
            for p in &e.points {
                sqlx::query("INSERT INTO ent_exa_ccf_evaluation_critere (id, etablissement_id, evaluation_id, critere_id, points) VALUES ($1, $2, $3, $4, $5::float8)")
                    .bind(Uuid::new_v4()).bind(etab).bind(eid).bind(p.critere_id).bind(p.points).execute(&mut *tx).await.map_err(erreur_garde)?;
            }
        }
        exa_evenement(&mut tx, etab, types::CCF_NOTE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(note)
    }

    /// Arrête le procès-verbal (EXA-303) : grille complète pour tous les candidats inscrits ; une absence justifiée exige une situation
    /// de remplacement. Rend l'empreinte du PV.
    pub async fn examens_ccf_pv_arreter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, etat) = self
            .exa_ccf_acces(&mut tx, etab, acteur, role, situation, false)
            .await?;
        if etat != "prevue" {
            return Err(refus(RefusMetier::Conflit, "Procès-verbal déjà arrêté."));
        }
        let remplace: Option<Uuid> = sqlx::query_scalar(
            "SELECT remplace_id FROM ent_exa_ccf_situation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(situation)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let manquants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_exa_candidat c WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.statut = 'inscrit' AND c.retire_le IS NULL
                AND ($4::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation o WHERE o.etablissement_id = c.etablissement_id AND o.situation_id = $4 AND o.candidat_id = c.id AND o.statut = 'absent_justifie'))
                AND NOT EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation e WHERE e.etablissement_id = c.etablissement_id AND e.situation_id = $3 AND e.candidat_id = c.id
                                 AND (e.statut <> 'absent_justifie' OR EXISTS (SELECT 1 FROM ent_exa_ccf_situation r WHERE r.etablissement_id = e.etablissement_id AND r.remplace_id = e.situation_id)))")
            .bind(etab).bind(epreuve).bind(situation).bind(remplace).fetch_one(&mut *tx).await.map_err(db)?;
        if manquants > 0 {
            return Err(refus(RefusMetier::Conflit, "Grille incomplète : tous les candidats doivent être évalués (une absence justifiée exige une situation de remplacement)."));
        }
        let lignes: Vec<(Uuid, String, Option<f64>)> = sqlx::query_as("SELECT candidat_id, statut, note::float8 FROM ent_exa_ccf_evaluation WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY candidat_id").bind(etab).bind(situation).fetch_all(&mut *tx).await.map_err(db)?;
        let mut h = Sha256::new();
        h.update(situation.as_bytes());
        for (c, s, n) in &lignes {
            h.update(format!(
                "|{c}|{s}|{}",
                n.map(|n| format!("{n:.2}")).unwrap_or_default()
            ));
        }
        let empreinte: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
        sqlx::query("UPDATE ent_exa_ccf_situation SET etat = 'pv_arrete', pv_empreinte = $3, pv_arrete_par = $4, pv_arrete_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(situation).bind(&empreinte).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::CCF_PV, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(empreinte)
    }

    /// Signe le PV arrêté (EXA-303) : chaque évaluateur de la situation, une fois.
    pub async fn examens_ccf_pv_signer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (_, etat) = self
            .exa_ccf_acces(&mut tx, etab, acteur, role, situation, true)
            .await?;
        if etat != "pv_arrete" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le procès-verbal n'est pas arrêté.",
            ));
        }
        sqlx::query("INSERT INTO ent_exa_ccf_pv_signature (id, etablissement_id, situation_id, user_id) VALUES ($1, $2, $3, $4)")
            .bind(Uuid::new_v4()).bind(etab).bind(situation).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déclare le report manuel vers l'application nationale (EXA-308, secrétariat) : tous les évaluateurs ont signé. Une déclaration, pas une preuve.
    pub async fn examens_ccf_transmission_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as("SELECT etat, transmission_declaree_le FROM ent_exa_ccf_situation WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(situation).fetch_optional(&mut *tx).await.map_err(db)?;
        let (etat, deja) = r.ok_or_else(introuvable)?;
        if etat != "pv_arrete" || deja.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "PV non arrêté, ou transmission déjà déclarée.",
            ));
        }
        let non_signes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_ccf_evaluateur v WHERE v.etablissement_id = $1 AND v.situation_id = $2
              AND NOT EXISTS (SELECT 1 FROM ent_exa_ccf_pv_signature s WHERE s.etablissement_id = v.etablissement_id AND s.situation_id = v.situation_id AND s.user_id = v.user_id)")
            .bind(etab).bind(situation).fetch_one(&mut *tx).await.map_err(db)?;
        if non_signes > 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Des évaluateurs n'ont pas encore signé le procès-verbal.",
            ));
        }
        sqlx::query("UPDATE ent_exa_ccf_situation SET transmission_declaree_par = $3, transmission_declaree_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(situation).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Tableau des CCF d'une épreuve (EXA-307) : candidats manquants, PV non arrêtés ou non signés. Gestion.
    pub async fn examens_ccf_tableau_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<SituationVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String, DateTime<Utc>, Option<Uuid>, String, Option<DateTime<Utc>>, Option<DateTime<Utc>>, i64)> = sqlx::query_as(
            "SELECT s.id, s.genre, s.libelle, s.discipline, s.prevue_le, s.remplace_id, s.etat, s.pv_arrete_le, s.transmission_declaree_le,
                    (SELECT count(*) FROM ent_exa_candidat c WHERE c.etablissement_id = s.etablissement_id AND c.epreuve_id = s.epreuve_id AND c.statut = 'inscrit' AND c.retire_le IS NULL
                        AND (s.remplace_id IS NULL OR EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation o WHERE o.etablissement_id = c.etablissement_id AND o.situation_id = s.remplace_id AND o.candidat_id = c.id AND o.statut = 'absent_justifie'))
                        AND NOT EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation e WHERE e.etablissement_id = c.etablissement_id AND e.situation_id = s.id AND e.candidat_id = c.id))
               FROM ent_exa_ccf_situation s WHERE s.etablissement_id = $1 AND s.epreuve_id = $2 ORDER BY s.prevue_le, s.id LIMIT 500")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = vec![];
        for (
            id,
            genre,
            libelle,
            discipline,
            prevue_le,
            remplace_id,
            etat,
            pv_arrete_le,
            transmission_declaree_le,
            candidats_manquants,
        ) in l
        {
            let evaluateurs: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_exa_ccf_evaluateur WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY user_id").bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            let signatures: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_exa_ccf_pv_signature WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY user_id").bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            let criteres: Vec<(Uuid, String, f64)> = sqlx::query_as("SELECT id, libelle, maximum::float8 FROM ent_exa_ccf_critere WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY ordre, id").bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            let criteres = criteres
                .into_iter()
                .map(|(id, libelle, maximum)| CritereVue {
                    id,
                    libelle,
                    maximum,
                })
                .collect();
            out.push(SituationVue {
                id,
                genre,
                libelle,
                discipline,
                prevue_le,
                remplace_id,
                etat,
                pv_arrete_le,
                transmission_declaree_le,
                evaluateurs,
                signatures,
                candidats_manquants,
                criteres,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Calcul 50/50 du chef-d'œuvre d'un élève, affiché pour information (EXA-305, R-EX21). Gestion et évaluateurs concernés.
    pub async fn examens_ccf_chef_oeuvre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<ChefOeuvre, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gestion = match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let l: Vec<(String, f64)> = sqlx::query_as(
            "SELECT s.genre, e.note::float8 FROM ent_exa_ccf_evaluation e
               JOIN ent_exa_ccf_situation s ON s.etablissement_id = e.etablissement_id AND s.id = e.situation_id AND s.genre IN ('chef_oeuvre_elaboration', 'chef_oeuvre_oral')
               JOIN ent_exa_candidat c ON c.etablissement_id = e.etablissement_id AND c.id = e.candidat_id AND c.eleve_id = $2
              WHERE e.etablissement_id = $1 AND e.statut = 'evalue'
                AND ($4 OR EXISTS (SELECT 1 FROM ent_exa_ccf_evaluateur v WHERE v.etablissement_id = s.etablissement_id AND v.situation_id = s.id AND v.user_id = $3))
              ORDER BY e.evalue_le")
            .bind(etab).bind(eleve).bind(acteur).bind(gestion).fetch_all(&mut *tx).await.map_err(db)?;
        if !gestion && l.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        tx.commit().await.map_err(db)?;
        let derniere = |g: &str| l.iter().rev().find(|(x, _)| x == g).map(|(_, n)| *n);
        let (elaboration, oral) = (
            derniere("chef_oeuvre_elaboration"),
            derniere("chef_oeuvre_oral"),
        );
        Ok(ChefOeuvre {
            elaboration,
            oral,
            moyenne_affichee: elaboration.zip(oral).map(|(a, b)| arrondi((a + b) / 2.0)),
        })
    }
}
