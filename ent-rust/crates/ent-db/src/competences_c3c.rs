//! Socle 22 (compétences), lot C3c : projets du bilan périodique — EPI, AP, parcours (`22_COMPETENCES.md` §17.3 CMP-116, CMP-145).
//! Migration 2451. Un projet de l'année, ses cours, les élèves rattachés (dates). Ni suppression ni réécriture de l'identité : on clôt.
//! Droit : déclarer = personnel (direction, administrateur, professeurs) ; rattacher un élève = direction/administrateur, ou le
//! personnel autorisé à évaluer cet élève ; lire les projets d'un élève = `competences.lire` sur cet élève.

use chrono::NaiveDate;
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

const NATURES: [&str; 7] = ["epi", "ap", "parcours_avenir", "parcours_citoyen", "peac", "parcours_sante", "autre"];

#[derive(Debug, Clone, Deserialize)]
pub struct DeclarerProjet {
    pub annee_id: Uuid,
    pub nature: String,
    pub thematique: Option<String>,
    pub intitule: String,
    #[serde(default)]
    pub description: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub cours_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RattacherEleve {
    pub projet_id: Uuid,
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjetVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub thematique: Option<String>,
    pub intitule: String,
    pub description: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub cours_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RattachementVue {
    pub id: Uuid,
    pub projet_id: Uuid,
    pub eleve_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

fn est_personnel(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) || Role::parse(role).is_some_and(|r| r.is_staff())
}

impl PgEnt {
    /// Déclare un projet de l'année avec les cours qui le portent (CMP-116).
    pub async fn competences_projet_declarer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: DeclarerProjet) -> Result<ProjetVue, EntDbError> {
        if !est_personnel(role) {
            return Err(introuvable());
        }
        let intitule = cmd.intitule.trim().to_string();
        let thematique = cmd.thematique.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string);
        if !NATURES.contains(&cmd.nature.as_str())
            || intitule.is_empty()
            || intitule.chars().count() > 160
            || cmd.description.chars().count() > 600
            || thematique.as_ref().is_some_and(|t| t.chars().count() > 120)
            || cmd.au.is_some_and(|au| au < cmd.du)
        {
            return Err(refus(RefusMetier::Invalide, "nature, intitulé, thématique, description ou dates invalides"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.annee_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        annee.ok_or_else(introuvable)?;
        for c in &cmd.cours_ids {
            let ok: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_cours WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3")
                .bind(etab)
                .bind(c)
                .bind(cmd.annee_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            ok.ok_or_else(|| refus(RefusMetier::Invalide, "cours inconnu ou d'une autre année"))?;
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO cmp_projet (id, etablissement_id, annee_id, nature, thematique, intitule, description, du, au, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(id)
            .bind(etab)
            .bind(cmd.annee_id)
            .bind(&cmd.nature)
            .bind(&thematique)
            .bind(&intitule)
            .bind(&cmd.description)
            .bind(cmd.du)
            .bind(cmd.au)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for c in &cmd.cours_ids {
            sqlx::query("INSERT INTO cmp_projet_cours (etablissement_id, projet_id, cours_id) VALUES ($1,$2,$3) ON CONFLICT DO NOTHING")
                .bind(etab)
                .bind(id)
                .bind(c)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let v = projet_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Clôt un projet (date de fin) ; il ne se supprime pas.
    pub async fn competences_projet_clore_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, projet: Uuid, au: NaiveDate) -> Result<ProjetVue, EntDbError> {
        let _ = acteur;
        if !est_personnel(role) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE cmp_projet SET au = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND du <= $3")
            .bind(etab)
            .bind(projet)
            .bind(au)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Invalide, "projet inconnu ou date de fin antérieure au début"));
        }
        let v = projet_vue(&mut tx, etab, projet).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Rattache un élève à un projet (CMP-145). Un même rattachement répété ne crée rien de plus.
    pub async fn competences_projet_rattacher_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: RattacherEleve) -> Result<RattachementVue, EntDbError> {
        let admin = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if !est_personnel(role) || (!admin && !self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, cmd.eleve_id).await?) {
            return Err(introuvable());
        }
        if cmd.au.is_some_and(|au| au < cmd.du) {
            return Err(refus(RefusMetier::Invalide, "fin antérieure au début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let projet: Option<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as("SELECT du, au FROM cmp_projet WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.projet_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (pdu, pau) = projet.ok_or_else(introuvable)?;
        if cmd.du < pdu || pau.is_some_and(|a| cmd.du > a || cmd.au.is_some_and(|x| x > a)) {
            return Err(refus(RefusMetier::Invalide, "le rattachement sort des dates du projet"));
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO cmp_projet_eleve (etablissement_id, projet_id, eleve_id, du, au, cree_par) VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, projet_id, eleve_id, du) DO UPDATE SET au = EXCLUDED.au, modifie_le = now() RETURNING id",
        )
        .bind(etab)
        .bind(cmd.projet_id)
        .bind(cmd.eleve_id)
        .bind(cmd.du)
        .bind(cmd.au)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let r = sqlx::query("SELECT id, projet_id, eleve_id, du, au FROM cmp_projet_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(RattachementVue { id: r.get("id"), projet_id: r.get("projet_id"), eleve_id: r.get("eleve_id"), du: r.get("du"), au: r.get("au") })
    }

    /// Projets d'un élève (rattachements en cours ou passés), pour le bilan périodique.
    pub async fn competences_projets_eleve_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<ProjetVue>, EntDbError> {
        if !self.autoriser_eleve(etab, acteur, role, Action::CompetencesLire, eleve).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT p.id FROM cmp_projet p JOIN cmp_projet_eleve e ON e.etablissement_id = p.etablissement_id AND e.projet_id = p.id
             WHERE p.etablissement_id = $1 AND e.eleve_id = $2 ORDER BY p.du, p.intitule",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(projet_vue(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Projets d'une année (personnel).
    pub async fn competences_projets_annee_for_actor(&self, etab: Uuid, role: &str, annee: Uuid) -> Result<Vec<ProjetVue>, EntDbError> {
        if !est_personnel(role) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_projet WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY nature, du, intitule")
            .bind(etab)
            .bind(annee)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(projet_vue(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

async fn projet_vue(conn: &mut sqlx::PgConnection, etab: Uuid, id: Uuid) -> Result<ProjetVue, EntDbError> {
    let r = sqlx::query("SELECT id, annee_id, nature, thematique, intitule, description, du, au FROM cmp_projet WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let cours: Vec<(Uuid,)> = sqlx::query_as("SELECT cours_id FROM cmp_projet_cours WHERE etablissement_id = $1 AND projet_id = $2 ORDER BY cours_id")
        .bind(etab)
        .bind(id)
        .fetch_all(conn)
        .await
        .map_err(db)?;
    Ok(ProjetVue {
        id: r.get("id"),
        annee_id: r.get("annee_id"),
        nature: r.get("nature"),
        thematique: r.get("thematique"),
        intitule: r.get("intitule"),
        description: r.get("description"),
        du: r.get("du"),
        au: r.get("au"),
        cours_ids: cours.into_iter().map(|c| c.0).collect(),
    })
}
