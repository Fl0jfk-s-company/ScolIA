//! Socle 22 (compétences), lot C3c : projets du bilan périodique — EPI, AP, parcours (`22_COMPETENCES.md` §17.3 CMP-116, CMP-145).
//! Migration 2453. Un projet de l'année, ses cours, les élèves rattachés (dates). Ni suppression ni réécriture de l'identité : on clôt.
//! Droit : déclarer = `competences.projet_declare` (direction, professeurs) ; clore = l'auteur, un professeur d'un des cours du
//! projet ou la direction ; rattacher un élève et lire ses projets = direction/administrateur ou `competences.evaluer` sur lui.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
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

/// Projet d'un élève, avec son rattachement et son appréciation (CMP-145).
#[derive(Debug, Clone, Serialize)]
pub struct ProjetEleveVue {
    #[serde(flatten)]
    pub projet: ProjetVue,
    pub rattachement_id: Uuid,
    pub appreciation: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApprecierProjet {
    pub eleve_id: Uuid,
    pub rattachement_id: Uuid,
    /// Vide : l'appréciation est effacée.
    pub appreciation: String,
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
        self.c1_exiger(etab, acteur, role, Action::CompetencesProjetDeclarer).await?;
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
        let (debut, fin) = bornes_annee(&mut tx, etab, cmd.annee_id).await?;
        if cmd.du < debut || cmd.du > fin || cmd.au.is_some_and(|au| au > fin) {
            return Err(refus(RefusMetier::Invalide, "les dates du projet sortent de l'année scolaire"));
        }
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

    /// Clôt un projet (date de fin, qui et quand) ; il ne se supprime pas et ne se rouvre pas.
    pub async fn competences_projet_clore_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, projet: Uuid, au: NaiveDate) -> Result<ProjetVue, EntDbError> {
        self.c1_exiger(etab, acteur, role, Action::CompetencesProjetDeclarer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(NaiveDate, Option<NaiveDate>, Option<DateTime<Utc>>, Uuid, Uuid)> =
            sqlx::query_as("SELECT du, au, clos_le, cree_par, annee_id FROM cmp_projet WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(projet)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (du, fin_prevue, clos_le, auteur, annee) = ligne.ok_or_else(introuvable)?;
        if auteur != acteur && !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            let jour = jour_etab(&mut tx, etab).await?;
            let prof: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM cmp_projet_cours pc
                                 WHERE pc.etablissement_id = $1 AND pc.projet_id = $2 AND ent_prof_sur_cours($1, pc.cours_id, $3, $4, true))",
            )
            .bind(etab)
            .bind(projet)
            .bind(acteur)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !prof {
                return Err(EntDbError::Forbidden);
            }
        }
        if clos_le.is_some() {
            // La même clôture répétée ne change rien.
            if fin_prevue != Some(au) {
                return Err(refus(RefusMetier::Conflit, "projet déjà clos : la clôture ne se modifie plus"));
            }
        } else {
            if au < du {
                return Err(refus(RefusMetier::Invalide, "date de fin antérieure au début"));
            }
            if au > bornes_annee(&mut tx, etab, annee).await?.1 {
                return Err(refus(RefusMetier::Invalide, "la date de clôture sort de l'année scolaire"));
            }
            if fin_prevue.is_some_and(|f| au > f) {
                return Err(refus(RefusMetier::Conflit, "la clôture ne repousse pas la fin du projet"));
            }
            let apres: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM cmp_projet_eleve WHERE etablissement_id = $1 AND projet_id = $2 AND du > $3)")
                .bind(etab)
                .bind(projet)
                .bind(au)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if apres {
                return Err(refus(RefusMetier::Conflit, "des rattachements commencent après cette date"));
            }
            // Les rattachements encore ouverts au-delà s'arrêtent à la clôture.
            sqlx::query("UPDATE cmp_projet_eleve SET au = $3, modifie_le = now() WHERE etablissement_id = $1 AND projet_id = $2 AND (au IS NULL OR au > $3)")
                .bind(etab)
                .bind(projet)
                .bind(au)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            sqlx::query("UPDATE cmp_projet SET au = $3, clos_par = $4, clos_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(projet)
                .bind(au)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let v = projet_vue(&mut tx, etab, projet).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Rattache un élève à un projet (CMP-145). Un même rattachement répété ne crée rien de plus ; sa fin ne recule pas.
    pub async fn competences_projet_rattacher_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: RattacherEleve) -> Result<RattachementVue, EntDbError> {
        let admin = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if !est_personnel(role) || (!admin && !self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, cmd.eleve_id).await?) {
            return Err(introuvable());
        }
        if cmd.au.is_some_and(|au| au < cmd.du) {
            return Err(refus(RefusMetier::Invalide, "fin antérieure au début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let projet: Option<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as("SELECT du, au FROM cmp_projet WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(cmd.projet_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (pdu, pau) = projet.ok_or_else(introuvable)?;
        if cmd.du < pdu || pau.is_some_and(|a| cmd.du > a || cmd.au.is_some_and(|x| x > a)) {
            return Err(refus(RefusMetier::Invalide, "le rattachement sort des dates du projet"));
        }
        // Sans fin demandée, le rattachement s'arrête à la fin du projet.
        let fin = cmd.au.or(pau);
        let existant: Option<(Option<NaiveDate>,)> = sqlx::query_as("SELECT au FROM cmp_projet_eleve WHERE etablissement_id = $1 AND projet_id = $2 AND eleve_id = $3 AND du = $4")
            .bind(etab)
            .bind(cmd.projet_id)
            .bind(cmd.eleve_id)
            .bind(cmd.du)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if let Some((Some(ancienne),)) = existant {
            if fin.is_none_or(|f| f > ancienne) {
                return Err(refus(RefusMetier::Conflit, "rattachement déjà terminé : il ne se rouvre pas"));
            }
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO cmp_projet_eleve (etablissement_id, projet_id, eleve_id, du, au, cree_par) VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, projet_id, eleve_id, du) DO UPDATE SET au = EXCLUDED.au, modifie_le = now() RETURNING id",
        )
        .bind(etab)
        .bind(cmd.projet_id)
        .bind(cmd.eleve_id)
        .bind(cmd.du)
        .bind(fin)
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

    /// Saisit l'appréciation d'un élève dans un projet (CMP-145). Même garde que le rattachement.
    pub async fn competences_projet_apprecier_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: ApprecierProjet) -> Result<(), EntDbError> {
        let admin = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if !est_personnel(role) || (!admin && !self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, cmd.eleve_id).await?) {
            return Err(introuvable());
        }
        let texte = cmd.appreciation.trim();
        if texte.chars().count() > 1000 {
            return Err(refus(RefusMetier::Invalide, "appréciation de plus de 1000 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE cmp_projet_eleve SET appreciation = NULLIF($4, ''), appreciation_par = $5, appreciation_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id IN (SELECT eva_fiches_de_l_eleve($1, $3))",
        )
        .bind(etab)
        .bind(cmd.rattachement_id)
        .bind(cmd.eleve_id)
        .bind(texte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Projets d'un élève (rattachements en cours ou passés), pour le bilan périodique.
    pub async fn competences_projets_eleve_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<ProjetEleveVue>, EntDbError> {
        // Même garde que le rattachement : direction/administrateur, ou `competences.evaluer` sur l'élève. Plus stricte que
        // la lecture des positionnements (C2), qui admet aussi le coordonnateur du dispositif de l'élève.
        let admin = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if !est_personnel(role) || (!admin && !self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, eleve).await?) {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Un projet une seule fois : le rattachement le plus récent porte l'appréciation.
        let ids: Vec<(Uuid, Uuid, Option<String>)> = sqlx::query_as(
            "SELECT p.id, e.id, e.appreciation FROM cmp_projet p
               JOIN LATERAL (SELECT id, appreciation FROM cmp_projet_eleve x
                    WHERE x.etablissement_id = p.etablissement_id AND x.projet_id = p.id AND x.eleve_id IN (SELECT eva_fiches_de_l_eleve($1, $2))
                    ORDER BY (x.appreciation IS NOT NULL) DESC, x.du DESC, x.id LIMIT 1) e ON TRUE
             WHERE p.etablissement_id = $1
             ORDER BY p.du, p.intitule, p.id",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, rattachement_id, appreciation) in ids {
            out.push(ProjetEleveVue { projet: projet_vue(&mut tx, etab, id).await?, rattachement_id, appreciation });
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

async fn bornes_annee(conn: &mut sqlx::PgConnection, etab: Uuid, annee: Uuid) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(annee)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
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
