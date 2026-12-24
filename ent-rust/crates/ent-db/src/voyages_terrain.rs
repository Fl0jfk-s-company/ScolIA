//! Socle 42, lot V5a (migration 736) : pendant la sortie — points de situation, retard de retour, incidents — et réunion des
//! parents (conception §15, VOY-126, VOY-169, VOY-185 à VOY-187, VOY-208, VOY-209, R-SV3, R-SV31).
//!
//! - **Événement de terrain** (sortie `en_cours`, porteur / encadrant / `voyages.valider`) : point de situation, retard de retour
//!   (nouvelle heure postérieure à la fin prévue), incident de transport, incident grave. Fait daté en **ajout seul**.
//! - **R-SV3** : rien ne part vers les familles. `avis_propose` signale seulement qu'un avis est proposé à la direction ; un incident
//!   grave ne propose **jamais** d'avis (aucun avis aux familles sans décision de la direction).
//! - **Alerte « non remis »** (VOY-208/209) : sortie en cours, heure de retour (la plus tardive entre la fin prévue et les retards
//!   déclarés) + 30 minutes dépassée, et au moins un participant pas encore remis. Des **nombres** seulement, jamais un nom.
//! - **Réunion des parents** (VOY-126) : un rendez-vous par sortie (date, lieu), modifiable, avant le départ ; au journal.
//! - Les traces portent des nombres et des identifiants, jamais le texte libre ni un nom.

use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Acces, Fait};

/// Délai de grâce après l'heure de retour avant l'alerte « non remis » (VOY-208).
const GRACE_ALERTE_MINUTES: i64 = 30;

