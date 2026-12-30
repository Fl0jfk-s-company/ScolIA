//! Socle 37 orientation, lot OR8 : admission Parcoursup, élèves sans solution, réorientation (`37_ORIENTATION.md` §10.5, §11.4, §12 ;
//! ORI-257 à 262, ORI-300 à 303, ORI-320 à 322, R-OR17, R-OR23, R-OR26). Migration 2750.
//!
//! - **Admission** : l'élève déclare son état (accepté, en attente, sans proposition, démission) et coche « vœux confirmés » ; facultatif
//!   (R-OR17) ; le professeur principal voit l'état de ses élèves, la direction les « sans proposition » ; la famille d'un mineur lit, jamais
//!   celle d'un majeur (R-OR23).
//! - **Sans solution** (R-OR26) : **calculé à la date de contrôle paramétrée** (aucun vœu Affelnet suivi d'une inscription effective, ou
//!   Parcoursup « sans proposition »), jamais rouvert une fois clos ; chaque suivi a un **responsable désigné par la direction**, des **actions
//!   datées en ajout seul** et se **clôt par une personne avec un motif codé**. Aucune décision automatique (RG-O18).
//! - **Réorientation** : demandée par l'élève, sa famille ou un personnel, instruite par l'équipe, **décidée par la direction** ; la procédure
//!   elle-même appartient au socle 23.
//!   Hors lot (D-069) : signalement décrochage 16 ans et plus (ORI-304), drapeau du suivi GPDS (ORI-305, socle 36), export DSDEN ou CIO
//!   (ORI-306), calcul du « sans proposition » à partir d'une date Parcoursup (déclaré par l'élève), entretien de réorientation lié (lot OR3).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::orientation_or2::{annee_ou_courante, texte_libre};
use crate::orientation_or7::Lecteur;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const ADMISSION_ETAT: &str = "admission.etat";
    pub const SANS_SOLUTION: &str = "orientation.sans_solution";
    pub const SUIVI_CLOS: &str = "orientation.suivi_clos";
    pub const REORIENTATION_DEMANDEE: &str = "orientation.reorientation_demandee";
    pub const REORIENTATION_DECIDEE: &str = "orientation.reorientation_decidee";
}

const ETATS_ADMISSION: [&str; 4] = ["accepte", "en_attente", "sans_proposition", "demission"];
const NATURES_ACTION: [&str; 5] = ["appel", "rendez_vous", "commission", "cio", "autre"];
const MOTIFS_CLOTURE: [&str; 6] = [
    "inscrit_lycee",
    "apprentissage",
    "emploi",
    "depart_hors_academie",
    "injoignable_signale",
    "autre_solution",
];

/// Élèves dont le professeur principal est l'acteur (affectation et mission du jour) : fragment commun aux listes limitées au PP.
pub(crate) const EST_PP_DE: &str = "EXISTS (
    SELECT 1 FROM ent_mission m
      JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
      JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
      JOIN ent_affectation a ON a.etablissement_id = m.etablissement_id AND a.classe_id = p.cible_id AND a.eleve_id = e.id
     WHERE m.etablissement_id = $1 AND m.agent_id = $2 AND m.annule_le IS NULL
       AND m.du <= ent_aujourdhui_etab($1) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1)) AND p.nature = 'classe'
       AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))";

