//! Socle 38, EXA-126 à 128 (§7.3) : cours touchés par une épreuve. Le 38 propose, la direction valide, le socle 10 écrit
//! les neutralisations (et annonce aux élèves et familles).
//!
//! - Un cours est **entier** quand tous ses élèves sont candidats : il est neutralisé à la validation.
//! - **Partiel** (une partie seulement compose) ou cours d'un **surveillant** : listé, jamais neutralisé d'office.

use chrono::{NaiveDate, NaiveTime};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::edt_modif::{ChangementSeance, CmdModifierSeance};
use crate::ref_commun::{db, Acteur};
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct SeanceTouchee {
    pub seance_id: Uuid,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub matiere: String,
    /// `entiere`, `partielle` ou `surveillant`.
    pub portee: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Neutralisation {
    pub neutralisees: usize,
    pub echecs: usize,
}

impl PgEnt {
    /// EXA-126 : les cours prévus qui se tiennent pendant l'épreuve et la concernent.
    pub async fn examens_seances_touchees_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<SeanceTouchee>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2 AND etat = 'prevue'")
            .bind(etab)
            .bind(epreuve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let lignes = sqlx::query(
            "WITH ep AS (
                SELECT (debut AT TIME ZONE fz.f)::date AS jour, (debut AT TIME ZONE fz.f)::time AS de,
                       ((debut + make_interval(mins => duree_minutes)) AT TIME ZONE fz.f)::time AS a
                  FROM ent_exa_epreuve e,
                       (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1),
                                        'Europe/Paris') AS f) fz
                 WHERE e.etablissement_id = $1 AND e.id = $2),
             cand AS (
                SELECT eleve_id FROM ent_exa_candidat
                 WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NULL AND statut = 'inscrit'),
             surv AS (
                SELECT v.user_id FROM ent_exa_salle s
                  JOIN ent_exa_surveillance v ON v.etablissement_id = s.etablissement_id AND v.salle_epreuve_id = s.id
                 WHERE s.etablissement_id = $1 AND s.epreuve_id = $2),
             seances AS (
                SELECT se.id, se.jour, se.heure_debut, se.heure_fin, se.classe, se.matiere_libelle, se.prof_user_id,
                       cr.groupe_id
                  FROM ent_edt_seance se
                  JOIN ep ON ep.jour = se.jour AND se.heure_debut < ep.a AND se.heure_fin > ep.de
                  JOIN ent_edt_creneau cr ON cr.etablissement_id = se.etablissement_id AND cr.id = se.creneau_id
                 WHERE se.etablissement_id = $1 AND se.statut = 'prevue'),
             membres AS (
                SELECT s.id, a.eleve_id FROM seances s
                  JOIN ent_affectation a ON a.etablissement_id = $1 AND a.groupe_id = s.groupe_id
                       AND a.date_debut <= s.jour AND (a.date_fin IS NULL OR a.date_fin >= s.jour)
                UNION
                SELECT s.id, a.eleve_id FROM seances s
                  JOIN ent_classe c ON c.etablissement_id = $1 AND c.code = s.classe
                  JOIN ent_affectation a ON a.etablissement_id = $1 AND a.classe_id = c.id
                       AND a.date_debut <= s.jour AND (a.date_fin IS NULL OR a.date_fin >= s.jour)
                 WHERE s.groupe_id IS NULL),
             bilan AS (
                SELECT m.id, count(*) AS total, count(*) FILTER (WHERE m.eleve_id IN (SELECT eleve_id FROM cand)) AS vises
                  FROM membres m GROUP BY m.id)
             SELECT s.id, s.jour, s.heure_debut, s.heure_fin, s.classe, s.matiere_libelle,
                    CASE WHEN b.vises > 0 AND b.vises = b.total THEN 'entiere'
                         WHEN b.vises > 0 THEN 'partielle' ELSE 'surveillant' END AS portee
               FROM seances s LEFT JOIN bilan b ON b.id = s.id
              WHERE COALESCE(b.vises, 0) > 0 OR s.prof_user_id IN (SELECT user_id FROM surv)
              ORDER BY s.heure_debut, s.classe",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        lignes
            .into_iter()
            .map(|l| {
                let portee: String = l.try_get("portee").map_err(db)?;
                Ok(SeanceTouchee {
                    seance_id: l.try_get("id").map_err(db)?,
                    jour: l.try_get("jour").map_err(db)?,
                    heure_debut: l.try_get("heure_debut").map_err(db)?,
                    heure_fin: l.try_get("heure_fin").map_err(db)?,
                    classe: l.try_get("classe").map_err(db)?,
                    matiere: l.try_get("matiere_libelle").map_err(db)?,
                    portee: match portee.as_str() {
                        "entiere" => "entiere",
                        "partielle" => "partielle",
                        _ => "surveillant",
                    },
                })
            })
            .collect()
    }

    /// EXA-127 : la direction neutralise les cours entiers (rejouable : un cours déjà neutralisé n'est plus proposé).
    pub async fn examens_seances_neutraliser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Neutralisation, EntDbError> {
        if role != "direction" {
            return Err(EntDbError::Forbidden);
        }
        let seances = self
            .examens_seances_touchees_for_actor(etab, acteur, role, epreuve)
            .await?;
        let a = Acteur {
            etablissement_id: etab,
            user_id: acteur,
            role,
        };
        let mut r = Neutralisation {
            neutralisees: 0,
            echecs: 0,
        };
        for s in seances.iter().filter(|s| s.portee == "entiere") {
            let cmd = CmdModifierSeance {
                seance_id: Some(s.seance_id),
                changement: ChangementSeance::Neutralisation,
                motif_public_code: "examen".into(),
                motif_public: None,
                motif_interne: None,
                origine: None,
                origine_ref: Some(epreuve),
                // Pas de clé : un cours neutralisé n'est plus proposé, et une neutralisation levée doit pouvoir être refaite.
                cle: None,
                forcer: None,
                apercu: false,
            };
            match self.edt_modifier_seance(&a, &cmd).await {
                Ok(m) if m.applique => r.neutralisees += 1,
                Ok(_) => r.echecs += 1,
                Err(e) => {
                    tracing::warn!(%etab, seance = %s.seance_id, erreur = %e, "neutralisation d'un cours");
                    r.echecs += 1;
                }
            }
        }
        Ok(r)
    }
}
