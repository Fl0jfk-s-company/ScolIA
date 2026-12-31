//! Socle 51, PBA4 — R-PBA29 : une note de colle est une évaluation du socle 21, avec son historique. La coordination lie,
//! par colloscope et par matière, une évaluation notée sur 20 ; chaque saisie de colle y reporte la **moyenne** des notes
//! de colle en cours de l'élève pour la matière (toutes versions du colloscope de la même période). Le résultat garde
//! l'historique du socle 21 ; la note de colle garde le sien.

use chrono::NaiveDate;
use domain_eleve::evaluation_moteur::StatutCalcul;
use uuid::Uuid;

use crate::evaluations_v1::{Attendu, EcrireResultat, SourceResultat};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct EvaluationLiable {
    pub id: Uuid,
    pub titre: String,
    pub date_eval: NaiveDate,
}

#[derive(Debug, Clone)]
pub struct MatiereColles {
    pub matiere_id: Uuid,
    pub matiere_libelle: String,
    pub evaluation_id: Option<Uuid>,
    pub liables: Vec<EvaluationLiable>,
}

impl PgEnt {
    /// Les matières d'un colloscope, l'évaluation liée et celles qui peuvent l'être (notées sur 20, de la matière et de
    /// l'année du colloscope). Coordination seulement.
    pub async fn cpge_colle_evaluations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colloscope: Uuid,
    ) -> Result<Vec<MatiereColles>, EntDbError> {
        self.cpge_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let matieres: Vec<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT DISTINCT c.matiere_id, m.libelle, l.evaluation_id
               FROM ent_cpge_colle c
               JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id
               LEFT JOIN ent_cpge_colle_evaluation l ON l.etablissement_id = c.etablissement_id
                    AND l.colloscope_id = c.colloscope_id AND l.matiere_id = c.matiere_id
              WHERE c.etablissement_id = $1 AND c.colloscope_id = $2
              ORDER BY m.libelle",
        )
        .bind(etab)
        .bind(colloscope)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::with_capacity(matieres.len());
        for (matiere_id, matiere_libelle, evaluation_id) in matieres {
            let liables = sqlx::query_as::<_, EvaluationLiable>(
                "SELECT e.id, e.titre, e.date_eval FROM eva_evaluation e
                   JOIN ent_cours co ON co.etablissement_id = e.etablissement_id AND co.id = e.cours_id
                   JOIN ent_cpge_colloscope k ON k.etablissement_id = e.etablissement_id AND k.id = $3
                  WHERE e.etablissement_id = $1 AND co.matiere_id = $2 AND e.annee_id = k.annee_id
                    AND e.etat = 'ouverte' AND e.mode = 'note' AND e.bareme = 20
                  ORDER BY e.date_eval DESC, e.titre",
            )
            .bind(etab)
            .bind(matiere_id)
            .bind(colloscope)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            sortie.push(MatiereColles {
                matiere_id,
                matiere_libelle,
                evaluation_id,
                liables,
            });
        }
        Ok(sortie)
    }

    /// Lie (ou délie, avec `None`) l'évaluation qui reçoit les notes de colle d'une matière.
    pub async fn cpge_colle_evaluation_lier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colloscope: Uuid,
        matiere: Uuid,
        evaluation: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let liables = self
            .cpge_colle_evaluations(etab, acteur, role, colloscope)
            .await?;
        let cible = liables
            .iter()
            .find(|m| m.matiere_id == matiere)
            .ok_or_else(|| refus("cette matière n'a pas de colle dans ce colloscope"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        match evaluation {
            None => {
                sqlx::query(
                    "DELETE FROM ent_cpge_colle_evaluation
                      WHERE etablissement_id = $1 AND colloscope_id = $2 AND matiere_id = $3",
                )
                .bind(etab)
                .bind(colloscope)
                .bind(matiere)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            Some(e) => {
                if !cible.liables.iter().any(|l| l.id == e) {
                    return Err(refus("évaluation non liable : notée sur 20, de la matière et de l'année, ouverte"));
                }
                sqlx::query(
                    "INSERT INTO ent_cpge_colle_evaluation
                         (etablissement_id, colloscope_id, matiere_id, evaluation_id, lie_par_user_id)
                     VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (etablissement_id, colloscope_id, matiere_id) DO UPDATE SET
                         evaluation_id = EXCLUDED.evaluation_id, lie_par_user_id = EXCLUDED.lie_par_user_id",
                )
                .bind(etab)
                .bind(colloscope)
                .bind(matiere)
                .bind(e)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Reporte dans l'évaluation liée (s'il y en a une) la moyenne des notes de colle de l'élève. Appelé dans la
    /// transaction de la saisie, dont les droits (colleur de la colle ou coordination) ont déjà été contrôlés.
    pub(crate) async fn cpge_colle_reporter_evaluation_tx(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        jour: NaiveDate,
        colloscope: Uuid,
        matiere: Uuid,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        let evaluation: Option<Uuid> = sqlx::query_scalar(
            "SELECT evaluation_id FROM ent_cpge_colle_evaluation
              WHERE etablissement_id = $1 AND colloscope_id = $2 AND matiere_id = $3",
        )
        .bind(etab)
        .bind(colloscope)
        .bind(matiere)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?;
        let Some(evaluation_id) = evaluation else {
            return Ok(());
        };
        let moyenne: Option<i64> = sqlx::query_scalar(
            "SELECT round(avg(x.note) * 1000)::bigint FROM (
                SELECT DISTINCT ON (n.colle_id) n.note, n.absent
                  FROM ent_cpge_colle_note n
                  JOIN ent_cpge_colle c ON c.etablissement_id = n.etablissement_id AND c.id = n.colle_id
                  JOIN ent_cpge_colloscope k ON k.etablissement_id = c.etablissement_id AND k.id = c.colloscope_id
                  JOIN ent_cpge_colloscope k0 ON k0.etablissement_id = k.etablissement_id AND k0.id = $2
                 WHERE n.etablissement_id = $1 AND n.eleve_id = $4 AND c.matiere_id = $3
                   AND k.unite_id = k0.unite_id AND k.annee_id = k0.annee_id AND k.periode_du = k0.periode_du
                 ORDER BY n.colle_id, n.version DESC) x
              WHERE NOT x.absent",
        )
        .bind(etab)
        .bind(colloscope)
        .bind(matiere)
        .bind(eleve)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        let body = EcrireResultat {
            evaluation_id,
            eleve_id: eleve,
            statut: if moyenne.is_some() {
                StatutCalcul::Note
            } else {
                StatutCalcul::Absent
            },
            valeur_m: moyenne,
            motif: None,
            commentaire_eleve: None,
            source: SourceResultat::Saisie,
        };
        Self::ecrire_resultat_tx(tx, etab, acteur, true, jour, &body, Attendu::Aucun).await?;
        Ok(())
    }
}