#[derive(Debug, Clone, Deserialize)]
pub struct TerrainSaisie {
    /// `point_situation`, `retard_retour`, `incident_transport` ou `incident_grave`.
    #[serde(rename = "type")]
    pub type_: String,
    pub texte: String,
    /// Obligatoire (et seulement) pour `retard_retour` : la nouvelle heure de retour prévue.
    #[serde(default)]
    pub nouvelle_heure_retour: Option<DateTime<Utc>>,
    /// Proposer un avis aux familles à la direction (jamais pour un incident grave). Rien n'est envoyé (R-SV3).
    #[serde(default)]
    pub proposer_avis: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TerrainVue {
    pub id: Uuid,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub type_: String,
    pub texte: String,
    pub nouvelle_heure_retour: Option<DateTime<Utc>>,
    pub avis_propose: bool,
    pub fait_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlerteRemise {
    pub en_alerte: bool,
    /// Heure de retour retenue : la plus tardive entre la fin prévue et les retards déclarés.
    pub retour_prevu: DateTime<Utc>,
    /// Instant à partir duquel l'alerte se déclenche (retour prévu + 30 minutes).
    pub alerte_a_partir_de: DateTime<Utc>,
    /// Participants pas encore remis (partis ou rentrés) : à compter dans la liste des présents en cas d'alerte (VOY-209).
    pub restants: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReunionSaisie {
    pub planifiee_le: DateTime<Utc>,
    pub lieu: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ReunionVue {
    pub planifiee_le: DateTime<Utc>,
    pub lieu: String,
    pub modifie_le: DateTime<Utc>,
    pub version: i32,
}

fn peut_suivre(acces: &Acces) -> bool {
    acces.porteur || acces.encadrant || acces.a(Action::VoyagesValider)
}

impl PgEnt {
    /// VOY-169 / VOY-185 / VOY-186 / VOY-187 : déclarer un événement de terrain.
    pub async fn voyage_terrain_declarer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: TerrainSaisie,
    ) -> Result<TerrainVue, EntDbError> {
        let texte = saisie.texte.trim().to_string();
        let type_ok = matches!(
            saisie.type_.as_str(),
            "point_situation" | "retard_retour" | "incident_transport" | "incident_grave"
        );
        if !type_ok || texte.is_empty() || texte.chars().count() > 2000 {
            return Err(invalide());
        }
        // Le retard donne la nouvelle heure ; les autres types n'en portent pas. Un incident grave ne propose aucun avis.
        if (saisie.type_ == "retard_retour") != saisie.nouvelle_heure_retour.is_some()
            || (saisie.type_ == "incident_grave" && saisie.proposer_avis)
        {
            return Err(invalide());
        }
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_suivre(&acces) {
            return Err(interdit());
        }
        if s.etat != "en_cours" {
            return Err(conflit());
        }
        if let Some(h) = saisie.nouvelle_heure_retour {
            if h <= s.fin {
                return Err(invalide());
            }
        }
        let vue: TerrainVue = sqlx::query_as(
            "INSERT INTO ent_sortie_terrain
                 (id, etablissement_id, sortie_id, type, texte, nouvelle_heure_retour, avis_propose, fait_le, fait_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
             RETURNING id, type, texte, nouvelle_heure_retour, avis_propose, fait_le",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.type_)
        .bind(&texte)
        .bind(saisie.nouvelle_heure_retour)
        .bind(saisie.proposer_avis)
        .bind(maintenant)
        .bind(a.user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let action = format!("terrain_{}", saisie.type_);
        journaliser(&mut t, a, id, Fait { apres: Some(if saisie.proposer_avis { "avis proposé".into() } else { "sans avis".into() }), ..Fait::simple(&action) })
            .await?;
        t.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// Les événements de terrain d'une sortie, du plus ancien au plus récent.
    pub async fn voyage_terrain_lister(&self, a: &Acteur<'_>, id: Uuid) -> Result<Vec<TerrainVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_suivre(&acces) {
            return Err(interdit());
        }
        let l = sqlx::query_as(
            "SELECT id, type, texte, nouvelle_heure_retour, avis_propose, fait_le FROM ent_sortie_terrain
              WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY fait_le, id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// VOY-208 / VOY-209 : l'alerte « non remis à l'heure + 30 minutes », en nombres.
    pub async fn voyage_alerte_remise(&self, a: &Acteur<'_>, id: Uuid) -> Result<AlerteRemise, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_suivre(&acces) {
            return Err(interdit());
        }
        let retard: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT max(nouvelle_heure_retour) FROM ent_sortie_terrain WHERE etablissement_id = $1 AND sortie_id = $2 AND type = 'retard_retour'",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let restants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat IN ('parti', 'rentre')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let retour_prevu = retard.map_or(s.fin, |r| r.max(s.fin));
        let seuil = retour_prevu + Duration::minutes(GRACE_ALERTE_MINUTES);
        Ok(AlerteRemise {
            en_alerte: s.etat == "en_cours" && Utc::now() > seuil && restants > 0,
            retour_prevu,
            alerte_a_partir_de: seuil,
            restants,
        })
    }

    /// VOY-126 : planifier (ou déplacer) la réunion d'information des parents, avant le départ.
    pub async fn voyage_reunion_planifier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: ReunionSaisie,
    ) -> Result<ReunionVue, EntDbError> {
        let lieu = saisie.lieu.trim().to_string();
        if lieu.is_empty() || lieu.chars().count() > 300 {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.porteur || acces.a(Action::VoyagesValider)) {
            return Err(interdit());
        }
        if matches!(s.etat.as_str(), "en_cours" | "rentree" | "close" | "refusee" | "annulee") || saisie.planifiee_le >= s.debut {
            return Err(conflit());
        }
        let vue: ReunionVue = sqlx::query_as(
            "INSERT INTO ent_sortie_reunion (id, etablissement_id, sortie_id, planifiee_le, lieu, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, sortie_id) DO UPDATE
                SET planifiee_le = EXCLUDED.planifiee_le, lieu = EXCLUDED.lieu, modifie_le = now(),
                    modifie_par_user_id = EXCLUDED.modifie_par_user_id, version = ent_sortie_reunion.version + 1
             RETURNING planifiee_le, lieu, modifie_le, version",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.planifiee_le)
        .bind(&lieu)
        .bind(a.user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait { apres: Some(format!("v{}", vue.version)), ..Fait::simple("reunion_parents_planifiee") }).await?;
        t.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// La réunion des parents planifiée, s'il y en a une.
    pub async fn voyage_reunion(&self, a: &Acteur<'_>, id: Uuid) -> Result<Option<ReunionVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(peut_suivre(&acces) || acces.a(Action::VoyagesParticipants)) {
            return Err(interdit());
        }
        let r = sqlx::query_as(
            "SELECT planifiee_le, lieu, modifie_le, version FROM ent_sortie_reunion WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }
}
