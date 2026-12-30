//! Socle 38, EXA-250 : à partir d'une épreuve interne, créer au 21 une évaluation commune et une évaluation par cours
//! concerné. Les notes, leur publication, les statistiques, l'harmonisation et les écarts restent ceux du socle 21.
//!
//! - Seuls les candidats inscrits sont visés ; l'évaluation d'un cours dont une partie des élèves seulement compose est
//!   restreinte à eux.
//! - Épreuve anonyme : seulement après la levée de l'anonymat (la saisie au 21 se fait par nom).
//! - Une seule fois par épreuve.

use std::collections::{BTreeMap, BTreeSet};

use chrono::NaiveDate;
use serde::Serialize;
use uuid::Uuid;

use crate::evaluations_v10::{creer_commune_tx, NouvelleCommune};
use crate::evaluations_v3::types_v3;
use crate::evaluations_v3_eval::publier_evt;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct EvaluationsEpreuve {
    pub commune_id: Uuid,
    pub evaluations: usize,
    /// Candidats sans cours de la matière à la date : à noter à part.
    pub sans_cours: usize,
}

impl PgEnt {
    /// `bareme_m` : barème en millièmes de point. Direction.
    pub async fn examens_epreuve_evaluations_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        bareme_m: i64,
    ) -> Result<EvaluationsEpreuve, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        self.eva_v10_exiger_direction(etab, acteur, role).await?;
        if bareme_m <= 0 || bareme_m > 1_000_000 || bareme_m % 10 != 0 {
            return Err(refus(
                RefusMetier::Invalide,
                "barème invalide (de 0,01 à 1000 points)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (libelle, matiere, jour, etat, anonymat): (
            String,
            Option<Uuid>,
            NaiveDate,
            String,
            bool,
        ) = sqlx::query_as(
            "SELECT libelle, matiere_id, ent_aujourdhui_etab($1, debut), etat, anonymat
               FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat == "annulee" {
            return Err(refus(RefusMetier::Invalide, "l'épreuve est annulée"));
        }
        let matiere = matiere.ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "l'épreuve n'a pas de matière : créez les évaluations à la main",
            )
        })?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve_commune WHERE etablissement_id = $1 AND epreuve_id = $2)",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "Les évaluations de cette épreuve existent déjà.",
            ));
        }
        if anonymat {
            let levee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_exa_anonymat_levee WHERE etablissement_id = $1 AND epreuve_id = $2)",
            )
            .bind(etab)
            .bind(epreuve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !levee {
                return Err(refus(
                    RefusMetier::Invalide,
                    "levez d'abord l'anonymat : la saisie des notes se fait par nom",
                ));
            }
        }
        let candidats: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_exa_candidat
              WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL AND statut = 'inscrit'",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if candidats.is_empty() {
            return Err(refus(RefusMetier::Invalide, "aucun candidat"));
        }
        // Public de chaque cours de la matière ce jour-là, et si la période de l'élève est encore ouverte. Le cours de la
        // classe passe avant celui d'un groupe quand un candidat suit les deux ; un cours repris non vérifié ne compte pas.
        let public: Vec<(Uuid, Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT c.id, c.annee_id, p.eleve_id, COALESCE(pe.etat = 'ouverte', false) FROM ent_cours c
              CROSS JOIN LATERAL ent_public_cours_jour(c.etablissement_id, $3, c.id) p
              LEFT JOIN LATERAL eva_periode_eleve_jour($1, p.eleve_id, $3) pe ON true
              WHERE c.etablissement_id = $1 AND c.matiere_id = $2 AND c.ouvert_le <= $3
                AND (c.ferme_le IS NULL OR c.ferme_le >= $3)
                AND NOT (c.source = 'reprise' AND c.a_verifier)
              ORDER BY (c.classe_id IS NULL), c.id",
        )
        .bind(etab)
        .bind(matiere)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let candidats: BTreeSet<Uuid> = candidats.into_iter().collect();
        let mut places = BTreeSet::new();
        let mut ouverts = BTreeSet::new();
        let mut par_cours: BTreeMap<Uuid, (Uuid, usize, Vec<Uuid>)> = BTreeMap::new();
        for (cours, annee, eleve, ouverte) in public {
            let e = par_cours.entry(cours).or_insert((annee, 0, Vec::new()));
            e.1 += 1;
            if candidats.contains(&eleve) && places.insert(eleve) {
                e.2.push(eleve);
                if ouverte {
                    ouverts.insert(cours);
                }
            }
        }
        par_cours.retain(|_, v| !v.2.is_empty());
        let annee = par_cours.values().next().map(|v| v.0).ok_or_else(|| {
            refus(
                RefusMetier::Invalide,
                "aucun candidat n'a de cours de cette matière à la date de l'épreuve",
            )
        })?;
        // Même règle que la création à la main (CE-47) : pas d'évaluation dans une période arrêtée pour tous.
        if par_cours.keys().any(|c| !ouverts.contains(c)) {
            return Err(refus(
                RefusMetier::Invalide,
                "la période est arrêtée pour les candidats d'un des cours à la date de l'épreuve",
            ));
        }
        let titre: String = libelle
            .chars()
            .take(160)
            .collect::<String>()
            .replace('\n', " ");
        let mut ids = Vec::new();
        for (cours, (annee_cours, effectif, eleves)) in &par_cours {
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO eva_evaluation (id, etablissement_id, annee_id, cours_id, date_eval, titre, mode, bareme,
                                             coef, etat, publication, cree_par)
                 VALUES ($1, $2, $3, $4, $5, $6, 'note', $7::bigint / 1000.0, 1, 'ouverte', 'explicite', $8)",
            )
            .bind(id)
            .bind(etab)
            .bind(annee_cours)
            .bind(cours)
            .bind(jour)
            .bind(&titre)
            .bind(bareme_m)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(crate::evaluations_v3_eval::map_garde)?;
            if eleves.len() < *effectif {
                for e in eleves {
                    sqlx::query(
                        "INSERT INTO eva_evaluation_restriction (evaluation_id, eleve_id, etablissement_id, motif_code)
                         VALUES ($1, $2, $3, 'autre')",
                    )
                    .bind(id)
                    .bind(e)
                    .bind(etab)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                }
            }
            publier_evt(&mut tx, etab, types_v3::EVALUATION_CREEE, id, acteur).await?;
            ids.push(id);
        }
        let commune = creer_commune_tx(
            &mut tx,
            etab,
            acteur,
            &NouvelleCommune {
                annee,
                libelle: &titre,
                date_eval: jour,
                bareme_m,
                examen_blanc: false,
            },
            &ids,
        )
        .await?;
        sqlx::query(
            "INSERT INTO ent_exa_epreuve_commune (id, etablissement_id, epreuve_id, commune_id, cree_par)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(epreuve)
        .bind(commune.id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(EvaluationsEpreuve {
            commune_id: commune.id,
            evaluations: ids.len(),
            sans_cours: candidats.len() - places.len(),
        })
    }
}
