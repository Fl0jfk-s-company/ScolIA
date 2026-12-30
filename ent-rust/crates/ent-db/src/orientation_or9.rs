//! Socle 37 orientation, lot OR9 : devenir des anciens élèves (`37_ORIENTATION.md` §13 ; ORI-330 à 336, R-OR22, R-OR27, R-OR30). Migration 2752.
//!
//! - **Automatique** (ORI-330) : à partir des résultats d'affectation (inscription confirmée) et des admissions acceptées ; jamais par-dessus
//!   une situation déjà connue, et jamais sur une situation effacée.
//! - **Déclaré** : par l'ancien élève (compte élève) ou saisi par le secrétariat ; une déclaration de l'élève n'efface jamais une saisie du
//!   secrétariat (R-OR30). Situation **codée**, datée, avec sa source (ND-03 corrigé).
//! - **Consentements** (ORI-334) : recontact pour intervenir, questionnaire de devenir ; datés, révocables.
//! - **Effacement** (ORI-336) : par l'ancien élève, définitif.
//! - **Indicateurs** (ORI-335) : agrégés, effectifs inférieurs à 5 masqués (R-OR27), jamais par élève.
//!   Hors lot (D-069) : questionnaire par lien nominatif (socle 18 et 7, R-OR31), reprise des situations M17 de Next.js (lecture seule, ORI-362).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::orientation_or2::{annee_ou_courante, erreur_garde, texte_libre};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const DEVENIR_SITUATION: &str = "devenir.situation";
}

const SITUATIONS: [&str; 8] = [
    "etudes_superieures",
    "lycee",
    "apprentissage",
    "emploi",
    "service_civique",
    "recherche",
    "autre",
    "inconnue",
];
const NATURES_CONSENTEMENT: [&str; 2] = ["recontact_intervention", "questionnaire_devenir"];
const SEUIL_EFFECTIF: i64 = 5;

