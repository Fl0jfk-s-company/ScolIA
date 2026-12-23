//! Socle 22 (compétences), lot C3b : éléments du programme travaillés (`22_COMPETENCES.md` §17.3 CMP-143, CMP-144). Migration 2447.
//!
//! Pour (classe, enseignement, période), le professeur qui enseigne la classe indique ce qui a été travaillé (texte borné à 600
//! caractères). Un même auteur corrige son texte : nouvelle version, ancienne valeur conservée par déclencheur. Reprendre le texte
//! d'un autre de ses groupes du même niveau (CMP-144) se fait par une copie, puis un ajustement. Aucune donnée d'élève.
//! Un seul texte par classe, matière et période, partagé entre les professeurs de la matière (l'auteur est le dernier).
//! Droit : renseigner = enseigner cette matière à la classe (saisie effective) ; la direction et l'administrateur peuvent tout.
//! Lire = enseigner la classe. Une période fermée ne se modifie plus.

use chrono::{DateTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s2c::jour_etab;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Deserialize)]
pub struct RenseignerElements {
    pub classe_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ElementsTravaillesVue {
    pub id: Uuid,
    pub classe_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub texte: String,
    pub version: i32,
    pub auteur_user_id: Uuid,
    pub modifie_le: DateTime<Utc>,
}

impl PgEnt {
    async fn c3b_peut(&self, etab: Uuid, acteur: Uuid, role: &str, classe: Uuid) -> Result<bool, EntDbError> {
        match Role::parse(role) {
            Some(Role::Admin | Role::Direction) => Ok(true),
            Some(r) if r.is_staff() => self.eva_enseigne_classe(etab, acteur, classe).await,
            _ => Ok(false),
        }
    }

    /// Renseigne ou corrige les éléments travaillés (CMP-143).
    pub async fn competences_elements_travailles_renseigner_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: RenseignerElements) -> Result<ElementsTravaillesVue, EntDbError> {
        let direction = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if !direction && !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(introuvable());
        }
        let texte = cmd.texte.trim().to_string();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !direction && !c3b_enseigne_matiere(&mut tx, etab, acteur, cmd.classe_id, cmd.matiere_id).await? {
            return Err(introuvable());
        }
        if texte.is_empty() || texte.chars().count() > 600 {
            return Err(refus(RefusMetier::Invalide, "texte vide ou de plus de 600 caractères"));
        }
        let periode: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_note_periode WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.periode_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        periode.ok_or_else(introuvable)?;
        if matches!(crate::competences_c2::c_etat_periode_verrouille(&mut tx, etab, cmd.periode_id, cmd.classe_id).await?.as_deref(), Some("conseil_tenu" | "close")) {
            return Err(refus(RefusMetier::Conflit, "période close : les éléments travaillés ne se modifient plus"));
        }
        let classe: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_classe WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.classe_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        classe.ok_or_else(introuvable)?;
        let matiere: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_matiere WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.matiere_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        matiere.ok_or_else(introuvable)?;
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO cmp_elements_travailles (id, etablissement_id, classe_id, matiere_id, periode_id, texte, auteur_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, classe_id, matiere_id, periode_id)
             DO UPDATE SET texte = EXCLUDED.texte,
                           auteur_user_id = CASE WHEN cmp_elements_travailles.texte = EXCLUDED.texte THEN cmp_elements_travailles.auteur_user_id ELSE EXCLUDED.auteur_user_id END,
                           version = cmp_elements_travailles.version + CASE WHEN cmp_elements_travailles.texte = EXCLUDED.texte THEN 0 ELSE 1 END,
                           modifie_le = CASE WHEN cmp_elements_travailles.texte = EXCLUDED.texte THEN cmp_elements_travailles.modifie_le ELSE now() END
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(cmd.classe_id)
        .bind(cmd.matiere_id)
        .bind(cmd.periode_id)
        .bind(&texte)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let v = c3b_vue(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Éléments travaillés d'une classe pour une période.
    pub async fn competences_elements_travailles_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, classe: Uuid, periode: Uuid) -> Result<Vec<ElementsTravaillesVue>, EntDbError> {
        if !self.c3b_peut(etab, acteur, role, classe).await? {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_elements_travailles WHERE etablissement_id = $1 AND classe_id = $2 AND periode_id = $3 ORDER BY matiere_id, cree_le")
            .bind(etab)
            .bind(classe)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(c3b_vue(&mut tx, etab, id).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

/// L'acteur enseigne-t-il cette matière à la classe (ou à un de ses groupes), en saisie effective aujourd'hui ?
async fn c3b_enseigne_matiere(conn: &mut sqlx::PgConnection, etab: Uuid, acteur: Uuid, classe: Uuid, matiere: Uuid) -> Result<bool, EntDbError> {
    let jour = jour_etab(&mut *conn, etab).await?;
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_service_enseignement s
                          JOIN ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id
                          LEFT JOIN ent_groupe g ON g.id = s.groupe_id AND g.etablissement_id = s.etablissement_id
                         WHERE s.etablissement_id = $1 AND (s.classe_id = $3 OR g.classe_id = $3) AND s.matiere_id = $4
                           AND y.date_debut <= $5 AND y.date_fin >= $5
                           AND ent_prof_sur_cours($1, s.cours_id, $2, $5, true))",
    )
    .bind(etab)
    .bind(acteur)
    .bind(classe)
    .bind(matiere)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn c3b_vue(conn: &mut sqlx::PgConnection, etab: Uuid, id: Uuid) -> Result<ElementsTravaillesVue, EntDbError> {
    let r = sqlx::query("SELECT id, classe_id, matiere_id, periode_id, texte, version, auteur_user_id, modifie_le FROM cmp_elements_travailles WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_one(conn)
        .await
        .map_err(db)?;
    Ok(ElementsTravaillesVue {
        id: r.get("id"),
        classe_id: r.get("classe_id"),
        matiere_id: r.get("matiere_id"),
        periode_id: r.get("periode_id"),
        texte: r.get("texte"),
        version: r.get("version"),
        auteur_user_id: r.get("auteur_user_id"),
        modifie_le: r.get("modifie_le"),
    })
}
