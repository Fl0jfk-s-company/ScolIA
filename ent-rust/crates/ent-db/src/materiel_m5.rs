//! Socle 44, lot M5 : tableau de bord de la direction (parc, âge, pannes, retards) et matériel à récupérer au départ d'un élève.
//! Aucune migration : tout se calcule sur les tables de M1 à M4.
//!
//! - **Droits** : gérer (`agenda.lieux.gerer`), comme M1. Aucun nom d'élève dans le tableau de bord (conception §3, « Direction »).
//! - **Départ d'un élève** (§4.2) : le matériel encore prêté à un élève sorti ou archivé est **listé** ; rien n'est bloqué, rien n'est
//!   facturé ni notifié (R-M7, R-M8). Le gestionnaire enregistre le retour par le geste habituel.

use serde::Serialize;
use sqlx::FromRow;

use crate::materiel_m1::{PretVue, CATEGORIES};
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::tx;

/// Âge (en années entières) à partir duquel un bien est compté « ancien » dans le tableau de bord.
pub const AGE_ANCIEN_ANNEES: i32 = 8;

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ParcCategorie {
    pub categorie: String,
    pub total: i64,
    pub en_service: i64,
    pub en_reparation: i64,
    pub perdus: i64,
    pub reformes: i64,
    pub prets_ouverts: i64,
    /// Biens en service ou en réparation, acquis depuis `AGE_ANCIEN_ANNEES` ans ou plus.
    pub anciens: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableauVue {
    pub parc: Vec<ParcCategorie>,
    pub prets_en_retard: i64,
    pub interventions_ouvertes: i64,
    pub interventions_urgentes: i64,
    pub reservations_a_venir: i64,
    /// Prêts encore ouverts à un élève sorti ou archivé.
    pub restitutions_a_faire: i64,
    pub age_ancien_annees: i32,
}

const SELECT_PRET_RESTITUTION: &str = "SELECT p.id, p.bien_id, b.etiquette, b.libelle, p.eleve_id, p.user_id, p.classe_id, c.libelle AS classe_libelle,
    p.responsable_user_id, p.debut, p.retour_prevu, p.retour_le, p.etat_depart, p.etat_retour,
    (p.retour_le IS NULL AND p.retour_prevu < ent_aujourdhui_etab(p.etablissement_id)) AS en_retard
    FROM ent_materiel_pret p
    JOIN ent_materiel_bien b ON b.etablissement_id = p.etablissement_id AND b.id = p.bien_id
    JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
    LEFT JOIN ent_classe c ON c.id = p.classe_id AND c.etablissement_id = p.etablissement_id
    WHERE p.etablissement_id = $1 AND p.retour_le IS NULL AND e.statut IN ('sorti', 'archive')
    ORDER BY p.retour_prevu LIMIT 500";

impl PgEnt {
    /// Tableau de bord du parc (gestionnaire). Jamais de nom : des comptes seulement.
    pub async fn materiel_tableau(&self, a: &Acteur<'_>) -> Result<TableauVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let mut parc = sqlx::query_as::<_, ParcCategorie>(
            "SELECT b.categorie, count(*) AS total,
                count(*) FILTER (WHERE b.etat = 'en_service') AS en_service,
                count(*) FILTER (WHERE b.etat = 'en_reparation') AS en_reparation,
                count(*) FILTER (WHERE b.etat = 'perdu') AS perdus,
                count(*) FILTER (WHERE b.etat = 'reforme') AS reformes,
                count(*) FILTER (WHERE EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = b.etablissement_id AND p.bien_id = b.id AND p.retour_le IS NULL)) AS prets_ouverts,
                count(*) FILTER (WHERE b.etat IN ('en_service', 'en_reparation') AND b.acquis_le IS NOT NULL
                    AND b.acquis_le <= (ent_aujourdhui_etab($1) - make_interval(years => $2))) AS anciens
             FROM ent_materiel_bien b WHERE b.etablissement_id = $1 GROUP BY b.categorie",
        )
        .bind(a.etablissement_id)
        .bind(AGE_ANCIEN_ANNEES)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        // Ordre stable : celui du catalogue des catégories.
        parc.sort_by_key(|p| {
            CATEGORIES
                .iter()
                .position(|c| *c == p.categorie)
                .unwrap_or(usize::MAX)
        });
        let (retards, ouvertes, urgentes, reservations, restitutions): (i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
                (SELECT count(*) FROM ent_materiel_pret p WHERE p.etablissement_id = $1 AND p.retour_le IS NULL AND p.retour_prevu < ent_aujourdhui_etab($1)),
                (SELECT count(*) FROM ent_materiel_intervention i WHERE i.etablissement_id = $1 AND i.etat IN ('ouverte', 'en_cours')),
                (SELECT count(*) FROM ent_materiel_intervention i WHERE i.etablissement_id = $1 AND i.etat IN ('ouverte', 'en_cours') AND i.urgence = 'haute'),
                (SELECT count(*) FROM ent_materiel_reservation r WHERE r.etablissement_id = $1 AND r.statut = 'confirmee' AND r.fin > now()),
                (SELECT count(*) FROM ent_materiel_pret p JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.id = p.eleve_id
                  WHERE p.etablissement_id = $1 AND p.retour_le IS NULL AND e.statut IN ('sorti', 'archive'))",
        )
        .bind(a.etablissement_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(TableauVue {
            parc,
            prets_en_retard: retards,
            interventions_ouvertes: ouvertes,
            interventions_urgentes: urgentes,
            reservations_a_venir: reservations,
            restitutions_a_faire: restitutions,
            age_ancien_annees: AGE_ANCIEN_ANNEES,
        })
    }

    /// Matériel encore prêté à un élève sorti ou archivé (gestionnaire) : à récupérer, jamais bloquant.
    pub async fn materiel_restitutions(&self, a: &Acteur<'_>) -> Result<Vec<PretVue>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        crate::materiel_pilotage::materiel_pilotage_tracer(&mut t, a, "restitutions", None, None)
            .await?;
        let l = sqlx::query_as::<_, PretVue>(SELECT_PRET_RESTITUTION)
            .bind(a.etablissement_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }
}
