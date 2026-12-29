//! Plan de classe (N5) : un plan par cours. Le professeur qui écrit dans le cahier du cours le dispose ; la direction
//! le lit. Seuls les élèves du cours **au jour de l'établissement** sont placés et affichés : une place laissée par un
//! élève parti redevient libre.

use std::collections::HashSet;

use ent_auth::Action;
use ent_types::plan_classe::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::cahier_c2::{conflit, invalide};
use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Grille proposée tant que le professeur n'a rien enregistré : assez de rangs pour l'effectif, 6 places par rang.
const COLONNES_DEFAUT: i16 = 6;

async fn eleves_du_cours(
    tx: &mut PgConnection,
    etab: Uuid,
    classe_id: Option<Uuid>,
    groupe_id: Option<Uuid>,
    jour: chrono::NaiveDate,
) -> Result<Vec<ElevePlanDto>, EntDbError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND (e.date_sortie IS NULL OR e.date_sortie > $4)
            AND EXISTS (SELECT 1 FROM ent_affectation a
                         WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                           AND ((a.classe_id IS NOT NULL AND a.classe_id = $2) OR (a.groupe_id IS NOT NULL AND a.groupe_id = $3))
                           AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4))
          ORDER BY e.nom, e.prenom, e.id",
    )
    .bind(etab)
    .bind(classe_id)
    .bind(groupe_id)
    .bind(jour)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    Ok(rows
        .into_iter()
        .map(|(id, nom, prenom)| ElevePlanDto { id, nom, prenom })
        .collect())
}

