//! Socle 38 examens, lot EX10 : oraux, oral du DNB, grand oral blanc (`38_EXAMENS.md` §12.1, §12.2 ; EXA-280 à 289, R-EX21, R-EX27).
//! Migration 2769.
//!
//! - **Jurys** : constitués par la gestion, deux membres au moins pour recevoir un passage.
//! - **Sujets et questions** : le candidat (ou la gestion) déclare son sujet, dépose ses questions de grand oral ; la gestion valide.
//!   Une question tirée ne se rejoue pas.
//! - **Planning** : passages sans chevauchement (jury, candidat, salle) ; proposition automatique sur un jury, application explicite.
//!   Un absent reste en trace, un passage de rattrapage s'ajoute.
//! - **Notes** : saisies par un membre du jury du passage, **ajoutées seulement** (une version par saisie), calculées sur la grille si
//!   des critères sont donnés. Le verrou est posé par la gestion ; ensuite seule la gestion corrige, par une nouvelle version motivée
//!   (R-EX21). **Aucune note, aide à la notation ni suggestion par l'IA** (R-EX27). Les familles ne voient pas les notes ici :
//!   la publication suit la date nationale (EX13).
//!
//! Choix par défaut (D-069) : la convocation des jurys par message (8) et l'enregistrement audio (socle 27) sont hors de ce lot.

