//! Socle 35 inclusion, lot IN11a : pilotage en lecture — tableau de bord du cycle, tableau de rentrée, statistiques
//! anonymes, relevé de conformité d'un élève (`35_INCLUSION.md` §9.12 ; INC-260, 261, 262, 263). **Sans migration** : tout
//! se calcule sur les tables de IN2 à IN5.
//!
//! - **Tableau du cycle** (INC-260, 261) : dossiers par piste et étape, échéances à venir ou dépassées, versions à signer,
//!   mesures non lues, besoins et signalements en attente, réunions à clore, accompagnements sans plage. Seule la liste des
//!   échéances est nominative (et tracée) ; le reste est compté.
//! - **Statistiques anonymes** (INC-262) : direction seulement, **aucun nom**, toute cellule de moins de 5 élèves est
//!   **masquée** (`nombre` absent), aucun total n'est servi, et une cellule dont la différence avec sa voisine tomberait sous 5 est masquée aussi.
//!   Le tableau du cycle, nominatif et réservé aux gestionnaires, reste exact : le contrat d'anonymat vaut pour les statistiques seules.
//! - **Relevé de conformité** (INC-263) : pour un élève, étapes, signatures par partie, lectures, réunions tenues,
//!   accompagnements : **sans aucun contenu** (ni texte, ni mesure détaillée, ni décision).

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::inclusion_in1::{inc_tracer, inc_tracer_lecture};
use crate::ref_commun::db;
use crate::sante_s1::introuvable;
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Seuil de masquage des statistiques : une cellule de moins de 5 est servie sans nombre.
pub const SEUIL_MASQUAGE: i64 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct CompteEtape {
    pub piste: String,
    pub etape: String,
    pub nombre: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EcheanceVue {
    pub dossier_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub piste: String,
    pub etape: String,
    pub echeance: NaiveDate,
    pub en_retard: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct TableauCycle {
    pub dossiers: Vec<CompteEtape>,
    pub echeances: Vec<EcheanceVue>,
    /// Horizon des échéances listées : le « rappel avant échéance » de l'établissement.
    pub horizon_jours: i32,
    /// Vrai quand la liste est coupée à 200 : les échéances les plus lointaines manquent.
    pub echeances_tronquees: bool,
    pub versions_a_signer: i64,
    pub mesures_non_lues: i64,
    pub mesures_a_relancer: i64,
    pub besoins_en_attente: i64,
    pub signalements_ouverts: i64,
    pub reunions_a_clore: i64,
    pub reunions_a_venir_30j: i64,
    pub accompagnements_en_cours: i64,
    pub accompagnements_sans_plage: i64,
    pub minutes_notifiees: i64,
    pub minutes_planifiees: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct CelluleStat {
    pub rubrique: String,
    pub cle: String,
    /// Absent quand la cellule compte moins de 5 élèves.
    pub nombre: Option<i64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConformiteDossier {
    pub dossier_id: Uuid,
    pub piste: String,
    pub etape: String,
    pub echeance: Option<NaiveDate>,
    pub numero_version: Option<i32>,
    pub en_vigueur: bool,
    pub en_vigueur_du: Option<NaiveDate>,
    /// Numéro d'une révision en cours (non abandonnée) à côté de la version en vigueur.
    pub revision_en_cours: Option<i32>,
    /// Une entrée par signature de la version retenue (en vigueur sinon la dernière) : `titulaire` apparaît autant de fois
    /// qu'il y a de titulaires signataires ; aucune identité.
    pub signatures: Vec<String>,
    pub lectures: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConformiteEleve {
    pub eleve_id: Uuid,
    pub dossiers: Vec<ConformiteDossier>,
    pub reunions_tenues: i64,
    pub derniere_reunion: Option<NaiveDate>,
    pub accompagnements_en_cours: i64,
    pub signalements_ouverts: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FiltreConformite {
    pub eleve: Uuid,
}

fn masque(n: i64) -> Option<i64> {
    if n >= SEUIL_MASQUAGE {
        Some(n)
    } else {
        None
    }
}

impl PgEnt {
    /// Tableau du cycle et de rentrée (INC-260, 261), pour le référent et la direction.
    pub async fn inclusion_tableau_cycle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<TableauCycle, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let dossiers: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT piste, etape, count(*) FROM ent_inc_dossier WHERE etablissement_id = $1 AND etape <> 'clos'
              GROUP BY piste, etape ORDER BY piste, etape")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let horizon = crate::inclusion_in1::rappel_jours(&mut tx, etab).await?;
        let mut echeances: Vec<(Uuid, Uuid, String, String, String, String, NaiveDate)> = sqlx::query_as(
            "SELECT d.id, d.eleve_id, e.nom, e.prenom, d.piste, d.etape, d.echeance
               FROM ent_inc_dossier d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
              WHERE d.etablissement_id = $1 AND d.etape <> 'clos' AND d.echeance IS NOT NULL AND d.echeance <= $2::date + $3::int
              ORDER BY d.echeance, e.nom, e.prenom LIMIT 201")
            .bind(etab).bind(jour).bind(horizon).fetch_all(&mut *tx).await.map_err(db)?;
        let echeances_tronquees = echeances.len() > 200;
        echeances.truncate(200);
        let c: (i64, i64, i64, i64, i64, i64, i64, i64, i64, i64, i64) = sqlx::query_as(
            "SELECT
               (SELECT count(*) FROM ent_inc_version v WHERE v.etablissement_id = $1 AND v.soumise_le IS NOT NULL
                   AND v.en_vigueur_du IS NULL AND v.abandonnee_le IS NULL),
               (SELECT count(*) FROM ent_inc_version v WHERE v.etablissement_id = $1 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL
                   AND NOT EXISTS (SELECT 1 FROM ent_inc_lecture_mesures l WHERE l.etablissement_id = v.etablissement_id AND l.version_id = v.id)),
               (SELECT count(*) FROM ent_inc_version v WHERE v.etablissement_id = $1 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL
                   AND ($2::date - v.en_vigueur_du) >= $3
                   AND NOT EXISTS (SELECT 1 FROM ent_inc_lecture_mesures l WHERE l.etablissement_id = v.etablissement_id AND l.version_id = v.id)),
               (SELECT count(*) FROM ent_inc_besoin_signale b WHERE b.etablissement_id = $1 AND b.traite_le IS NULL),
               (SELECT count(*) FROM ent_inc_signalement s WHERE s.etablissement_id = $1 AND s.traite_le IS NULL),
               (SELECT count(*) FROM ent_inc_reunion r WHERE r.etablissement_id = $1 AND r.statut = 'planifiee' AND r.jour < $2::date),
               (SELECT count(*) FROM ent_inc_reunion r WHERE r.etablissement_id = $1 AND r.statut = 'planifiee' AND r.jour >= $2::date
                   AND r.jour <= $2::date + 30),
               (SELECT count(*) FROM ent_inc_accompagnement a WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.fin_prevue IS NULL),
               (SELECT count(*) FROM ent_inc_accompagnement a WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.fin_prevue IS NULL
                   AND NOT EXISTS (SELECT 1 FROM ent_inc_plage p WHERE p.etablissement_id = a.etablissement_id AND p.accompagnement_id = a.id AND p.retire_le IS NULL)),
               (SELECT coalesce(sum(a.minutes_notifiees), 0)::bigint FROM ent_inc_accompagnement a WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.fin_prevue IS NULL),
               (SELECT coalesce(sum((extract(epoch FROM (p.fin - p.debut)) / 60)::bigint), 0)::bigint
                  FROM ent_inc_plage p JOIN ent_inc_accompagnement a ON a.etablissement_id = p.etablissement_id AND a.id = p.accompagnement_id
                 WHERE p.etablissement_id = $1 AND p.retire_le IS NULL AND a.au IS NULL AND a.fin_prevue IS NULL)")
            .bind(etab).bind(jour).bind(crate::inclusion_in3b::RELANCE_JOURS as i32).fetch_one(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = echeances.iter().map(|x| x.1).collect();
        Self::in2_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(TableauCycle {
            dossiers: dossiers
                .into_iter()
                .map(|(piste, etape, nombre)| CompteEtape {
                    piste,
                    etape,
                    nombre,
                })
                .collect(),
            echeances_tronquees,
            horizon_jours: horizon,
            echeances: echeances
                .into_iter()
                .map(
                    |(dossier_id, eleve_id, nom, prenom, piste, etape, echeance)| EcheanceVue {
                        dossier_id,
                        eleve_id,
                        nom,
                        prenom,
                        piste,
                        etape,
                        echeance,
                        en_retard: echeance < jour,
                    },
                )
                .collect(),
            versions_a_signer: c.0,
            mesures_non_lues: c.1,
            mesures_a_relancer: c.2,
            besoins_en_attente: c.3,
            signalements_ouverts: c.4,
            reunions_a_clore: c.5,
            reunions_a_venir_30j: c.6,
            accompagnements_en_cours: c.7,
            accompagnements_sans_plage: c.8,
            minutes_notifiees: c.9,
            minutes_planifiees: c.10,
        })
    }

    /// Statistiques anonymes (INC-262) : la direction seulement ; aucun nom, cellules de moins de 5 masquées, aucun total.
    pub async fn inclusion_statistiques_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CelluleStat>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_direction(&mut tx, etab, acteur, role).await?;
        let mut v = Vec::new();
        let ouverts: Vec<(String, i64)> = sqlx::query_as(
            "SELECT piste, count(DISTINCT eleve_id) FROM ent_inc_dossier WHERE etablissement_id = $1 AND etape <> 'clos' GROUP BY piste ORDER BY piste")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (cle, n) in ouverts {
            v.push(CelluleStat {
                rubrique: "dossiers_ouverts".into(),
                cle,
                nombre: masque(n),
            });
        }
        let vigueur: Vec<(String, i64)> = sqlx::query_as(
            "SELECT d.piste, count(DISTINCT d.eleve_id) FROM ent_inc_version v
               JOIN ent_inc_dossier d ON d.etablissement_id = v.etablissement_id AND d.id = v.dossier_id
              WHERE v.etablissement_id = $1 AND v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL GROUP BY d.piste ORDER BY d.piste")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (cle, n) in vigueur {
            // Masquage complémentaire : si l'écart avec les dossiers ouverts de la piste est de 1 à 4, il se déduirait.
            let ouvert = v
                .iter()
                .find(|c| c.rubrique == "dossiers_ouverts" && c.cle == cle)
                .and_then(|c| c.nombre);
            let deductible = ouvert.is_some_and(|o| o - n > 0 && o - n < SEUIL_MASQUAGE);
            v.push(CelluleStat {
                rubrique: "en_vigueur".into(),
                cle,
                nombre: if deductible { None } else { masque(n) },
            });
        }
        let mesures: Vec<(String, i64)> = sqlx::query_as(
            "SELECT code, count(DISTINCT eleve_id) FROM ent_amenagement WHERE etablissement_id = $1 AND actif AND inc_version_id IS NOT NULL
              GROUP BY code ORDER BY code")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (cle, n) in mesures {
            v.push(CelluleStat {
                rubrique: "mesures_diffusees".into(),
                cle,
                nombre: masque(n),
            });
        }
        let acc: Vec<(String, i64)> = sqlx::query_as(
            "SELECT type, count(DISTINCT eleve_id) FROM ent_inc_accompagnement WHERE etablissement_id = $1 AND au IS NULL AND fin_prevue IS NULL GROUP BY type ORDER BY type")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        for (cle, n) in acc {
            v.push(CelluleStat {
                rubrique: "accompagnements".into(),
                cle,
                nombre: masque(n),
            });
        }
        inc_tracer(&mut tx, etab, acteur, role, None, "dossier", "lister").await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Relevé de conformité d'un élève (INC-263) : étapes, signatures, lectures, réunions, accompagnements ; sans contenu.
    pub async fn inclusion_conformite_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: FiltreConformite,
    ) -> Result<ConformiteEleve, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(f.eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        inc_tracer_lecture(&mut tx, etab, acteur, role, f.eleve, "dossier").await?;
        let lignes: Vec<(Uuid, String, String, Option<NaiveDate>, Option<Uuid>, Option<i32>, bool, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT d.id, d.piste, d.etape, d.echeance, lv.id, lv.numero, coalesce(lv.en_vigueur_du IS NOT NULL AND lv.en_vigueur_au IS NULL, false), lv.en_vigueur_du
               FROM ent_inc_dossier d
               LEFT JOIN LATERAL (SELECT v.id, v.numero, v.en_vigueur_du, v.en_vigueur_au FROM ent_inc_version v
                                   WHERE v.etablissement_id = d.etablissement_id AND v.dossier_id = d.id AND v.abandonnee_le IS NULL
                                   ORDER BY (v.en_vigueur_du IS NOT NULL AND v.en_vigueur_au IS NULL) DESC, v.numero DESC LIMIT 1) lv ON true
              WHERE d.etablissement_id = $1 AND d.eleve_id = $2 ORDER BY d.ouvert_le DESC LIMIT 50")
            .bind(etab).bind(f.eleve).fetch_all(&mut *tx).await.map_err(db)?;
        let mut dossiers = Vec::with_capacity(lignes.len());
        for (
            dossier_id,
            piste,
            etape,
            echeance,
            version,
            numero_version,
            en_vigueur,
            en_vigueur_du,
        ) in lignes
        {
            let revision_en_cours: Option<i32> = sqlx::query_scalar(
                "SELECT max(numero) FROM ent_inc_version WHERE etablissement_id = $1 AND dossier_id = $2 AND abandonnee_le IS NULL
                   AND en_vigueur_du IS NULL AND numero > coalesce($3, 0)")
                .bind(etab).bind(dossier_id).bind(numero_version).fetch_one(&mut *tx).await.map_err(db)?;
            let revision_en_cours = if en_vigueur { revision_en_cours } else { None };
            let (signatures, lectures) = match version {
                Some(vid) => {
                    let s: Vec<String> = sqlx::query_scalar(
                        "SELECT partie FROM ent_inc_signature WHERE etablissement_id = $1 AND version_id = $2 ORDER BY partie")
                        .bind(etab).bind(vid).fetch_all(&mut *tx).await.map_err(db)?;
                    let l: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_lecture_mesures WHERE etablissement_id = $1 AND version_id = $2")
                        .bind(etab).bind(vid).fetch_one(&mut *tx).await.map_err(db)?;
                    (s, l)
                }
                None => (Vec::new(), 0),
            };
            dossiers.push(ConformiteDossier {
                dossier_id,
                piste,
                etape,
                echeance,
                numero_version,
                en_vigueur,
                en_vigueur_du,
                revision_en_cours,
                signatures,
                lectures,
            });
        }
        let (reunions_tenues, derniere_reunion): (i64, Option<NaiveDate>) = sqlx::query_as(
            "SELECT count(*), max(jour) FROM ent_inc_reunion WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'tenue'")
            .bind(etab).bind(f.eleve).fetch_one(&mut *tx).await.map_err(db)?;
        let accompagnements_en_cours: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_accompagnement WHERE etablissement_id = $1 AND eleve_id = $2 AND au IS NULL AND fin_prevue IS NULL")
            .bind(etab).bind(f.eleve).fetch_one(&mut *tx).await.map_err(db)?;
        let signalements_ouverts: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_inc_signalement WHERE etablissement_id = $1 AND eleve_id = $2 AND traite_le IS NULL")
            .bind(etab).bind(f.eleve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ConformiteEleve {
            eleve_id: f.eleve,
            dossiers,
            reunions_tenues,
            derniere_reunion,
            accompagnements_en_cours,
            signalements_ouverts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_masquage_cache_toute_cellule_de_moins_de_cinq() {
        assert_eq!(
            [0, 1, 4, 5, 6].map(masque),
            [None, None, None, Some(5), Some(6)]
        );
    }
}