#[derive(Debug, Clone, Serialize)]
pub struct AdmissionVue {
    pub etat: Option<String>,
    pub voeux_confirmes_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneAdmission {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub etat: Option<String>,
    pub voeux_confirmes_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CalculSansSolution {
    pub ouverts_affelnet: i64,
    pub ouverts_parcoursup: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub origine: String,
    pub etat: String,
    pub responsable_user_id: Option<Uuid>,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub clos_motif: Option<String>,
    pub clos_precision: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActionSuivi {
    pub nature: String,
    pub le: NaiveDate,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActionVue {
    pub id: Uuid,
    pub nature: String,
    pub le: NaiveDate,
    pub note: Option<String>,
    pub par: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClotureSuivi {
    pub motif: String,
    pub precision: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DemandeReorientation {
    pub eleve_id: Option<Uuid>,
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionReorientation {
    /// `procedure_ouverte`, `refusee` (motif obligatoire) ou `abandonnee`.
    pub issue: String,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReorientationVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demande_origine: String,
    pub motif: String,
    pub etat: String,
    /// Avis interne de l'équipe : jamais rendu à la famille ni à l'élève.
    pub avis_equipe: Option<String>,
    pub decision_motif: Option<String>,
    pub cree_le: DateTime<Utc>,
    /// Demandée par le lecteur : lui seul peut la retirer.
    pub la_mienne: bool,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "L'état actuel ne permet plus cette action.",
            );
        }
        if d.is_unique_violation() {
            return refus(RefusMetier::Conflit, "Déjà présent.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

impl PgEnt {
    /// L'élève du compte, ou refus : les déclarations d'admission sont celles de l'élève seul.
    async fn or8_eleve_seul(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Uuid, EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        Ok(self.psup_lecteur(conn, etab, acteur, role, None).await?.0)
    }

    // ── Admission (ORI-257, 258, 262) ──

    pub async fn orientation_admission_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        etat: String,
    ) -> Result<(), EntDbError> {
        if !ETATS_ADMISSION.contains(&etat.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Accepté, en attente, sans proposition ou démission.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = self.or8_eleve_seul(&mut tx, etab, acteur, role).await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        sqlx::query("INSERT INTO ent_ori_admission (etablissement_id, eleve_id, annee_id, etat, declare_par) VALUES ($1, $2, $3, $4, $5)
                     ON CONFLICT (etablissement_id, eleve_id, annee_id) DO UPDATE SET etat = EXCLUDED.etat, declare_par = EXCLUDED.declare_par, modifie_le = now()")
            .bind(etab).bind(eleve).bind(annee).bind(&etat).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::ADMISSION_ETAT, eleve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// « Vœux confirmés » (ORI-262) : l'élève coche qu'il a confirmé ses vœux dans Parcoursup (date du jour si omise).
    pub async fn orientation_admission_voeux_confirmes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        le: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = self.or8_eleve_seul(&mut tx, etab, acteur, role).await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        sqlx::query("INSERT INTO ent_ori_admission (etablissement_id, eleve_id, annee_id, voeux_confirmes_le, declare_par) VALUES ($1, $2, $3, COALESCE($4, ent_aujourdhui_etab($1)), $5)
                     ON CONFLICT (etablissement_id, eleve_id, annee_id) DO UPDATE SET voeux_confirmes_le = EXCLUDED.voeux_confirmes_le, modifie_le = now()")
            .bind(etab).bind(eleve).bind(annee).bind(le).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// L'admission d'un élève : lui-même, l'équipe habilitée, ou la famille d'un mineur.
    pub async fn orientation_admission_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Option<AdmissionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, _) = self
            .psup_lecteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let r: Option<(Option<String>, Option<NaiveDate>)> = sqlx::query_as("SELECT etat, voeux_confirmes_le FROM ent_ori_admission WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3")
            .bind(etab).bind(cible).bind(annee).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.map(|(etat, voeux_confirmes_le)| AdmissionVue {
            etat,
            voeux_confirmes_le,
        }))
    }

    /// Les admissions déclarées : toutes pour un gestionnaire (la direction voit les « sans proposition »), celles de ses classes pour un professeur principal.
    pub async fn orientation_admissions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneAdmission>, EntDbError> {
        let gestion = self.ori_gestion(etab, acteur, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let l: Vec<(Uuid, String, String, Option<String>, Option<NaiveDate>)> = sqlx::query_as(&format!(
            "SELECT e.id, e.nom, e.prenom, a.etat, a.voeux_confirmes_le FROM ent_ori_admission a JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
              WHERE a.etablissement_id = $1 AND a.annee_id = $3 AND ($4 OR {EST_PP_DE}) ORDER BY (a.etat = 'sans_proposition') DESC, e.nom, e.prenom, e.id LIMIT 1000"))
            .bind(etab).bind(acteur).bind(annee).bind(gestion).fetch_all(&mut *tx).await.map_err(db)?;
        if !gestion {
            let pp: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_mission m JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal' WHERE m.etablissement_id = $1 AND m.agent_id = $2 AND m.annule_le IS NULL)")
                .bind(etab).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            if !pp {
                return Err(EntDbError::Forbidden);
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, nom, prenom, etat, voeux_confirmes_le)| LigneAdmission {
                    eleve_id,
                    nom,
                    prenom,
                    etat,
                    voeux_confirmes_le,
                },
            )
            .collect())
    }

    // ── Élèves sans solution (ORI-300 à 303) ──

    /// Calcule les élèves sans solution à la **date de contrôle** paramétrée (R-OR26) et ouvre un suivi pour chacun ; rejouable ; un suivi
    /// déjà ouvert ou clos pour la même origine n'est jamais rouvert.
    pub async fn orientation_sans_solution_calculer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<CalculSansSolution, EntDbError> {
        self.ori_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let atteinte: bool = sqlx::query_scalar("SELECT COALESCE((SELECT date_controle_sans_solution <= ent_aujourdhui_etab($1) FROM ent_ori_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2), false)")
            .bind(etab).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
        if !atteinte {
            return Err(refus(RefusMetier::Conflit, "La date de contrôle des élèves sans solution n'est pas atteinte (ou non paramétrée)."));
        }
        let affelnet = sqlx::query(
            "INSERT INTO ent_ori_suivi (id, etablissement_id, eleve_id, annee_id, origine, ouvert_par)
             SELECT gen_random_uuid(), $1, x.eleve_id, $2, 'affelnet', $3 FROM (
                SELECT DISTINCT v.eleve_id FROM ent_ori_aff_voeu v JOIN ent_ori_aff_campagne c ON c.etablissement_id = v.etablissement_id AND c.id = v.campagne_id AND c.annee_id = $2
                 WHERE v.etablissement_id = $1 AND v.retire_le IS NULL
                   AND NOT EXISTS (SELECT 1 FROM ent_ori_aff_resultat r WHERE r.etablissement_id = v.etablissement_id AND r.campagne_id = v.campagne_id AND r.eleve_id = v.eleve_id
                                      AND r.retire_le IS NULL AND r.issue = 'affecte' AND r.inscrit_le IS NOT NULL)) x
              WHERE NOT EXISTS (SELECT 1 FROM ent_ori_suivi s WHERE s.etablissement_id = $1 AND s.eleve_id = x.eleve_id AND s.annee_id = $2 AND s.origine = 'affelnet')")
            .bind(etab).bind(annee).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        let parcoursup = sqlx::query(
            "INSERT INTO ent_ori_suivi (id, etablissement_id, eleve_id, annee_id, origine, ouvert_par)
             SELECT gen_random_uuid(), $1, a.eleve_id, $2, 'parcoursup', $3 FROM ent_ori_admission a
              WHERE a.etablissement_id = $1 AND a.annee_id = $2 AND a.etat = 'sans_proposition'
                AND NOT EXISTS (SELECT 1 FROM ent_ori_suivi s WHERE s.etablissement_id = $1 AND s.eleve_id = a.eleve_id AND s.annee_id = $2 AND s.origine = 'parcoursup')")
            .bind(etab).bind(annee).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected() as i64;
        if affelnet + parcoursup > 0 {
            ori_evenement(&mut tx, etab, types::SANS_SOLUTION, annee, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(CalculSansSolution {
            ouverts_affelnet: affelnet,
            ouverts_parcoursup: parcoursup,
        })
    }

    /// Les suivis : tous pour un gestionnaire ; seulement les siens pour un responsable désigné ; `etat` filtre (`ouvert` ou `clos`).
    pub async fn orientation_suivis_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        etat: Option<String>,
    ) -> Result<Vec<SuiviVue>, EntDbError> {
        if etat
            .as_deref()
            .is_some_and(|e| e != "ouvert" && e != "clos")
        {
            return Err(refus(RefusMetier::Invalide, "État : ouvert ou clos."));
        }
        let gestion = self.ori_gestion(etab, acteur, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !gestion {
            let responsable: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_suivi WHERE etablissement_id = $1 AND responsable_user_id = $2)").bind(etab).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            if !responsable {
                return Err(EntDbError::Forbidden);
            }
        }
        type L = (
            Uuid,
            Uuid,
            String,
            String,
            String,
            String,
            Option<Uuid>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<String>,
            Option<String>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, e.nom, e.prenom, s.origine, s.etat, s.responsable_user_id, s.ouvert_le, s.clos_le, s.clos_motif, s.clos_precision
               FROM ent_ori_suivi s JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND ($2 OR s.responsable_user_id = $3) AND ($4::text IS NULL OR s.etat = $4)
              ORDER BY (s.etat = 'ouvert') DESC, s.ouvert_le, s.id LIMIT 1000")
            .bind(etab).bind(gestion).bind(acteur).bind(etat).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    nom,
                    prenom,
                    origine,
                    etat,
                    responsable_user_id,
                    ouvert_le,
                    clos_le,
                    clos_motif,
                    clos_precision,
                )| SuiviVue {
                    id,
                    eleve_id,
                    nom,
                    prenom,
                    origine,
                    etat,
                    responsable_user_id,
                    ouvert_le,
                    clos_le,
                    clos_motif,
                    clos_precision,
                },
            )
            .collect())
    }

    /// Désigne le responsable du suivi (ORI-301) : la direction ; un personnel de l'établissement (PP, référent, CPE, psychologue…).
    pub async fn orientation_suivi_responsable_designer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi: Uuid,
        user: Uuid,
    ) -> Result<(), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))").bind(etab).bind(user).fetch_one(&mut *tx).await.map_err(db)?;
        if !membre {
            return Err(introuvable());
        }
        let n = sqlx::query("UPDATE ent_ori_suivi SET responsable_user_id = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert'").bind(etab).bind(suivi).bind(user).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Droit sur un suivi : un gestionnaire, ou son responsable désigné. Rend (état, élève).
    async fn suivi_autorise(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi: Uuid,
    ) -> Result<(String, Uuid), EntDbError> {
        let (etat, eleve, responsable): (String, Uuid, Option<Uuid>) = sqlx::query_as("SELECT etat, eleve_id, responsable_user_id FROM ent_ori_suivi WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(suivi).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
        if responsable != Some(acteur) && self.ori_gestion(etab, acteur, role).await.is_err() {
            return Err(EntDbError::Forbidden);
        }
        Ok((etat, eleve))
    }

    /// Enregistre une action de suivi (ORI-302) : appel, rendez-vous, commission, CIO ; datée, en ajout seul.
    pub async fn orientation_suivi_action_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi: Uuid,
        a: ActionSuivi,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES_ACTION.contains(&a.nature.as_str())
            || a.note.as_deref().is_some_and(|n| !texte_libre(n, 500))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Nature d'action inconnue ou note de 500 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, _) = self
            .suivi_autorise(&mut tx, etab, acteur, role, suivi)
            .await?;
        if etat != "ouvert" {
            return Err(refus(RefusMetier::Conflit, "Ce suivi est clos."));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_suivi_action (id, etablissement_id, suivi_id, nature, le, note, par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(suivi).bind(&a.nature).bind(a.le).bind(a.note.as_deref().map(str::trim)).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn orientation_suivi_actions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi: Uuid,
    ) -> Result<Vec<ActionVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.suivi_autorise(&mut tx, etab, acteur, role, suivi)
            .await?;
        let l: Vec<(Uuid, String, NaiveDate, Option<String>, Uuid)> = sqlx::query_as("SELECT id, nature, le, note, par FROM ent_ori_suivi_action WHERE etablissement_id = $1 AND suivi_id = $2 ORDER BY le, cree_le, id LIMIT 500")
            .bind(etab).bind(suivi).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, nature, le, note, par)| ActionVue {
                id,
                nature,
                le,
                note,
                par,
            })
            .collect())
    }

    /// Clôt le suivi (ORI-303) : le responsable ou un gestionnaire, avec un **motif codé** (R-OR26) ; « injoignable signalé » et « autre solution »
    /// demandent une précision.
    pub async fn orientation_suivi_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        suivi: Uuid,
        c: ClotureSuivi,
    ) -> Result<(), EntDbError> {
        let precision = c
            .precision
            .as_deref()
            .map(str::trim)
            .filter(|p| !p.is_empty());
        if !MOTIFS_CLOTURE.contains(&c.motif.as_str())
            || precision.is_some_and(|p| !texte_libre(p, 500))
            || (["injoignable_signale", "autre_solution"].contains(&c.motif.as_str())
                && precision.is_none())
        {
            return Err(refus(RefusMetier::Invalide, "Motif de clôture codé ; une précision est obligatoire pour « injoignable signalé » et « autre solution »."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, _) = self
            .suivi_autorise(&mut tx, etab, acteur, role, suivi)
            .await?;
        if etat != "ouvert" {
            return Err(refus(RefusMetier::Conflit, "Ce suivi est déjà clos."));
        }
        sqlx::query("UPDATE ent_ori_suivi SET etat = 'clos', clos_le = now(), clos_par = $3, clos_motif = $4, clos_precision = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(suivi).bind(acteur).bind(&c.motif).bind(precision).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::SUIVI_CLOS, suivi, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Réorientation (ORI-320 à 322) ──

    /// Demande une réorientation : l'élève (la sienne), sa famille (mineur) ou un personnel habilité (`eleve_id` obligatoire hors élève).
    pub async fn orientation_reorientation_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DemandeReorientation,
    ) -> Result<Uuid, EntDbError> {
        if !texte_libre(&d.motif, 500) {
            return Err(refus(
                RefusMetier::Invalide,
                "Le motif est obligatoire (500 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, lecteur) = self
            .psup_lecteur(&mut tx, etab, acteur, role, d.eleve_id)
            .await?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let en_cours: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_reorientation WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND etat IN ('demandee', 'instruite'))")
            .bind(etab).bind(eleve).bind(annee).fetch_one(&mut *tx).await.map_err(db)?;
        if en_cours {
            return Err(refus(
                RefusMetier::Conflit,
                "Une demande de réorientation est déjà en cours pour cet élève.",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_reorientation (id, etablissement_id, eleve_id, annee_id, demande_par, demande_origine, motif) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(eleve).bind(annee).bind(acteur).bind(if lecteur == Lecteur::Equipe { "personnel" } else { "famille" }).bind(d.motif.trim()).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::REORIENTATION_DEMANDEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Instruit la demande (ORI-321) : avis de l'équipe (professeur principal ou gestionnaire), interne.
    pub async fn orientation_reorientation_instruire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        avis: String,
    ) -> Result<(), EntDbError> {
        if !texte_libre(&avis, 1500) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'avis de l'équipe est obligatoire (1500 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, etat): (Uuid, String) = sqlx::query_as("SELECT eleve_id, etat FROM ent_ori_reorientation WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(id)
            .fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.psup_redacteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        if etat != "demandee" && etat != "instruite" {
            return Err(refus(RefusMetier::Conflit, "Cette demande est décidée."));
        }
        sqlx::query("UPDATE ent_ori_reorientation SET etat = 'instruite', avis_equipe = $3, instruit_par = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(avis.trim()).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Décision de la direction (ORI-322) : procédure ouverte (le socle 23 en décide), refus motivé ou abandon ; seule une demande instruite se décide.
    pub async fn orientation_reorientation_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DecisionReorientation,
    ) -> Result<(), EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let motif = d.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if !["procedure_ouverte", "refusee", "abandonnee"].contains(&d.issue.as_str())
            || motif.is_some_and(|m| !texte_libre(m, 500))
            || (d.issue == "refusee" && motif.is_none())
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Issue inconnue ; un refus est motivé (500 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar("SELECT etat FROM ent_ori_reorientation WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(id)
            .fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "instruite" && !(etat == "demandee" && d.issue == "abandonnee") {
            return Err(refus(
                RefusMetier::Conflit,
                "La demande doit être instruite par l'équipe avant la décision.",
            ));
        }
        sqlx::query("UPDATE ent_ori_reorientation SET etat = $3, decide_par = $4, decide_le = now(), decision_motif = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(&d.issue).bind(acteur).bind(motif).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::REORIENTATION_DECIDEE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La famille ou l'élève retire sa demande tant qu'elle n'est pas décidée.
    pub async fn orientation_reorientation_abandonner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (demandeur, etat): (Uuid, String) = sqlx::query_as("SELECT demande_par, etat FROM ent_ori_reorientation WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE").bind(etab).bind(id)
            .fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if demandeur != acteur {
            return Err(if self.ori_parametrage(etab, acteur, role).await.is_ok() {
                refus(
                    RefusMetier::Interdit,
                    "La direction décide : utilisez la décision.",
                )
            } else {
                EntDbError::Forbidden
            });
        }
        if etat != "demandee" && etat != "instruite" {
            return Err(refus(RefusMetier::Conflit, "Cette demande est décidée."));
        }
        sqlx::query("UPDATE ent_ori_reorientation SET etat = 'abandonnee', decide_par = $3, decide_le = now(), decision_motif = 'Retirée par le demandeur' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les demandes d'un élève : l'équipe voit tout ; l'élève et la famille d'un mineur ne voient ni l'avis de l'équipe ni son auteur.
    pub async fn orientation_reorientations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<ReorientationVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, lecteur) = self
            .psup_lecteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let l: Vec<(Uuid, Uuid, String, String, String, Option<String>, Option<String>, DateTime<Utc>, bool)> = sqlx::query_as(
            "SELECT id, eleve_id, demande_origine, motif, etat, avis_equipe, decision_motif, cree_le, demande_par = $3 FROM ent_ori_reorientation WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY cree_le DESC, id LIMIT 50")
            .bind(etab).bind(cible).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    demande_origine,
                    motif,
                    etat,
                    avis_equipe,
                    decision_motif,
                    cree_le,
                    la_mienne,
                )| ReorientationVue {
                    id,
                    eleve_id,
                    demande_origine,
                    motif,
                    etat,
                    avis_equipe: if lecteur == Lecteur::Equipe {
                        avis_equipe
                    } else {
                        None
                    },
                    decision_motif,
                    cree_le,
                    la_mienne,
                },
            )
            .collect())
    }
}