use chrono::{DateTime, Duration, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ORAL_JURY: &str = "examens.oral_jury";
    pub const ORAL_PASSAGE: &str = "examens.oral_passage";
    pub const ORAL_NOTE: &str = "examens.oral_note";
    pub const ORAL_VERROU: &str = "examens.oral_verrou";
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauJury {
    pub libelle: String,
    pub membres: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct JuryVue {
    pub id: Uuid,
    pub libelle: String,
    pub membres: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauSujetOral {
    pub intitule: String,
    pub groupe_ref: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SujetOralVue {
    pub id: Uuid,
    pub candidat_id: Uuid,
    pub intitule: String,
    pub groupe_ref: Option<Uuid>,
    pub etat: String,
    pub declare_le: DateTime<Utc>,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauPassage {
    pub candidat_id: Uuid,
    pub jury_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandePlanning {
    pub jury_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i64,
    #[serde(default)]
    pub pause_minutes: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PassageVue {
    pub id: Uuid,
    pub candidat_id: Uuid,
    pub jury_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub etat: String,
    pub rattrape_de: Option<Uuid>,
    pub verrouille: bool,
    pub question_tiree: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CritereNote {
    pub libelle: String,
    pub points: f64,
    pub maximum: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleNoteOral {
    /// Obligatoire sans critères ; avec critères, la note est calculée sur 20 depuis la grille.
    pub note: Option<f64>,
    #[serde(default)]
    pub criteres: Vec<CritereNote>,
    pub appreciation: Option<String>,
    /// Obligatoire pour une correction après verrou (gestion).
    pub motif_correction: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoteOralVue {
    pub version: i32,
    pub note: f64,
    pub appreciation: Option<String>,
    pub saisi_par: Uuid,
    pub saisi_le: DateTime<Utc>,
    pub motif_correction: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonPassage {
    pub epreuve_id: Uuid,
    pub candidat_id: Uuid,
    pub jury: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub salle_epreuve_id: Option<Uuid>,
    pub etat: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PropositionPlanning {
    pub passages: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)>,
    pub appliques: bool,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(RefusMetier::Conflit, "Opération impossible : chevauchement, jury incomplet, passage verrouillé ou état incompatible.");
        }
        if d.is_unique_violation() {
            return refus(
                RefusMetier::Conflit,
                "Déjà enregistré (passage, sujet, jury ou version).",
            );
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
    /// Le candidat est l'élève connecté (ou son titulaire) ; sinon `Forbidden`.
    async fn exa_oral_candidat_moi(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
    ) -> Result<(), EntDbError> {
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_exa_candidat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(candidat)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let Some(eleve) = eleve else {
            return Err(EntDbError::Forbidden);
        };
        let ok = match Role::parse(role) {
            Some(Role::Eleve) => sqlx::query_scalar::<_, bool>("SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)")
                .bind(etab).bind(acteur).bind(eleve).fetch_one(&mut *conn).await.map_err(db)?,
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn exa_oral_membre(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        jury: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_oral_jury_membre WHERE etablissement_id = $1 AND jury_id = $2 AND user_id = $3)")
            .bind(etab).bind(jury).bind(acteur).fetch_one(conn).await.map_err(db)
    }

    // ── Jurys (EXA-283) ──

    pub async fn examens_oral_jury_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        n: NouveauJury,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let lib = n.libelle.trim();
        if lib.is_empty() || lib.chars().count() > 120 {
            return Err(refus(
                RefusMetier::Invalide,
                "Nom de jury : 1 à 120 caractères.",
            ));
        }
        let mut membres = n.membres.clone();
        membres.sort();
        membres.dedup();
        if membres.len() < 2 {
            return Err(refus(
                RefusMetier::Invalide,
                "Un jury compte deux membres au moins.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_oral_jury (id, etablissement_id, epreuve_id, libelle, cree_par) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(etab).bind(epreuve).bind(lib).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        for m in membres {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
                .bind(etab).bind(m).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Un membre de jury est du personnel de l'établissement.",
                ));
            }
            sqlx::query("INSERT INTO ent_exa_oral_jury_membre (id, etablissement_id, jury_id, user_id, ajoute_par) VALUES ($1, $2, $3, $4, $5)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(m).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        exa_evenement(&mut tx, etab, types::ORAL_JURY, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn examens_oral_juries_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<JuryVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let j: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, libelle FROM ent_exa_oral_jury WHERE etablissement_id = $1 AND epreuve_id = $2 ORDER BY libelle LIMIT 200").bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = vec![];
        for (id, libelle) in j {
            let membres: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_exa_oral_jury_membre WHERE etablissement_id = $1 AND jury_id = $2 ORDER BY user_id").bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            out.push(JuryVue {
                id,
                libelle,
                membres,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ── Sujets et questions (EXA-281, 282, 289) ──

    /// Déclare son sujet ou projet : le candidat lui-même, ou la gestion pour lui.
    pub async fn examens_oral_sujet_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        n: NouveauSujetOral,
    ) -> Result<Uuid, EntDbError> {
        let t = n.intitule.trim();
        if t.is_empty() || t.chars().count() > 300 {
            return Err(refus(
                RefusMetier::Invalide,
                "Intitulé : 1 à 300 caractères.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_oral_acces_candidat(&mut tx, etab, acteur, role, candidat)
            .await?;
        let epreuve: Uuid = sqlx::query_scalar(
            "SELECT epreuve_id FROM ent_exa_candidat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(candidat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_oral_sujet (id, etablissement_id, epreuve_id, candidat_id, intitule, groupe_ref, declare_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(epreuve).bind(candidat).bind(t).bind(n.groupe_ref).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn exa_oral_acces_candidat(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
    ) -> Result<(), EntDbError> {
        match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => Ok(()),
            Err(EntDbError::Forbidden) => {
                self.exa_oral_candidat_moi(conn, etab, acteur, role, candidat)
                    .await
            }
            Err(e) => Err(e),
        }
    }

    /// Valide ou refuse un sujet (gestion) ; un refus porte un motif.
    pub async fn examens_oral_sujet_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        valide: bool,
        motif: Option<String>,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let motif = motif
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        if (!valide && motif.is_none()) || motif.as_deref().is_some_and(|m| m.chars().count() > 300)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Un refus porte un motif de 300 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_exa_oral_sujet SET etat = $3, decide_par = $4, decide_le = now(), motif = $5 WHERE etablissement_id = $1 AND id = $2 AND etat = 'declare'")
            .bind(etab).bind(id).bind(if valide { "valide" } else { "refuse" }).bind(acteur).bind(motif).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_oral_sujet WHERE etablissement_id = $1 AND id = $2)").bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            return Err(if existe {
                refus(RefusMetier::Conflit, "Ce sujet est déjà décidé.")
            } else {
                introuvable()
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn examens_oral_sujets_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<SujetOralVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, Option<Uuid>, String, DateTime<Utc>, Option<String>)> = sqlx::query_as(
            "SELECT id, candidat_id, intitule, groupe_ref, etat, declare_le, motif FROM ent_exa_oral_sujet WHERE etablissement_id = $1 AND epreuve_id = $2 ORDER BY declare_le, id LIMIT 1000")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, candidat_id, intitule, groupe_ref, etat, declare_le, motif)| SujetOralVue {
                    id,
                    candidat_id,
                    intitule,
                    groupe_ref,
                    etat,
                    declare_le,
                    motif,
                },
            )
            .collect())
    }

    /// Dépose une question de grand oral (20 au plus par candidat).
    pub async fn examens_oral_question_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        texte: String,
    ) -> Result<Uuid, EntDbError> {
        let t = texte.trim();
        if t.is_empty() || t.chars().count() > 500 {
            return Err(refus(
                RefusMetier::Invalide,
                "Question : 1 à 500 caractères.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_oral_acces_candidat(&mut tx, etab, acteur, role, candidat)
            .await?;
        let r: Option<(Uuid,)> = sqlx::query_as("SELECT epreuve_id FROM ent_exa_candidat WHERE etablissement_id = $1 AND id = $2 AND statut = 'inscrit' AND retire_le IS NULL").bind(etab).bind(candidat).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve,) = r.ok_or_else(introuvable)?;
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_oral_question WHERE etablissement_id = $1 AND candidat_id = $2").bind(etab).bind(candidat).fetch_one(&mut *tx).await.map_err(db)?;
        if n >= 20 {
            return Err(refus(RefusMetier::Conflit, "Vingt questions au plus."));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_oral_question (id, etablissement_id, epreuve_id, candidat_id, texte, depose_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(epreuve).bind(candidat).bind(t).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    // ── Planning et passages (EXA-284, 285, 288) ──

    pub async fn examens_oral_passage_planifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        n: NouveauPassage,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = self
            .exa_oral_inserer_passage(&mut tx, etab, acteur, epreuve, &n, None)
            .await?;
        exa_evenement(&mut tx, etab, types::ORAL_PASSAGE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn exa_oral_inserer_passage(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        epreuve: Uuid,
        n: &NouveauPassage,
        rattrape_de: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        if let Some(s) = n.salle_epreuve_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2 AND epreuve_id = $3)").bind(etab).bind(s).bind(epreuve).fetch_one(&mut *conn).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_oral_passage (id, etablissement_id, epreuve_id, candidat_id, jury_id, salle_epreuve_id, debut, fin, rattrape_de, cree_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(id).bind(etab).bind(epreuve).bind(n.candidat_id).bind(n.jury_id).bind(n.salle_epreuve_id).bind(n.debut).bind(n.fin).bind(rattrape_de).bind(acteur).execute(conn).await.map_err(erreur_garde)?;
        Ok(id)
    }

    /// Propose (ou applique) un planning : les candidats sans passage actif, à la suite sur un jury (EXA-284). Aucune IA : ordre alphabétique.
    pub async fn examens_oral_planning_proposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        d: DemandePlanning,
        appliquer: bool,
    ) -> Result<PropositionPlanning, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        if !(5..=120).contains(&d.duree_minutes) || !(0..=60).contains(&d.pause_minutes) {
            return Err(refus(
                RefusMetier::Invalide,
                "Passage de 5 à 120 minutes, pause de 0 à 60.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cands: Vec<Uuid> = sqlx::query_scalar(
            "SELECT c.id FROM ent_exa_candidat c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.epreuve_id = $2 AND c.statut = 'inscrit' AND c.retire_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_exa_oral_passage p WHERE p.etablissement_id = c.etablissement_id AND p.candidat_id = c.id AND p.etat <> 'absent')
              ORDER BY e.nom, e.prenom, c.id LIMIT 500")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut t = d.debut;
        let mut passages = vec![];
        for c in cands {
            let fin = t + Duration::minutes(d.duree_minutes);
            if appliquer {
                self.exa_oral_inserer_passage(
                    &mut tx,
                    etab,
                    acteur,
                    epreuve,
                    &NouveauPassage {
                        candidat_id: c,
                        jury_id: d.jury_id,
                        salle_epreuve_id: d.salle_epreuve_id,
                        debut: t,
                        fin,
                    },
                    None,
                )
                .await?;
            }
            passages.push((c, t, fin));
            t = fin + Duration::minutes(d.pause_minutes);
        }
        if appliquer && !passages.is_empty() {
            exa_evenement(&mut tx, etab, types::ORAL_PASSAGE, epreuve, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(PropositionPlanning {
            passages,
            appliques: appliquer,
        })
    }

    /// Marque un passage tenu ou absent : un membre du jury, ou la gestion.
    pub async fn examens_oral_passage_marquer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        absent: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, jury) = self
            .exa_oral_passage_acces(&mut tx, etab, acteur, role, id)
            .await?;
        let _ = jury;
        let n = sqlx::query("UPDATE ent_exa_oral_passage SET etat = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'planifie'")
            .bind(etab).bind(id).bind(if absent { "absent" } else { "passe" }).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce passage n'est plus à tenir.",
            ));
        }
        exa_evenement(&mut tx, etab, types::ORAL_PASSAGE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passage de rattrapage d'un absent (EXA-288) : la gestion donne un nouveau créneau.
    pub async fn examens_oral_rattrapage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        absent: Uuid,
        jury: Uuid,
        salle: Option<Uuid>,
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Uuid, String)> = sqlx::query_as("SELECT epreuve_id, candidat_id, etat FROM ent_exa_oral_passage WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(absent).fetch_optional(&mut *tx).await.map_err(db)?;
        let (epreuve, candidat, etat) = r.ok_or_else(introuvable)?;
        if etat != "absent" {
            return Err(refus(
                RefusMetier::Conflit,
                "Seul un passage marqué absent se rattrape.",
            ));
        }
        let id = self
            .exa_oral_inserer_passage(
                &mut tx,
                etab,
                acteur,
                epreuve,
                &NouveauPassage {
                    candidat_id: candidat,
                    jury_id: jury,
                    salle_epreuve_id: salle,
                    debut,
                    fin,
                },
                Some(absent),
            )
            .await?;
        exa_evenement(&mut tx, etab, types::ORAL_PASSAGE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Épreuve et jury du passage, après contrôle : gestion ou membre du jury.
    async fn exa_oral_passage_acces(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Uuid, Uuid), EntDbError> {
        let r: Option<(Uuid, Uuid)> = sqlx::query_as("SELECT epreuve_id, jury_id FROM ent_exa_oral_passage WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?;
        let Some((epreuve, jury)) = r else {
            return Err(EntDbError::Forbidden);
        };
        match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => Ok((epreuve, jury)),
            Err(EntDbError::Forbidden) => {
                if self.exa_oral_membre(conn, etab, acteur, jury).await? {
                    Ok((epreuve, jury))
                } else {
                    Err(EntDbError::Forbidden)
                }
            }
            Err(e) => Err(e),
        }
    }

    /// Tire une question au sort pour le passage (une seule fois, jamais rejouée).
    pub async fn examens_oral_question_tirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        passage: Uuid,
    ) -> Result<String, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_oral_passage_acces(&mut tx, etab, acteur, role, passage)
            .await?;
        let (candidat, deja, etat): (Uuid, Option<Uuid>, String) = sqlx::query_as("SELECT candidat_id, question_tiree_id, etat FROM ent_exa_oral_passage WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(passage).fetch_one(&mut *tx).await.map_err(db)?;
        if deja.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "La question de ce passage est déjà tirée.",
            ));
        }
        if etat != "planifie" && etat != "passe" {
            return Err(refus(RefusMetier::Conflit, "Ce passage n'a pas lieu."));
        }
        let q: Option<(Uuid, String)> = sqlx::query_as("SELECT id, texte FROM ent_exa_oral_question WHERE etablissement_id = $1 AND candidat_id = $2 AND tire_le IS NULL ORDER BY random() LIMIT 1 FOR UPDATE")
            .bind(etab).bind(candidat).fetch_optional(&mut *tx).await.map_err(db)?;
        let (qid, texte) = q.ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "Aucune question disponible pour ce candidat.",
            )
        })?;
        sqlx::query("UPDATE ent_exa_oral_question SET tire_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(qid).execute(&mut *tx).await.map_err(erreur_garde)?;
        sqlx::query("UPDATE ent_exa_oral_passage SET question_tiree_id = $3 WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(passage).bind(qid).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(texte)
    }

    // ── Notes (EXA-286, 287, R-EX21) ──

    /// Saisit une note (nouvelle version). Un membre du jury du passage avant le verrou ; la gestion, avec motif, après le verrou.
    pub async fn examens_oral_note_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        passage: Uuid,
        n: NouvelleNoteOral,
    ) -> Result<i32, EntDbError> {
        let note = if n.criteres.is_empty() {
            n.note
                .ok_or_else(|| refus(RefusMetier::Invalide, "Indiquez la note, ou la grille."))?
        } else {
            if n.criteres.len() > 20
                || n.criteres.iter().any(|c| {
                    c.libelle.trim().is_empty()
                        || !c.points.is_finite()
                        || !c.maximum.is_finite()
                        || c.maximum <= 0.0
                        || c.points < 0.0
                        || c.points > c.maximum
                })
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Grille invalide : points entre 0 et le maximum de chaque critère.",
                ));
            }
            let (p, m): (f64, f64) = n
                .criteres
                .iter()
                .fold((0.0, 0.0), |(p, m), c| (p + c.points, m + c.maximum));
            arrondi(p / m * 20.0)
        };
        if !note.is_finite() || !(0.0..=20.0).contains(&note) {
            return Err(refus(RefusMetier::Invalide, "Note entre 0 et 20."));
        }
        let note = arrondi(note);
        let motif = n
            .motif_correction
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300)
            || n.appreciation
                .as_deref()
                .is_some_and(|a| a.trim().chars().count() > 600)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Motif : 300 caractères, appréciation : 600.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, jury) = self
            .exa_oral_passage_acces(&mut tx, etab, acteur, role, passage)
            .await?;
        let (verrou, etat): (Option<DateTime<Utc>>, String) = sqlx::query_as("SELECT verrou_le, etat FROM ent_exa_oral_passage WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(passage).fetch_one(&mut *tx).await.map_err(db)?;
        if etat != "passe" {
            return Err(refus(
                RefusMetier::Conflit,
                "Le passage n'est pas marqué tenu.",
            ));
        }
        if verrou.is_some() {
            // Après verrou : la gestion seule, avec motif ; un membre de jury ne modifie plus.
            if self.exa_gestion(etab, acteur, role).await.is_err() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Notes verrouillées : seule la gestion corrige, par une version motivée.",
                ));
            }
            if motif.is_none() {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une correction après verrou porte un motif.",
                ));
            }
        } else if !self.exa_oral_membre(&mut tx, etab, acteur, jury).await? {
            return Err(EntDbError::Forbidden);
        }
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(max(version), 0) + 1 FROM ent_exa_oral_note WHERE etablissement_id = $1 AND passage_id = $2").bind(etab).bind(passage).fetch_one(&mut *tx).await.map_err(db)?;
        let nid = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_oral_note (id, etablissement_id, passage_id, version, note, appreciation, saisi_par, motif_correction) VALUES ($1, $2, $3, $4, $5::float8, $6, $7, $8)")
            .bind(nid).bind(etab).bind(passage).bind(version).bind(note).bind(n.appreciation.as_deref().map(str::trim).filter(|a| !a.is_empty())).bind(acteur).bind(motif).execute(&mut *tx).await.map_err(erreur_garde)?;
        for c in &n.criteres {
            sqlx::query("INSERT INTO ent_exa_oral_note_critere (id, etablissement_id, note_id, libelle, points, maximum) VALUES ($1, $2, $3, $4, $5::float8, $6::float8)")
                .bind(Uuid::new_v4()).bind(etab).bind(nid).bind(c.libelle.trim()).bind(c.points).bind(c.maximum).execute(&mut *tx).await.map_err(erreur_garde)?;
        }
        exa_evenement(&mut tx, etab, types::ORAL_NOTE, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(version)
    }

    /// Verrouille les notes des passages tenus et notés d'une épreuve (EXA-287, gestion) ; rend le nombre de passages verrouillés.
    pub async fn examens_oral_verrouiller_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<i64, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let n = sqlx::query("UPDATE ent_exa_oral_passage p SET verrou_par = $3, verrou_le = now()
                              WHERE p.etablissement_id = $1 AND p.epreuve_id = $2 AND p.etat = 'passe' AND p.verrou_le IS NULL
                                AND EXISTS (SELECT 1 FROM ent_exa_oral_note n WHERE n.etablissement_id = p.etablissement_id AND n.passage_id = p.id)")
            .bind(etab).bind(epreuve).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        if n > 0 {
            exa_evenement(&mut tx, etab, types::ORAL_VERROU, epreuve, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Historique des notes d'un passage : jury du passage et gestion.
    pub async fn examens_oral_notes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        passage: Uuid,
    ) -> Result<Vec<NoteOralVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_oral_passage_acces(&mut tx, etab, acteur, role, passage)
            .await?;
        let l: Vec<(i32, f64, Option<String>, Uuid, DateTime<Utc>, Option<String>)> = sqlx::query_as(
            "SELECT version, note::float8, appreciation, saisi_par, saisi_le, motif_correction FROM ent_exa_oral_note WHERE etablissement_id = $1 AND passage_id = $2 ORDER BY version")
            .bind(etab).bind(passage).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(version, note, appreciation, saisi_par, saisi_le, motif_correction)| {
                    NoteOralVue {
                        version,
                        note,
                        appreciation,
                        saisi_par,
                        saisi_le,
                        motif_correction,
                    }
                },
            )
            .collect())
    }

    /// Passages d'une épreuve : la gestion voit tout, un membre de jury voit ceux de ses jurys, les autres sont refusés.
    pub async fn examens_oral_passages_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<PassageVue>, EntDbError> {
        let gestion = match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => true,
            Err(EntDbError::Forbidden) => false,
            Err(e) => return Err(e),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, Option<Uuid>, DateTime<Utc>, DateTime<Utc>, String, Option<Uuid>, bool, Option<String>)> = sqlx::query_as(
            "SELECT p.id, p.candidat_id, p.jury_id, p.salle_epreuve_id, p.debut, p.fin, p.etat, p.rattrape_de, p.verrou_le IS NOT NULL, q.texte
               FROM ent_exa_oral_passage p LEFT JOIN ent_exa_oral_question q ON q.etablissement_id = p.etablissement_id AND q.id = p.question_tiree_id
              WHERE p.etablissement_id = $1 AND p.epreuve_id = $2
                AND ($4 OR EXISTS (SELECT 1 FROM ent_exa_oral_jury_membre m WHERE m.etablissement_id = p.etablissement_id AND m.jury_id = p.jury_id AND m.user_id = $3))
              ORDER BY p.debut, p.id LIMIT 1000")
            .bind(etab).bind(epreuve).bind(acteur).bind(gestion).fetch_all(&mut *tx).await.map_err(db)?;
        if !gestion && l.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    candidat_id,
                    jury_id,
                    salle_epreuve_id,
                    debut,
                    fin,
                    etat,
                    rattrape_de,
                    verrouille,
                    question_tiree,
                )| PassageVue {
                    id,
                    candidat_id,
                    jury_id,
                    salle_epreuve_id,
                    debut,
                    fin,
                    etat,
                    rattrape_de,
                    verrouille,
                    question_tiree,
                },
            )
            .collect())
    }

    /// Mes passages d'oral (élève connecté ou enfants du titulaire) : créneau, jury, salle. Jamais de note ni de question tirée.
    pub async fn examens_oral_mes_passages_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonPassage>, EntDbError> {
        let eleves: Vec<Uuid> = match Role::parse(role) {
            Some(Role::Parent) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let v = crate::examens_ex6::eleves_convoques_du_titulaire(&mut tx, etab, acteur)
                    .await?;
                tx.commit().await.map_err(db)?;
                v
            }
            Some(Role::Eleve) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let v: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2").bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
                tx.commit().await.map_err(db)?;
                v
            }
            _ => return Err(EntDbError::Forbidden),
        };
        if eleves.is_empty() {
            return Ok(vec![]);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, DateTime<Utc>, DateTime<Utc>, Option<Uuid>, String)> = sqlx::query_as(
            "SELECT p.epreuve_id, p.candidat_id, j.libelle, p.debut, p.fin, p.salle_epreuve_id, p.etat
               FROM ent_exa_oral_passage p JOIN ent_exa_candidat c ON c.etablissement_id = p.etablissement_id AND c.id = p.candidat_id
               JOIN ent_exa_oral_jury j ON j.etablissement_id = p.etablissement_id AND j.id = p.jury_id
              WHERE p.etablissement_id = $1 AND c.eleve_id = ANY($2) AND p.etat <> 'absent' AND p.fin >= now() - interval '1 day'
              ORDER BY p.debut LIMIT 200")
            .bind(etab).bind(&eleves).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(epreuve_id, candidat_id, jury, debut, fin, salle_epreuve_id, etat)| MonPassage {
                    epreuve_id,
                    candidat_id,
                    jury,
                    debut,
                    fin,
                    salle_epreuve_id,
                    etat,
                },
            )
            .collect())
    }
}