#[derive(Debug, Clone, Deserialize)]
pub struct DeclarationDevenir {
    /// Obligatoire pour le secrétariat ; ignoré (l'élève du compte) pour l'ancien élève.
    pub eleve_id: Option<Uuid>,
    pub situation: String,
    pub formation: Option<String>,
    pub uai: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DevenirVue {
    pub situation: String,
    pub formation: Option<String>,
    pub uai: Option<String>,
    pub source: String,
    pub le: NaiveDate,
    pub efface: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeductionDevenir {
    pub depuis_affectation: i64,
    pub depuis_admission: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConsentementVue {
    pub nature: String,
    pub donne_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AncienConsentant {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IndicateurDevenir {
    pub situation: String,
    /// `None` quand l'effectif est inférieur à 5 (masqué).
    pub effectif: Option<i64>,
}

impl PgEnt {
    /// Déclare un devenir : l'ancien élève (le sien, source `declaration`) ou le secrétariat (`secretariat`, `eleve_id` obligatoire).
    pub async fn orientation_devenir_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DeclarationDevenir,
    ) -> Result<(), EntDbError> {
        let formation = d
            .formation
            .as_deref()
            .map(str::trim)
            .filter(|f| !f.is_empty());
        let uai = d.uai.as_deref().map(str::trim).filter(|u| !u.is_empty());
        if !SITUATIONS.contains(&d.situation.as_str())
            || formation.is_some_and(|f| !texte_libre(f, 300))
            || uai.is_some_and(|u| {
                u.len() != 8
                    || !u
                        .chars()
                        .all(|c| c.is_ascii_digit() || c.is_ascii_uppercase())
            })
        {
            return Err(refus(RefusMetier::Invalide, "Situation codée ; formation de 300 caractères au plus ; UAI de 7 chiffres et une lettre."));
        }
        let eleve_role = Role::parse(role) == Some(Role::Eleve);
        if !eleve_role {
            self.ori_gestion(etab, acteur, role).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, source) = if eleve_role {
            let propre: Uuid = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2").bind(etab).bind(acteur)
                .fetch_optional(&mut *tx).await.map_err(db)?.ok_or(EntDbError::Forbidden)?;
            (propre, "declaration")
        } else {
            (d.eleve_id.ok_or_else(introuvable)?, "secretariat")
        };
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let actuel: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as("SELECT source, efface_le FROM ent_ori_devenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 FOR NO KEY UPDATE")
            .bind(etab).bind(eleve).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        if let Some((src, efface)) = &actuel {
            if efface.is_some() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette situation a été effacée à la demande de l'ancien élève.",
                ));
            }
            if src == "secretariat" && source == "declaration" {
                return Err(refus(RefusMetier::Conflit, "Une saisie du secrétariat n'est pas remplacée par une déclaration : demandez-lui de la corriger."));
            }
        }
        sqlx::query("INSERT INTO ent_ori_devenir (id, etablissement_id, eleve_id, annee_id, situation, formation, uai, source, le, saisi_par)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, ent_aujourdhui_etab($2), $9)
                     ON CONFLICT (etablissement_id, eleve_id, annee_id) DO UPDATE SET situation = EXCLUDED.situation, formation = EXCLUDED.formation, uai = EXCLUDED.uai,
                        source = EXCLUDED.source, le = EXCLUDED.le, saisi_par = EXCLUDED.saisi_par, modifie_le = now()")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(annee).bind(&d.situation).bind(formation).bind(uai).bind(source).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::DEVENIR_SITUATION, eleve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déduit les devenirs des affectations (inscription confirmée → lycée) et des admissions acceptées (→ études supérieures) pour l'année
    /// courante ; rejouable ; ne touche jamais une situation existante, effacée comprise.
    pub async fn orientation_devenir_deduire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<DeductionDevenir, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let aff = sqlx::query(
            "INSERT INTO ent_ori_devenir (id, etablissement_id, eleve_id, annee_id, situation, source, le, saisi_par)
             SELECT gen_random_uuid(), $1, x.eleve_id, $2, 'lycee', 'affectation', ent_aujourdhui_etab($1), $3 FROM (
                SELECT DISTINCT r.eleve_id FROM ent_ori_aff_resultat r JOIN ent_ori_aff_campagne c ON c.etablissement_id = r.etablissement_id AND c.id = r.campagne_id AND c.annee_id = $2
                 WHERE r.etablissement_id = $1 AND r.retire_le IS NULL AND r.issue = 'affecte' AND r.inscrit_le IS NOT NULL) x
             ON CONFLICT (etablissement_id, eleve_id, annee_id) DO NOTHING")
            .bind(etab).bind(annee).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        let adm = sqlx::query(
            "INSERT INTO ent_ori_devenir (id, etablissement_id, eleve_id, annee_id, situation, source, le, saisi_par)
             SELECT gen_random_uuid(), $1, a.eleve_id, $2, 'etudes_superieures', 'admission', ent_aujourdhui_etab($1), $3 FROM ent_ori_admission a
              WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND a.etat = 'accepte'
             ON CONFLICT (etablissement_id, eleve_id, annee_id) DO NOTHING")
            .bind(etab).bind(annee).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        tx.commit().await.map_err(db)?;
        Ok(DeductionDevenir {
            depuis_affectation: aff,
            depuis_admission: adm,
        })
    }

    /// Le devenir d'un élève pour l'année courante : lui-même, l'équipe habilitée ou la famille d'un mineur.
    pub async fn orientation_devenir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Option<DevenirVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, _) = self
            .psup_lecteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let r: Option<(String, Option<String>, Option<String>, String, NaiveDate, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT situation, formation, uai, source, le, efface_le FROM ent_ori_devenir WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3")
            .bind(etab).bind(cible).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.map(
            |(situation, formation, uai, source, le, efface)| DevenirVue {
                situation,
                formation,
                uai,
                source,
                le,
                efface: efface.is_some(),
            },
        ))
    }

    /// Efface sa situation (ORI-336) : l'ancien élève seul, définitivement.
    pub async fn orientation_devenir_effacer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = self.psup_lecteur(&mut tx, etab, acteur, role, None).await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let n = sqlx::query("UPDATE ent_ori_devenir SET situation = 'inconnue', formation = NULL, uai = NULL, efface_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND efface_le IS NULL")
            .bind(etab).bind(eleve).bind(annee).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Donne un consentement (ORI-334) : l'ancien élève seul ; sans effet s'il est déjà donné.
    pub async fn orientation_consentement_donner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: String,
    ) -> Result<(), EntDbError> {
        if !NATURES_CONSENTEMENT.contains(&nature.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Recontact pour intervenir ou questionnaire de devenir.",
            ));
        }
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = self.psup_lecteur(&mut tx, etab, acteur, role, None).await?;
        sqlx::query("INSERT INTO ent_ori_consentement_ancien (id, etablissement_id, eleve_id, nature) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(&nature).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn orientation_consentement_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: String,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = self.psup_lecteur(&mut tx, etab, acteur, role, None).await?;
        let n = sqlx::query("UPDATE ent_ori_consentement_ancien SET retire_le = now() WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = $3 AND retire_le IS NULL")
            .bind(etab).bind(eleve).bind(&nature).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les consentements actifs de l'ancien élève.
    pub async fn orientation_consentements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ConsentementVue>, EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, _) = self.psup_lecteur(&mut tx, etab, acteur, role, None).await?;
        let l: Vec<(String, DateTime<Utc>)> = sqlx::query_as("SELECT nature, donne_le FROM ent_ori_consentement_ancien WHERE etablissement_id = $1 AND eleve_id = $2 AND retire_le IS NULL ORDER BY nature")
            .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(nature, donne_le)| ConsentementVue { nature, donne_le })
            .collect())
    }

    /// Les anciens qui ont consenti à une nature donnée (ORI-332) : gestionnaires seulement ; rien pour qui n'a pas consenti ou a retiré.
    pub async fn orientation_anciens_consentants_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        nature: String,
    ) -> Result<Vec<AncienConsentant>, EntDbError> {
        if !NATURES_CONSENTEMENT.contains(&nature.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Recontact pour intervenir ou questionnaire de devenir.",
            ));
        }
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.nom, e.prenom FROM ent_ori_consentement_ancien c JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
              WHERE c.etablissement_id = $1 AND c.nature = $2 AND c.retire_le IS NULL ORDER BY e.nom, e.prenom, e.id LIMIT 1000")
            .bind(etab).bind(&nature).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(eleve_id, nom, prenom)| AncienConsentant {
                eleve_id,
                nom,
                prenom,
            })
            .collect())
    }

    /// Indicateurs de devenir de l'année courante (ORI-335) : agrégés par situation, effectifs inférieurs à 5 masqués (R-OR27) ; pas de total.
    pub async fn orientation_devenir_indicateurs_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IndicateurDevenir>, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(String, i64)> = sqlx::query_as("SELECT situation, count(*) FROM ent_ori_devenir WHERE etablissement_id = $1 AND annee_id = $2 AND efface_le IS NULL GROUP BY situation ORDER BY situation")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(situation, n)| IndicateurDevenir {
                situation,
                effectif: (n >= SEUIL_EFFECTIF).then_some(n),
            })
            .collect())
    }
}