impl PgEnt {
    /// Peut-on modifier le plan de ce cours (`Ok(true)`), seulement le lire (`Ok(false)`), ou rien ?
    async fn plan_classe_droit(&self, a: &Acteur<'_>, cours_id: Uuid) -> Result<bool, EntDbError> {
        match self.cdt_exiger_saisie(a, cours_id, None).await {
            Ok(()) => Ok(true),
            Err(EntDbError::Forbidden) if self.cdt_droit_etab(a, Action::CahierLire).await? => {
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    pub async fn plan_classe_lire(
        &self,
        a: &Acteur<'_>,
        cours_id: Uuid,
    ) -> Result<PlanClasseDto, EntDbError> {
        let cours = self.cdt_cours(a.etablissement_id, cours_id).await?;
        let modifiable = self.plan_classe_droit(a, cours_id).await?;
        let jour = self.jour_etab(a.etablissement_id).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let (libelle, cible): (String, String) = sqlx::query_as(
            "SELECT c.libelle, COALESCE(cl.code, g.code, '')
               FROM ent_cours c
               LEFT JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = c.etablissement_id AND g.id = c.groupe_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(a.etablissement_id)
        .bind(cours_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut eleves = eleves_du_cours(
            &mut tx,
            a.etablissement_id,
            cours.classe_id,
            cours.groupe_id,
            jour,
        )
        .await?;
        if !modifiable {
            // Lecture par la direction ou la vie scolaire : un élève protégé que cette personne ne voit pas n'y figure pas.
            let ids: Vec<Uuid> = eleves.iter().map(|e| e.id).collect();
            let caches = self
                .eleves_caches_au_tiers_conn(&mut tx, a.etablissement_id, a.user_id, a.role, &ids)
                .await?;
            eleves.retain(|e| !caches.contains(&e.id));
        }
        let plan: Option<(Uuid, i16, i16, i32)> = sqlx::query_as(
            "SELECT id, rangees, colonnes, version FROM ent_plan_classe WHERE etablissement_id = $1 AND cours_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(cours_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (rangees, colonnes, version, places) = match plan {
            Some((id, rangees, colonnes, version)) => {
                let presents: Vec<Uuid> = eleves.iter().map(|e| e.id).collect();
                let places: Vec<(i16, i16, Uuid)> = sqlx::query_as(
                    "SELECT rang, colonne, eleve_id FROM ent_plan_classe_place
                      WHERE etablissement_id = $1 AND plan_id = $2 AND eleve_id = ANY($3)
                      ORDER BY rang, colonne",
                )
                .bind(a.etablissement_id)
                .bind(id)
                .bind(&presents)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let places = places
                    .into_iter()
                    .map(|(rang, colonne, eleve_id)| PlacePlanDto {
                        rang,
                        colonne,
                        eleve_id,
                    })
                    .collect();
                (rangees, colonnes, version, places)
            }
            None => {
                let effectif = i16::try_from(eleves.len()).unwrap_or(i16::MAX);
                let rangees = (effectif.saturating_add(COLONNES_DEFAUT - 1) / COLONNES_DEFAUT)
                    .clamp(1, PLAN_DIMENSION_MAX);
                (rangees, COLONNES_DEFAUT, 0, Vec::new())
            }
        };
        Ok(PlanClasseDto {
            cours_id,
            libelle,
            cible,
            rangees,
            colonnes,
            version,
            places,
            eleves,
            modifiable,
        })
    }

    pub async fn plan_classe_enregistrer(
        &self,
        a: &Acteur<'_>,
        cours_id: Uuid,
        body: PlanClasseBody,
    ) -> Result<PlanClasseDto, EntDbError> {
        let cours = self.cdt_cours(a.etablissement_id, cours_id).await?;
        self.cdt_exiger_saisie(a, cours_id, None).await?;
        let dimensions = 1..=PLAN_DIMENSION_MAX;
        if !dimensions.contains(&body.rangees) || !dimensions.contains(&body.colonnes) {
            return Err(invalide("de 1 à 12 rangs et de 1 à 12 places par rang"));
        }
        let mut sieges = HashSet::new();
        let mut places_eleves = HashSet::new();
        for p in &body.places {
            if !(1..=body.rangees).contains(&p.rang) || !(1..=body.colonnes).contains(&p.colonne) {
                return Err(invalide("une place est en dehors de la grille"));
            }
            if !sieges.insert((p.rang, p.colonne)) {
                return Err(invalide("deux élèves sur la même place"));
            }
            if !places_eleves.insert(p.eleve_id) {
                return Err(invalide("un élève est placé deux fois"));
            }
        }
        let jour = self.jour_etab(a.etablissement_id).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        self.cdt_exiger_cours_ouvert_tx(&mut tx, a.etablissement_id, cours_id)
            .await?;
        let presents: HashSet<Uuid> = eleves_du_cours(
            &mut tx,
            a.etablissement_id,
            cours.classe_id,
            cours.groupe_id,
            jour,
        )
        .await?
        .into_iter()
        .map(|e| e.id)
        .collect();
        if !places_eleves.is_subset(&presents) {
            return Err(invalide(
                "un élève placé ne fait pas partie du cours à cette date",
            ));
        }
        let perime = "le plan a été modifié entre-temps : rechargez-le";
        let ecrit: Option<Uuid> = if body.version == 0 {
            sqlx::query_scalar(
                "INSERT INTO ent_plan_classe (id, etablissement_id, cours_id, rangees, colonnes, modifie_par_user_id)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (etablissement_id, cours_id) DO NOTHING RETURNING id",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(cours_id)
            .bind(body.rangees)
            .bind(body.colonnes)
            .bind(a.user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        } else {
            sqlx::query_scalar(
                "UPDATE ent_plan_classe
                    SET rangees = $3, colonnes = $4, modifie_par_user_id = $5, modifie_le = now(), version = version + 1
                  WHERE etablissement_id = $1 AND cours_id = $2 AND version = $6 RETURNING id",
            )
            .bind(a.etablissement_id)
            .bind(cours_id)
            .bind(body.rangees)
            .bind(body.colonnes)
            .bind(a.user_id)
            .bind(body.version)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        };
        let plan_id = ecrit.ok_or_else(|| conflit(perime))?;
        sqlx::query(
            "DELETE FROM ent_plan_classe_place WHERE etablissement_id = $1 AND plan_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(plan_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for p in &body.places {
            sqlx::query(
                "INSERT INTO ent_plan_classe_place (etablissement_id, plan_id, rang, colonne, eleve_id)
                 VALUES ($1, $2, $3, $4, $5)",
            )
            .bind(a.etablissement_id)
            .bind(plan_id)
            .bind(p.rang)
            .bind(p.colonne)
            .bind(p.eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.plan_classe_lire(a, cours_id).await
    }
}
