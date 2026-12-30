//! Socle 30 (assistant IA), lot CH4b : marque « hors IA » d'un élève (migration 2605, R-CH31, AST-242).
//!
//! Une marque ouverte écarte l'élève de **toute** fiche de contexte envoyée à un modèle, pour tous les profils. Elle n'empêche aucune
//! lecture déterministe. Elle est posée puis levée, jamais effacée (une marque ouverte par élève, l'historique reste). Chaque pose ou
//! levée laisse une trace dans `ent_journal_modif` (domaine `ia`, identifiants seulement).
//!
//! Droit : tant que l'action dédiée du catalogue (`ia.exclusion.poser`) n'existe pas, poser ou lever demande `ia.parametrer`.

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::ia::{ExclusionIaDto, ExclusionsIaDto};
use std::collections::HashSet;
use uuid::Uuid;

/// Qui a demandé la marque (liste fermée de la migration).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemandePar {
    Responsable,
    EleveMajeur,
    Etablissement,
}

impl DemandePar {
    fn code(self) -> &'static str {
        match self {
            DemandePar::Responsable => "responsable",
            DemandePar::EleveMajeur => "eleve_majeur",
            DemandePar::Etablissement => "etablissement",
        }
    }
}

async fn journaliser(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    action: &str,
    libelle: &str,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at)
         VALUES ($1,$2,$3,'ia',$4,$5,'{}'::jsonb,false,$6, now())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(action)
    .bind(libelle)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Pose la marque « hors IA » d'un élève. Poser une marque déjà ouverte est sans effet (rend `false`).
    pub async fn ia_exclusion_poser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        demandee_par: DemandePar,
    ) -> Result<bool, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        // Fiche protégée cachée à ce tiers : même réponse qu'un élève absent.
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(refus("élève introuvable"));
        }
        let pose = sqlx::query(
            "INSERT INTO ent_ia_exclusion (etablissement_id, eleve_id, posee_par_user_id, demandee_par) VALUES ($1, $2, $3, $4) \
             ON CONFLICT (etablissement_id, eleve_id) WHERE levee_le IS NULL DO NOTHING",
        )
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .bind(demandee_par.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
            > 0;
        if pose {
            journaliser(
                &mut tx,
                etab,
                eleve,
                "ia.exclusion_posee",
                "Élève marqué « hors IA »",
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(pose)
    }

    /// Lève la marque ouverte d'un élève. Sans marque ouverte : sans effet (rend `false`).
    pub async fn ia_exclusion_lever(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<bool, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Un identifiant qui n'est pas un élève de l'établissement est refusé, pas accepté sans effet.
        let connu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !connu {
            return Err(refus("élève introuvable"));
        }
        let levee = sqlx::query(
            "UPDATE ent_ia_exclusion SET levee_le = now(), levee_par_user_id = $3 \
             WHERE etablissement_id = $1 AND eleve_id = $2 AND levee_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected()
            > 0;
        if levee {
            journaliser(
                &mut tx,
                etab,
                eleve,
                "ia.exclusion_levee",
                "Marque « hors IA » levée",
                acteur,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(levee)
    }

    /// Les élèves dont la marque est ouverte, par nom (`ia.parametrer`). Les fiches protégées cachées à ce tiers ne sont
    /// pas nommées : seul leur nombre est rendu, pour que la marque ne semble pas perdue.
    pub async fn ia_exclusions_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ExclusionsIaDto, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, String, String, Option<String>, String, DateTime<Utc>)> =
            sqlx::query_as(
                "SELECT e.id, e.prenom, e.nom, e.classe, x.demandee_par, x.posee_le
               FROM ent_ia_exclusion x
               JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
              WHERE x.etablissement_id = $1 AND x.levee_le IS NULL
              ORDER BY e.nom, e.prenom, e.id",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.0).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let proteges = lignes.iter().filter(|l| caches.contains(&l.0)).count();
        let eleves = lignes
            .into_iter()
            .filter(|l| !caches.contains(&l.0))
            .map(
                |(eleve_id, prenom, nom, classe, demandee_par, posee_le)| ExclusionIaDto {
                    eleve_id,
                    prenom,
                    nom,
                    classe,
                    demandee_par,
                    posee_le,
                },
            )
            .collect();
        Ok(ExclusionsIaDto {
            eleves,
            proteges: u32::try_from(proteges).unwrap_or(u32::MAX),
        })
    }

    /// Parmi ces élèves, ceux qui portent une marque ouverte. Lue par la construction du contexte, **avant** toute lecture destinée au
    /// modèle (R-CH31) : aucun contrôle de droit ici, ce n'est pas une donnée qu'on montre mais un filtre qu'on applique.
    pub async fn ia_exclus_parmi(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
    ) -> Result<HashSet<Uuid>, EntDbError> {
        if eleves.is_empty() {
            return Ok(HashSet::new());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_ia_exclusion WHERE etablissement_id = $1 AND levee_le IS NULL AND eleve_id = ANY($2)",
        )
        .bind(etab)
        .bind(eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ids.into_iter().collect())
    }

    /// Noms qui ne doivent jamais partir en clair vers un modèle (élèves, personnes du dossier, comptes de l'établissement) et, à part,
    /// ceux des élèves « hors IA ». Aucun contrôle de droit : ce n'est pas une donnée qu'on montre mais un filtre qu'on applique.
    pub async fn ia_noms_a_masquer(
        &self,
        etab: Uuid,
    ) -> Result<(Vec<ent_ia::Personne>, Vec<String>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Toutes les façons de nommer un élève (nom d'usage ou de naissance, chaque prénom) et les candidats à
        // l'inscription, qui n'ont pas encore de fiche.
        let lignes: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT DISTINCT 'eleve', btrim(pr || ' ' || n),
                    EXISTS (SELECT 1 FROM ent_ia_exclusion x WHERE x.etablissement_id = e.etablissement_id AND x.eleve_id = e.id AND x.levee_le IS NULL)
               FROM ent_eleve e
              CROSS JOIN LATERAL unnest(ARRAY[e.prenom] || COALESCE(e.prenoms, '{}')) AS pr
              CROSS JOIN LATERAL unnest(ARRAY[e.nom, e.nom_naissance]) AS n
              WHERE e.etablissement_id = $1 AND pr IS NOT NULL AND n IS NOT NULL
             UNION ALL
             SELECT 'eleve', btrim(pr || ' ' || n), false
               FROM ent_inscription_dossier d
              CROSS JOIN LATERAL unnest(ARRAY[d.eleve_prenom] || COALESCE(d.cand_prenoms, '{}')) AS pr
              CROSS JOIN LATERAL unnest(ARRAY[d.eleve_nom, d.cand_nom_usage]) AS n
              WHERE d.etablissement_id = $1 AND pr IS NOT NULL AND n IS NOT NULL
             UNION ALL
             SELECT 'responsable', btrim(COALESCE(r.prenom, '') || ' ' || r.nom), false
               FROM ent_inscription_responsable r WHERE r.etablissement_id = $1
             UNION ALL
             SELECT 'responsable', btrim(COALESCE(p.prenom, '') || ' ' || p.nom), false FROM ent_personne p WHERE p.etablissement_id = $1
             UNION ALL
             SELECT 'personnel', u.display_name, false FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND u.display_name IS NOT NULL AND m.role NOT IN ('parent', 'eleve')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let exclus = lignes.iter().filter(|l| l.2).map(|l| l.1.clone()).collect();
        let personnes = lignes
            .into_iter()
            .map(|(genre, nom, _)| ent_ia::Personne {
                categorie: match genre.as_str() {
                    "eleve" => ent_ia::Categorie::Eleve,
                    "responsable" => ent_ia::Categorie::Responsable,
                    _ => ent_ia::Categorie::Personnel,
                },
                nom,
            })
            .collect();
        Ok((personnes, exclus))
    }
}
