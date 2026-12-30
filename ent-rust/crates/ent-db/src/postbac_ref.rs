//! Socle 51 : listes de choix des écrans post-bac (année courante, groupes, matières, colleurs, étudiants d'une unité).
//! Lecture seule, réservée aux détenteurs d'un droit post-bac ; aucune donnée sensible (nom, prénom, identifiants).

use crate::internat_nuit::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use ent_auth::Action;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Choix {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Default)]
pub struct ReferencesPostbac {
    pub annee_courante_id: Option<Uuid>,
    pub annee_courante_libelle: Option<String>,
    pub groupes: Vec<Choix>,
    pub matieres: Vec<Choix>,
    pub agents: Vec<Choix>,
}

impl PgEnt {
    async fn postbac_lecteur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        for a in [
            Action::PostbacUnites,
            Action::PostbacCpge,
            Action::PostbacColles,
            Action::PostbacBts,
        ] {
            if self.a_action_etablissement(etab, acteur, role, a).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    /// Année courante, groupes de l'année, matières et agents (pour choisir un colleur).
    pub async fn postbac_references(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReferencesPostbac, EntDbError> {
        self.postbac_lecteur(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let groupes = match &annee {
            Some((a, _)) => sqlx::query_as::<_, Choix>(
                "SELECT id, libelle FROM ent_groupe WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY libelle LIMIT 500",
            )
            .bind(etab)
            .bind(a)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?,
            None => Vec::new(),
        };
        let matieres = sqlx::query_as::<_, Choix>("SELECT id, libelle FROM ent_matiere WHERE etablissement_id = $1 ORDER BY libelle LIMIT 500")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let agents = sqlx::query_as::<_, Choix>(
            "SELECT a.id, btrim(p.nom || ' ' || COALESCE(p.prenom, '')) AS libelle FROM ent_agent a \
             JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
             WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL ORDER BY 2 LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ReferencesPostbac {
            annee_courante_id: annee.as_ref().map(|a| a.0),
            annee_courante_libelle: annee.map(|a| a.1),
            groupes,
            matieres,
            agents,
        })
    }

    /// Élèves affectés à un groupe de l'unité un jour donné (nom et prénom seulement).
    pub async fn postbac_etudiants_unite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Choix>, EntDbError> {
        self.postbac_lecteur(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, Choix>(
            "SELECT DISTINCT e.id, btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS libelle FROM ent_affectation a \
             JOIN ent_postbac_sous_public sp ON sp.etablissement_id = a.etablissement_id AND sp.groupe_id = a.groupe_id \
             JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id \
             WHERE a.etablissement_id = $1 AND sp.unite_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) \
             ORDER BY 2 LIMIT 1000",
        )
        .bind(etab)
        .bind(unite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = v.iter().map(|c| c.id).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(v.into_iter().filter(|c| !caches.contains(&c.id)).collect())
    }
}

/// Pondération des heures assurées en section de technicien supérieur (1,25 = 125 centièmes). Décret n° 2014-940 du 20 août 2014, art. 7.
pub const PONDERATION_STS_CENTIEMES: i64 = 125;
pub const PONDERATION_STS_SOURCE: &str = "Décret n° 2014-940 du 20 août 2014, article 7";
