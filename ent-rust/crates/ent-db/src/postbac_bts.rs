//! Socle 51, lot PBA3-a : **BTS** — référentiel des épreuves, classes, habilitation de la formation au CCF, candidats, modes d'épreuve,
//! bénéfices de notes, pont vers le CCF d'EX11. Conception : `LOTS_POSTBAC_PBA3_CONCEPTION.md` ; migration 3023. Règles pures :
//! `domain_eleve::bts`.
//!
//! * Le mode d'une épreuve (CCF, ponctuel, bénéfice, dispense) se **déduit** (aperçu), puis un geste humain l'applique ; une décision
//!   motivée peut le corriger ; chaque version est gardée (ajout seul).
//! * La date de référence de la déduction est un **paramètre** (règle 33), jamais l'horloge de la machine.
//! * Aucune note de CCF n'est lue ici : le CCF reste celui d'EX11 (`examens_ex11.rs`), relié par `ent_bts_ccf_lien`.
//!
//! Droits : `postbac.bts` (coordination), `postbac.unites` (habilitations), `postbac.credits` (PBA3-b). Aucun rôle par défaut.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::bts as regles;
use domain_eleve::DomainError;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

mod suite;
pub use suite::*;
use suite::{bts_evt, bts_notifier};

/// Erreur d'écriture : les gardes de la base parlent français ; on traduit les plus courantes en refus lisibles.
pub(crate) fn erreur_bts(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        let m = d.message();
        match d.code().as_deref() {
            Some("23505") => return conflit("cet enregistrement existe déjà"),
            Some("23503") => return conflit("référence absente ou encore utilisée"),
            Some("23P01") => {
                return conflit("une habilitation couvre déjà cette période pour cette voie")
            }
            Some("23514") => {
                let t = if m.contains("crédits au lieu de 120") {
                    "les épreuves obligatoires doivent porter exactement 120 crédits"
                } else if m.contains("deux épreuves facultatives") {
                    "au plus deux épreuves facultatives"
                } else if m.contains("évaluation de CCF existe") {
                    "une évaluation de CCF existe déjà : le mode ne change plus"
                } else if m.contains("ent_bts_ccf_evaluation") {
                    "candidat en épreuve ponctuelle : pas d'évaluation de CCF"
                } else if m.contains("habilitation de la formation") {
                    "aucune habilitation vivante de la formation au CCF pour cette voie"
                } else if m.contains("prévue en CCF") {
                    "cette épreuve n'est pas prévue en CCF par le règlement particulier"
                } else if m.contains("bénéfice absent") {
                    "bénéfice absent, échu, renoncé ou d'un autre élève"
                } else if m.contains("définitive") {
                    "la renonciation est définitive"
                } else if m.contains("toutes les épreuves en ponctuel") {
                    "cette voie passe toutes les épreuves en ponctuel"
                } else if m.contains("n'est plus en brouillon")
                    || m.contains("figée")
                    || m.contains("une version remplacée")
                {
                    "ce référentiel est publié : il ne se modifie plus (créez une nouvelle version)"
                } else if m.contains("section de BTS ou une UFA") {
                    "l'unité doit être une section de BTS ou une UFA"
                } else {
                    "valeur refusée par les règles du BTS"
                };
                return refus(t);
            }
            _ => {}
        }
    }
    db(e)
}

// ───────────────────────────── Vues et commandes ─────────────────────────────

#[derive(Debug, Clone, Serialize)]
pub struct ReferentielVue {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub specialite_code: String,
    pub libelle: String,
    pub arrete_reference: String,
    pub premiere_session: i16,
    pub version: i32,
    pub etat: String,
    pub total_credits_obligatoires: i32,
    pub nb_epreuves: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EpreuveBtsVue {
    pub id: Uuid,
    pub code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    pub facultative: bool,
    pub forme_voies_ccf: String,
    pub nature: String,
    pub discipline: String,
    pub annee_formation: Option<i16>,
    pub ordre: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExigenceStageVue {
    pub id: Uuid,
    pub voie: String,
    pub annee_formation: Option<i16>,
    pub semaines_min: i16,
    pub semaines_max: Option<i16>,
    pub epreuve_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReferentielDetail {
    pub referentiel: ReferentielVue,
    pub epreuves: Vec<EpreuveBtsVue>,
    pub stages: Vec<ExigenceStageVue>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauReferentiel {
    pub unite_id: Uuid,
    pub specialite_code: String,
    pub libelle: String,
    pub arrete_reference: String,
    pub premiere_session: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleEpreuveBts {
    pub code: String,
    pub unite_code: String,
    pub libelle: String,
    pub coefficient_centiemes: i32,
    pub credits: i16,
    #[serde(default)]
    pub facultative: bool,
    pub forme_voies_ccf: String,
    pub nature: String,
    pub discipline: String,
    #[serde(default)]
    pub annee_formation: Option<i16>,
    #[serde(default)]
    pub ordre: i16,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleExigenceStage {
    pub voie: String,
    #[serde(default)]
    pub annee_formation: Option<i16>,
    pub semaines_min: i16,
    #[serde(default)]
    pub semaines_max: Option<i16>,
    #[serde(default)]
    pub epreuve_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PublicationVue {
    pub referentiel_id: Uuid,
    /// Moins de la moitié des épreuves obligatoires en CCF : avertissement (D643-19), jamais un refus.
    pub avertissement_moins_de_la_moitie_en_ccf: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClasseBtsVue {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub annee_id: Uuid,
    pub classe_id: Uuid,
    pub classe_libelle: String,
    pub annee_formation: i16,
    pub referentiel_id: Uuid,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleClasseBts {
    pub unite_id: Uuid,
    pub annee_id: Uuid,
    pub classe_id: Uuid,
    pub annee_formation: i16,
    pub referentiel_id: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct HabilitationVue {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub specialite_code: String,
    pub voie: String,
    pub fondement: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub arrete_objet_id: Option<Uuid>,
    pub retire_le: Option<NaiveDate>,
    pub retrait_motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleHabilitationBts {
    pub unite_id: Uuid,
    pub specialite_code: String,
    pub voie: String,
    pub fondement: String,
    pub du: NaiveDate,
    #[serde(default)]
    pub au: Option<NaiveDate>,
    #[serde(default)]
    pub arrete_objet_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CandidatBtsVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub referentiel_id: Uuid,
    pub session: i16,
    pub voie: String,
    pub forme: String,
    pub etat: String,
    pub exa_session_id: Option<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauCandidatBts {
    pub eleve_id: Uuid,
    pub referentiel_id: Uuid,
    pub session: i16,
    pub voie: String,
    #[serde(default)]
    pub forme: Option<String>,
    #[serde(default)]
    pub derogation_forme_objet_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModeApercu {
    pub epreuve_id: Uuid,
    pub epreuve_code: String,
    pub actuel: Option<String>,
    pub propose: String,
    pub benefice_id: Option<Uuid>,
    pub change: bool,
    /// Une évaluation de CCF retenue existe : le mode ne change plus.
    pub verrouille: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DecisionMode {
    pub epreuve_id: Uuid,
    pub mode: String,
    pub motif: String,
    #[serde(default)]
    pub piece_objet_id: Option<Uuid>,
    #[serde(default)]
    pub benefice_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModeVue {
    pub epreuve_id: Uuid,
    pub epreuve_code: String,
    pub version: i32,
    pub mode: String,
    pub origine: String,
    pub motif: Option<String>,
    pub decide_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BeneficeVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub specialite_code: String,
    pub epreuve_code: String,
    pub note_centiemes: i32,
    pub session_obtention: i16,
    pub valable_jusqu_session: i16,
    pub forme_origine: String,
    pub renonce_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauBenefice {
    pub eleve_id: Uuid,
    pub specialite_code: String,
    pub epreuve_code: String,
    pub note_centiemes: i32,
    pub session_obtention: i16,
    pub forme_origine: String,
    pub releve_objet_id: Uuid,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionPrepareeVue {
    pub exa_session_id: Uuid,
    pub epreuves_ccf: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct SynchroCcfVue {
    pub ajoutes: i64,
    pub retires: i64,
}

fn ref_depuis(r: &sqlx::postgres::PgRow) -> ReferentielVue {
    ReferentielVue {
        id: r.get("id"),
        unite_id: r.get("unite_id"),
        specialite_code: r.get("specialite_code"),
        libelle: r.get("libelle"),
        arrete_reference: r.get("arrete_reference"),
        premiere_session: r.get("premiere_session"),
        version: r.get("version"),
        etat: r.get("etat"),
        total_credits_obligatoires: r.get("total"),
        nb_epreuves: r.get("nb"),
    }
}

const SELECT_REF: &str = "SELECT r.id, r.unite_id, r.specialite_code, r.libelle, r.arrete_reference, r.premiere_session, r.version, r.etat,
        COALESCE((SELECT SUM(e.credits) FILTER (WHERE NOT e.facultative) FROM ent_bts_epreuve e WHERE e.etablissement_id = r.etablissement_id AND e.referentiel_id = r.id), 0)::int4 AS total,
        (SELECT COUNT(*) FROM ent_bts_epreuve e WHERE e.etablissement_id = r.etablissement_id AND e.referentiel_id = r.id) AS nb
   FROM ent_bts_referentiel r";

impl PgEnt {
    async fn bts_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacBts)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn bts_unites_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacUnites)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ───────────── Référentiel (PBA-110) ─────────────

    pub async fn bts_referentiel_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauReferentiel,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let code = n.specialite_code.trim().to_uppercase();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version: i32 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(version), 0) + 1 FROM ent_bts_referentiel WHERE etablissement_id = $1 AND unite_id = $2 AND specialite_code = $3",
        )
        .bind(etab)
        .bind(n.unite_id)
        .bind(&code)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_referentiel (id, etablissement_id, unite_id, specialite_code, libelle, arrete_reference, premiere_session, version, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.unite_id)
        .bind(&code)
        .bind(n.libelle.trim())
        .bind(n.arrete_reference.trim())
        .bind(n.premiere_session)
        .bind(version)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn bts_referentiels(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Option<Uuid>,
    ) -> Result<Vec<ReferentielVue>, EntDbError> {
        self.bts_lecture_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(&format!(
            "{SELECT_REF} WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.unite_id = $2) ORDER BY r.specialite_code, r.version DESC LIMIT 200"
        ))
        .bind(etab)
        .bind(unite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(ref_depuis).collect())
    }

    pub async fn bts_referentiel_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ReferentielDetail, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(&format!(
            "{SELECT_REF} WHERE r.etablissement_id = $1 AND r.id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let epreuves = sqlx::query(
            "SELECT id, code, unite_code, libelle, (coefficient * 100)::int4 AS coef, credits, facultative, forme_voies_ccf, nature, discipline, annee_formation, ordre
               FROM ent_bts_epreuve WHERE etablissement_id = $1 AND referentiel_id = $2 ORDER BY ordre, code",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| EpreuveBtsVue {
            id: r.get("id"),
            code: r.get("code"),
            unite_code: r.get("unite_code"),
            libelle: r.get("libelle"),
            coefficient_centiemes: r.get("coef"),
            credits: r.get("credits"),
            facultative: r.get("facultative"),
            forme_voies_ccf: r.get("forme_voies_ccf"),
            nature: r.get("nature"),
            discipline: r.get("discipline"),
            annee_formation: r.get("annee_formation"),
            ordre: r.get("ordre"),
        })
        .collect();
        let stages = sqlx::query(
            "SELECT id, voie, annee_formation, semaines_min, semaines_max, epreuve_id FROM ent_bts_stage_exigence
              WHERE etablissement_id = $1 AND referentiel_id = $2 ORDER BY voie, annee_formation NULLS FIRST",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ExigenceStageVue {
            id: r.get("id"),
            voie: r.get("voie"),
            annee_formation: r.get("annee_formation"),
            semaines_min: r.get("semaines_min"),
            semaines_max: r.get("semaines_max"),
            epreuve_id: r.get("epreuve_id"),
        })
        .collect();
        tx.commit().await.map_err(db)?;
        Ok(ReferentielDetail {
            referentiel: ref_depuis(&r),
            epreuves,
            stages,
        })
    }

    fn valider_epreuve(n: &NouvelleEpreuveBts) -> Result<(), EntDbError> {
        if !(1..=9999).contains(&n.coefficient_centiemes) {
            return Err(refus("coefficient entre 0,01 et 99,99"));
        }
        if !(0..=120).contains(&n.credits) {
            return Err(refus("crédits entre 0 et 120"));
        }
        if n.facultative && n.credits != 0 {
            return Err(refus("une épreuve facultative ne porte pas de crédits"));
        }
        if !matches!(n.forme_voies_ccf.as_str(), "ccf" | "ponctuel")
            || !matches!(n.nature.as_str(), "ecrit" | "oral" | "pratique")
        {
            return Err(refus(
                "forme (ccf, ponctuel) ou nature (ecrit, oral, pratique) inconnue",
            ));
        }
        if n.annee_formation.is_some_and(|a| !(1..=2).contains(&a)) {
            return Err(refus("année de formation : 1 ou 2"));
        }
        Ok(())
    }

    pub async fn bts_epreuve_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referentiel: Uuid,
        n: &NouvelleEpreuveBts,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        Self::valider_epreuve(n)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_epreuve (id, etablissement_id, referentiel_id, code, unite_code, libelle, coefficient, credits, facultative,
                    forme_voies_ccf, nature, discipline, annee_formation, ordre)
             VALUES ($1,$2,$3,$4,$5,$6,$7::numeric / 100,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(etab)
        .bind(referentiel)
        .bind(n.code.trim().to_uppercase())
        .bind(n.unite_code.trim().to_uppercase())
        .bind(n.libelle.trim())
        .bind(n.coefficient_centiemes)
        .bind(n.credits)
        .bind(n.facultative)
        .bind(&n.forme_voies_ccf)
        .bind(&n.nature)
        .bind(n.discipline.trim())
        .bind(n.annee_formation)
        .bind(n.ordre)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn bts_epreuve_modifier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        n: &NouvelleEpreuveBts,
    ) -> Result<(), EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        Self::valider_epreuve(n)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_bts_epreuve SET code = $3, unite_code = $4, libelle = $5, coefficient = $6::numeric / 100, credits = $7, facultative = $8,
                    forme_voies_ccf = $9, nature = $10, discipline = $11, annee_formation = $12, ordre = $13
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(epreuve)
        .bind(n.code.trim().to_uppercase())
        .bind(n.unite_code.trim().to_uppercase())
        .bind(n.libelle.trim())
        .bind(n.coefficient_centiemes)
        .bind(n.credits)
        .bind(n.facultative)
        .bind(&n.forme_voies_ccf)
        .bind(&n.nature)
        .bind(n.discipline.trim())
        .bind(n.annee_formation)
        .bind(n.ordre)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn bts_epreuve_supprimer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<(), EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM ent_bts_epreuve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(epreuve)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn bts_stage_exigence_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referentiel: Uuid,
        n: &NouvelleExigenceStage,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        if !matches!(n.voie.as_str(), "scolaire" | "formation_continue") {
            return Err(refus(
                "l'apprentissage est sans objet : la période en entreprise tient lieu de stage",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_stage_exigence (id, etablissement_id, referentiel_id, voie, annee_formation, semaines_min, semaines_max, epreuve_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(referentiel)
        .bind(&n.voie)
        .bind(n.annee_formation)
        .bind(n.semaines_min)
        .bind(n.semaines_max)
        .bind(n.epreuve_id)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Publie un brouillon : refus sous ou au-dessus de 120 crédits obligatoires ; la version publiée précédente passe à `remplace`.
    pub async fn bts_referentiel_publier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PublicationVue, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("SELECT unite_id, specialite_code, etat FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if r.get::<String, _>("etat") != "brouillon" {
            return Err(conflit("seul un brouillon se publie"));
        }
        let epreuves: Vec<(i16, bool, String)> = sqlx::query_as("SELECT credits, facultative, forme_voies_ccf FROM ent_bts_epreuve WHERE etablissement_id = $1 AND referentiel_id = $2")
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let pour_regle: Vec<(i32, bool)> =
            epreuves.iter().map(|(c, f, _)| (*c as i32, *f)).collect();
        regles::publication_possible(&pour_regle).map_err(|_| refus("les épreuves obligatoires doivent porter exactement 120 crédits (et au plus deux facultatives)"))?;
        let obligatoires = epreuves.iter().filter(|(_, f, _)| !*f).count();
        let en_ccf = epreuves
            .iter()
            .filter(|(_, f, forme)| !*f && forme == "ccf")
            .count();
        sqlx::query(
            "UPDATE ent_bts_referentiel SET etat = 'remplace' WHERE etablissement_id = $1 AND unite_id = $2 AND specialite_code = $3 AND etat = 'publie'",
        )
        .bind(etab)
        .bind(r.get::<Uuid, _>("unite_id"))
        .bind(r.get::<String, _>("specialite_code"))
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        sqlx::query("UPDATE ent_bts_referentiel SET etat = 'publie', publie_par = $3, publie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        bts_evt(
            &mut tx,
            etab,
            "postbac.bts_referentiel_publie",
            id,
            None,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PublicationVue {
            referentiel_id: id,
            avertissement_moins_de_la_moitie_en_ccf: regles::moins_de_la_moitie_en_ccf(
                obligatoires,
                en_ccf,
            ),
        })
    }

    /// Copie une version (publiée ou non) en nouveau brouillon, épreuves et exigences de stage comprises.
    pub async fn bts_referentiel_nouvelle_version(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        source: Uuid,
        premiere_session: Option<i16>,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = sqlx::query("SELECT unite_id, specialite_code, libelle, arrete_reference, premiere_session FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(source)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let unite: Uuid = s.get("unite_id");
        let spec: String = s.get("specialite_code");
        let brouillon: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_bts_referentiel WHERE etablissement_id = $1 AND unite_id = $2 AND specialite_code = $3 AND etat = 'brouillon'",
        )
        .bind(etab)
        .bind(unite)
        .bind(&spec)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if brouillon.is_some() {
            return Err(conflit("un brouillon existe déjà pour cette spécialité"));
        }
        let version: i32 = sqlx::query_scalar("SELECT COALESCE(MAX(version), 0) + 1 FROM ent_bts_referentiel WHERE etablissement_id = $1 AND unite_id = $2 AND specialite_code = $3")
            .bind(etab)
            .bind(unite)
            .bind(&spec)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let nouveau = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_referentiel (id, etablissement_id, unite_id, specialite_code, libelle, arrete_reference, premiere_session, version, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(nouveau)
        .bind(etab)
        .bind(unite)
        .bind(&spec)
        .bind(s.get::<String, _>("libelle"))
        .bind(s.get::<String, _>("arrete_reference"))
        .bind(premiere_session.unwrap_or_else(|| s.get::<i16, _>("premiere_session")))
        .bind(version)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        sqlx::query(
            "INSERT INTO ent_bts_epreuve (id, etablissement_id, referentiel_id, code, unite_code, libelle, coefficient, credits, facultative,
                    forme_voies_ccf, nature, discipline, annee_formation, bloc_rncp_code, matiere_id, ordre)
             SELECT gen_random_uuid(), etablissement_id, $3, code, unite_code, libelle, coefficient, credits, facultative,
                    forme_voies_ccf, nature, discipline, annee_formation, bloc_rncp_code, matiere_id, ordre
               FROM ent_bts_epreuve WHERE etablissement_id = $1 AND referentiel_id = $2",
        )
        .bind(etab)
        .bind(source)
        .bind(nouveau)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        sqlx::query(
            "INSERT INTO ent_bts_stage_exigence (id, etablissement_id, referentiel_id, voie, annee_formation, semaines_min, semaines_max, epreuve_id)
             SELECT gen_random_uuid(), x.etablissement_id, $3, x.voie, x.annee_formation, x.semaines_min, x.semaines_max,
                    (SELECT n.id FROM ent_bts_epreuve o JOIN ent_bts_epreuve n ON n.etablissement_id = o.etablissement_id AND n.code = o.code AND n.referentiel_id = $3
                      WHERE o.etablissement_id = x.etablissement_id AND o.id = x.epreuve_id)
               FROM ent_bts_stage_exigence x WHERE x.etablissement_id = $1 AND x.referentiel_id = $2",
        )
        .bind(etab)
        .bind(source)
        .bind(nouveau)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(nouveau)
    }

    // ───────────── Classes ─────────────

    pub async fn bts_classe_rattacher(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouvelleClasseBts,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        if !(1..=2).contains(&n.annee_formation) {
            return Err(refus("année de formation : 1 ou 2"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_classe (id, etablissement_id, unite_id, annee_id, classe_id, annee_formation, referentiel_id, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.unite_id)
        .bind(n.annee_id)
        .bind(n.classe_id)
        .bind(n.annee_formation)
        .bind(n.referentiel_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn bts_classes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Option<Uuid>,
    ) -> Result<Vec<ClasseBtsVue>, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT b.id, b.unite_id, b.annee_id, b.classe_id, c.libelle AS classe_libelle, b.annee_formation, b.referentiel_id
               FROM ent_bts_classe b JOIN ent_classe c ON c.etablissement_id = b.etablissement_id AND c.id = b.classe_id
              WHERE b.etablissement_id = $1 AND ($2::uuid IS NULL OR b.unite_id = $2) ORDER BY c.libelle LIMIT 200",
        )
        .bind(etab)
        .bind(unite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| ClasseBtsVue {
                id: r.get("id"),
                unite_id: r.get("unite_id"),
                annee_id: r.get("annee_id"),
                classe_id: r.get("classe_id"),
                classe_libelle: r.get("classe_libelle"),
                annee_formation: r.get("annee_formation"),
                referentiel_id: r.get("referentiel_id"),
            })
            .collect())
    }

    pub async fn bts_classe_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM ent_bts_classe WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────── Habilitations de la formation (PBA-113) ─────────────

    pub async fn bts_habilitation_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouvelleHabilitationBts,
    ) -> Result<Uuid, EntDbError> {
        self.bts_unites_exiger(etab, acteur, role).await?;
        if !matches!(
            n.voie.as_str(),
            "scolaire" | "apprentissage" | "formation_continue"
        ) || !matches!(
            n.fondement.as_str(),
            "plein_droit_contrat" | "plein_droit_cfa_public" | "arrete_recteur"
        ) {
            return Err(refus("voie ou fondement inconnu"));
        }
        if n.fondement == "arrete_recteur" && (n.arrete_objet_id.is_none() || n.au.is_none()) {
            return Err(refus(
                "un arrêté du recteur exige sa pièce et sa date de fin (5 ans au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_habilitation (id, etablissement_id, unite_id, specialite_code, voie, fondement, du, au, arrete_objet_id, declare_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.unite_id)
        .bind(n.specialite_code.trim().to_uppercase())
        .bind(&n.voie)
        .bind(&n.fondement)
        .bind(n.du)
        .bind(n.au)
        .bind(n.arrete_objet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => {
                refus("habilitation refusée : arrêté sans pièce ou de plus de 5 ans, ou fondement incompatible avec la voie")
            }
            _ => erreur_bts(e),
        })?;
        bts_evt(&mut tx, etab, "postbac.bts_habilitation", id, None, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn bts_habilitations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Option<Uuid>,
    ) -> Result<Vec<HabilitationVue>, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, unite_id, specialite_code, voie, fondement, du, au, arrete_objet_id, retire_le, retrait_motif
               FROM ent_bts_habilitation WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR unite_id = $2) ORDER BY specialite_code, voie, du DESC LIMIT 200",
        )
        .bind(etab)
        .bind(unite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| HabilitationVue {
                id: r.get("id"),
                unite_id: r.get("unite_id"),
                specialite_code: r.get("specialite_code"),
                voie: r.get("voie"),
                fondement: r.get("fondement"),
                du: r.get("du"),
                au: r.get("au"),
                arrete_objet_id: r.get("arrete_objet_id"),
                retire_le: r.get("retire_le"),
                retrait_motif: r.get("retrait_motif"),
            })
            .collect())
    }

    /// Retire une habilitation (une fois, avec motif). Les modes déjà évalués en CCF ne bougent pas : c'est au certificateur de trancher.
    pub async fn bts_habilitation_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        le: NaiveDate,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.bts_unites_exiger(etab, acteur, role).await?;
        let motif = motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus(
                "motif du retrait obligatoire (300 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_bts_habilitation SET retire_le = $3, retrait_motif = $4 WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(le)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        if r.rows_affected() == 0 {
            return Err(conflit("habilitation introuvable ou déjà retirée"));
        }
        bts_evt(&mut tx, etab, "postbac.bts_habilitation", id, None, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────── Candidats ─────────────

    pub async fn bts_candidat_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauCandidatBts,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        if !regles::voie_valide(&n.voie) {
            return Err(refus("voie inconnue"));
        }
        let forme = n.forme.clone().unwrap_or_else(|| "globale".to_string());
        if !matches!(forme.as_str(), "globale" | "progressive") {
            return Err(refus("forme : globale ou progressive"));
        }
        if forme == "progressive"
            && !regles::forme_progressive_libre(&n.voie)
            && n.derogation_forme_objet_id.is_none()
        {
            return Err(refus("la forme progressive hors formation continue, distance ou candidat individuel exige la dérogation du recteur"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        bts_referentiel_sert_session(&mut tx, etab, n.referentiel_id, n.session).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_bts_candidat (id, etablissement_id, eleve_id, referentiel_id, session, voie, forme, derogation_forme_objet_id, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.eleve_id)
        .bind(n.referentiel_id)
        .bind(n.session)
        .bind(&n.voie)
        .bind(&forme)
        .bind(n.derogation_forme_objet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Voie proposée par le statut daté de l'étudiant (PBA1) : apprenti → apprentissage, sinon scolaire. Jamais appliquée seule.
    pub async fn bts_voie_proposee(
        &self,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
    ) -> Result<String, EntDbError> {
        Ok(
            match self.statut_apprenant_a(etab, eleve, jour).await?.as_deref() {
                Some("apprenti") => "apprentissage".to_string(),
                _ => "scolaire".to_string(),
            },
        )
    }

    /// Une classe entière : les étudiants de la classe à `jour` deviennent candidats de la session. `appliquer = false` : aperçu.
    pub async fn bts_candidats_classe(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe_bts: Uuid,
        session: i16,
        jour: NaiveDate,
        appliquer: bool,
    ) -> Result<Vec<(Uuid, String, bool)>, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = sqlx::query("SELECT classe_id, annee_id, referentiel_id FROM ent_bts_classe WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(classe_bts)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (classe, referentiel): (Uuid, Uuid) = (c.get("classe_id"), c.get("referentiel_id"));
        let eleves: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT i.eleve_id FROM ent_affectation i
              WHERE i.etablissement_id = $1 AND i.classe_id = $2 AND i.date_debut <= $3 AND (i.date_fin IS NULL OR i.date_fin >= $3)",
        )
        .bind(etab)
        .bind(classe)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut out = Vec::new();
        for (eleve,) in eleves {
            let voie = self.bts_voie_proposee(etab, eleve, jour).await?;
            let deja: bool = {
                let mut t = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let v = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_bts_candidat WHERE etablissement_id = $1 AND eleve_id = $2 AND session = $3 AND etat = 'actif')")
                    .bind(etab)
                    .bind(eleve)
                    .bind(session)
                    .fetch_one(&mut *t)
                    .await
                    .map_err(db)?;
                t.commit().await.map_err(db)?;
                v
            };
            if appliquer && !deja {
                self.bts_candidat_creer(
                    etab,
                    acteur,
                    role,
                    &NouveauCandidatBts {
                        eleve_id: eleve,
                        referentiel_id: referentiel,
                        session,
                        voie: voie.clone(),
                        forme: None,
                        derogation_forme_objet_id: None,
                    },
                )
                .await?;
            }
            out.push((eleve, voie, deja));
        }
        Ok(out)
    }

    pub async fn bts_candidats(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referentiel: Option<Uuid>,
        session: Option<i16>,
    ) -> Result<Vec<CandidatBtsVue>, EntDbError> {
        self.bts_lecture_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT c.id, c.eleve_id, (SELECT e.nom || ' ' || e.prenom FROM ent_eleve e WHERE e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id) AS eleve_nom,
                    c.referentiel_id, c.session, c.voie, c.forme, c.etat, c.exa_session_id FROM ent_bts_candidat c
              WHERE c.etablissement_id = $1 AND ($2::uuid IS NULL OR c.referentiel_id = $2) AND ($3::int2 IS NULL OR c.session = $3)
              ORDER BY c.session DESC, eleve_nom LIMIT 1000",
        )
        .bind(etab)
        .bind(referentiel)
        .bind(session)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(candidat_depuis).collect())
    }

    pub async fn bts_candidat_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let motif = motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus(
                "motif du retrait obligatoire (300 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_bts_candidat SET etat = 'retire', retire_le = now(), retrait_motif = $3 WHERE etablissement_id = $1 AND id = $2 AND etat = 'actif'")
            .bind(etab)
            .bind(id)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        if r.rows_affected() == 0 {
            return Err(conflit("candidat introuvable ou déjà retiré"));
        }
        sqlx::query(
            "UPDATE ent_exa_candidat xc SET retire_le = now()
               FROM ent_bts_exa_epreuve x, ent_bts_candidat c, ent_bts_epreuve e
              WHERE c.etablissement_id = $1 AND c.id = $2 AND xc.etablissement_id = c.etablissement_id AND xc.eleve_id = c.eleve_id
                AND xc.retire_le IS NULL AND x.etablissement_id = xc.etablissement_id AND x.exa_epreuve_id = xc.epreuve_id AND x.session = c.session
                AND e.etablissement_id = x.etablissement_id AND e.id = x.epreuve_id AND e.referentiel_id = c.referentiel_id
                AND NOT EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation ev WHERE ev.etablissement_id = xc.etablissement_id AND ev.candidat_id = xc.id)",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────── Bénéfices de notes ─────────────

    /// Saisie depuis le relevé officiel (pièce obligatoire). Un bénéfice saisi vaut demande de l'étudiant ; il ne s'applique jamais d'office.
    pub async fn bts_benefice_saisir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauBenefice,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        if !matches!(n.forme_origine.as_str(), "globale" | "progressive") {
            return Err(refus("forme d'origine : globale ou progressive"));
        }
        if !regles::note_conservable(n.note_centiemes, &n.forme_origine) {
            return Err(refus(
                "seule une note d'au moins 10 se conserve en forme globale",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        let valable = regles::valable_jusqu_session(n.session_obtention as i32) as i16;
        sqlx::query(
            "INSERT INTO ent_bts_benefice (id, etablissement_id, eleve_id, specialite_code, epreuve_code, note, session_obtention, valable_jusqu_session,
                    forme_origine, releve_objet_id, saisi_par)
             VALUES ($1,$2,$3,$4,$5,$6::numeric / 100,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.eleve_id)
        .bind(n.specialite_code.trim().to_uppercase())
        .bind(n.epreuve_code.trim().to_uppercase())
        .bind(n.note_centiemes)
        .bind(n.session_obtention)
        .bind(valable)
        .bind(&n.forme_origine)
        .bind(n.releve_objet_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        bts_evt(
            &mut tx,
            etab,
            "postbac.bts_benefice",
            id,
            Some(n.eleve_id),
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn bts_benefices(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<BeneficeVue>, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT b.id, b.eleve_id, (SELECT e.nom || ' ' || e.prenom FROM ent_eleve e WHERE e.etablissement_id = b.etablissement_id AND e.id = b.eleve_id) AS eleve_nom,
                    b.specialite_code, b.epreuve_code, (b.note * 100)::int4 AS note_c, b.session_obtention, b.valable_jusqu_session, b.forme_origine, b.renonce_le
               FROM ent_bts_benefice b WHERE b.etablissement_id = $1 AND ($2::uuid IS NULL OR b.eleve_id = $2) ORDER BY b.saisi_le DESC LIMIT 500",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows.iter().map(benefice_depuis).collect())
    }

    /// Renonciation définitive : exige la confirmation explicite.
    pub async fn bts_benefice_renoncer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        definitif: bool,
    ) -> Result<(), EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        if !definitif {
            return Err(refus(
                "la renonciation est définitive : confirmez-la explicitement",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_bts_benefice SET renonce_le = now(), renonce_par = $3 WHERE etablissement_id = $1 AND id = $2 AND renonce_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        if r.rows_affected() == 0 {
            return Err(conflit("bénéfice introuvable ou déjà renoncé"));
        }
        bts_evt(&mut tx, etab, "postbac.bts_benefice", id, None, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───────────── Modes d'épreuve (PBA-114) ─────────────

    async fn modes_apercu_tx(
        &self,
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        candidat: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ModeApercu>, EntDbError> {
        let c = sqlx::query(
            "SELECT c.eleve_id, c.referentiel_id, c.session, c.voie, c.etat, r.unite_id, r.specialite_code
               FROM ent_bts_candidat c JOIN ent_bts_referentiel r ON r.etablissement_id = c.etablissement_id AND r.id = c.referentiel_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(candidat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (eleve, referentiel, voie, spec, unite): (Uuid, Uuid, String, String, Uuid) = (
            c.get("eleve_id"),
            c.get("referentiel_id"),
            c.get("voie"),
            c.get("specialite_code"),
            c.get("unite_id"),
        );
        let session: i16 = c.get("session");
        let habilitee: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_bts_habilitation WHERE etablissement_id = $1 AND unite_id = $2 AND specialite_code = $3 AND voie = $4
                AND du <= $5 AND (au IS NULL OR $5 < au) AND (retire_le IS NULL OR $5 < retire_le))",
        )
        .bind(etab)
        .bind(unite)
        .bind(&spec)
        .bind(&voie)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let rows = sqlx::query(
            "SELECT e.id, e.code, e.forme_voies_ccf,
                    (SELECT m.mode FROM ent_bts_mode m WHERE m.etablissement_id = e.etablissement_id AND m.candidat_id = $2 AND m.epreuve_id = e.id ORDER BY m.version DESC LIMIT 1) AS actuel,
                    (SELECT m.origine FROM ent_bts_mode m WHERE m.etablissement_id = e.etablissement_id AND m.candidat_id = $2 AND m.epreuve_id = e.id ORDER BY m.version DESC LIMIT 1) AS origine_actuelle,
                    (SELECT b.id FROM ent_bts_benefice b WHERE b.etablissement_id = e.etablissement_id AND b.eleve_id = $3 AND b.specialite_code = $4
                        AND b.epreuve_code = e.code AND b.valable_jusqu_session >= $5 AND b.renonce_le IS NULL ORDER BY b.session_obtention DESC LIMIT 1) AS benefice_id,
                    EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation ev
                              JOIN ent_bts_ccf_lien l ON l.etablissement_id = ev.etablissement_id AND l.situation_id = ev.situation_id
                              JOIN ent_exa_candidat xc ON xc.etablissement_id = ev.etablissement_id AND xc.id = ev.candidat_id
                              JOIN ent_bts_exa_epreuve x ON x.etablissement_id = xc.etablissement_id AND x.exa_epreuve_id = xc.epreuve_id AND x.session = $5
                             WHERE ev.etablissement_id = e.etablissement_id AND l.epreuve_id = e.id AND xc.eleve_id = $3 AND ev.statut = 'evalue') AS verrouille
               FROM ent_bts_epreuve e WHERE e.etablissement_id = $1 AND e.referentiel_id = $6 ORDER BY e.ordre, e.code",
        )
        .bind(etab)
        .bind(candidat)
        .bind(eleve)
        .bind(&spec)
        .bind(session)
        .bind(referentiel)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let benefice: Option<Uuid> = r.get("benefice_id");
                let forme: String = r.get("forme_voies_ccf");
                let propose = regles::mode_deduit(&regles::EntreeMode {
                    voie: &voie,
                    habilitation_vivante: habilitee,
                    forme_voies_ccf: &forme,
                    benefice_valide_demande: benefice.is_some(),
                });
                let actuel: Option<String> = r.get("actuel");
                let verrouille: bool = r.get("verrouille");
                // Une décision humaine motivée corrige la déduction : « appliquer » ne la réécrit jamais.
                let decidee =
                    r.get::<Option<String>, _>("origine_actuelle").as_deref() == Some("decision");
                ModeApercu {
                    epreuve_id: r.get("id"),
                    epreuve_code: r.get("code"),
                    change: actuel.as_deref() != Some(propose) && !verrouille && !decidee,
                    benefice_id: if propose == "benefice" {
                        benefice
                    } else {
                        None
                    },
                    actuel,
                    propose: propose.to_string(),
                    verrouille,
                }
            })
            .collect())
    }

    /// Aperçu de la déduction des modes à la date de référence `jour` (paramètre, jamais l'horloge). N'écrit rien.
    pub async fn bts_modes_deduire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ModeApercu>, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = self.modes_apercu_tx(&mut tx, etab, candidat, jour).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Applique la déduction : une version `deduit` par épreuve dont le mode change et n'est pas verrouillé. Rejouée, elle n'écrit rien.
    pub async fn bts_modes_appliquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT id FROM ent_bts_candidat WHERE etablissement_id = $1 AND id = $2 AND etat = 'actif' FOR UPDATE")
            .bind(etab)
            .bind(candidat)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let apercu = self.modes_apercu_tx(&mut tx, etab, candidat, jour).await?;
        let mut n = 0;
        for a in apercu.iter().filter(|a| a.change) {
            sqlx::query(
                "INSERT INTO ent_bts_mode (id, etablissement_id, candidat_id, epreuve_id, version, mode, origine, benefice_id, decide_par)
                 VALUES ($1,$2,$3,$4,(SELECT COALESCE(MAX(version), 0) + 1 FROM ent_bts_mode WHERE etablissement_id = $2 AND candidat_id = $3 AND epreuve_id = $4),$5,'deduit',$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(candidat)
            .bind(a.epreuve_id)
            .bind(&a.propose)
            .bind(a.benefice_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
            n += 1;
        }
        if n > 0 {
            modes_annoncer(&mut tx, etab, candidat, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Décision humaine motivée sur une épreuve (corrige la déduction).
    pub async fn bts_mode_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        d: &DecisionMode,
    ) -> Result<(), EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        if !regles::mode_valide(&d.mode) {
            return Err(refus("mode inconnu"));
        }
        let motif = d.motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(refus("motif obligatoire (300 caractères au plus)"));
        }
        if (d.mode == "benefice") != d.benefice_id.is_some() {
            return Err(refus("le mode « bénéfice » cite un bénéfice, et lui seul"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT id FROM ent_bts_candidat WHERE etablissement_id = $1 AND id = $2 AND etat = 'actif' FOR UPDATE")
            .bind(etab)
            .bind(candidat)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_bts_mode (id, etablissement_id, candidat_id, epreuve_id, version, mode, origine, motif, piece_objet_id, benefice_id, decide_par)
             VALUES ($1,$2,$3,$4,(SELECT COALESCE(MAX(version), 0) + 1 FROM ent_bts_mode WHERE etablissement_id = $2 AND candidat_id = $3 AND epreuve_id = $4),$5,'decision',$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(candidat)
        .bind(d.epreuve_id)
        .bind(&d.mode)
        .bind(motif)
        .bind(d.piece_objet_id)
        .bind(d.benefice_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        modes_annoncer(&mut tx, etab, candidat, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Dernier mode de chaque épreuve du candidat.
    pub async fn bts_modes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
    ) -> Result<Vec<ModeVue>, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = lire_modes(&mut tx, etab, candidat).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── Pont vers EX2 et EX11 (PBA-115 à 118) ─────────────

    /// Prépare la session d'examens EX2 d'une spécialité : une session (nature `nationale_locale`, gabarit `bts`) et une épreuve par épreuve
    /// du référentiel prévue en CCF. Idempotent : rejouée, elle retrouve la session et les épreuves.
    pub async fn bts_session_preparer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referentiel: Uuid,
        session: i16,
        annee_id: Uuid,
    ) -> Result<SessionPrepareeVue, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("SELECT specialite_code, libelle, etat FROM ent_bts_referentiel WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(referentiel)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        bts_referentiel_sert_session(&mut tx, etab, referentiel, session).await?;
        // Une session annulée se prépare à nouveau : ses liens d'épreuves sont rompus (seul cas permis par la base).
        sqlx::query(
            "DELETE FROM ent_bts_exa_epreuve m USING ent_exa_epreuve x, ent_exa_session s, ent_bts_epreuve e
              WHERE m.etablissement_id = $1 AND m.session = $3 AND e.etablissement_id = m.etablissement_id AND e.id = m.epreuve_id AND e.referentiel_id = $2
                AND x.etablissement_id = m.etablissement_id AND x.id = m.exa_epreuve_id
                AND s.etablissement_id = x.etablissement_id AND s.id = x.session_id AND s.etat = 'annulee'",
        )
        .bind(etab)
        .bind(referentiel)
        .bind(session)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?;
        let existante: Option<Uuid> = sqlx::query_scalar(
            "SELECT c.exa_session_id FROM ent_bts_candidat c JOIN ent_exa_session s ON s.etablissement_id = c.etablissement_id AND s.id = c.exa_session_id AND s.etat <> 'annulee'
              WHERE c.etablissement_id = $1 AND c.referentiel_id = $2 AND c.session = $3 LIMIT 1",
        )
        .bind(etab)
        .bind(referentiel)
        .bind(session)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let annee = sqlx::query("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(annee_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (du, au): (NaiveDate, NaiveDate) = (annee.get("date_debut"), annee.get("date_fin"));
        let session_id = match existante {
            Some(s) => s,
            None => {
                let titre = format!(
                    "BTS {} — session {}",
                    r.get::<String, _>("specialite_code"),
                    session
                );
                let deja: Option<Uuid> = sqlx::query_scalar(
                    "SELECT id FROM ent_exa_session WHERE etablissement_id = $1 AND annee_id = $2 AND lower(btrim(titre)) = lower(btrim($3)) AND etat <> 'annulee'",
                )
                .bind(etab)
                .bind(annee_id)
                .bind(&titre)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                match deja {
                    Some(s) => s,
                    None => {
                        let id = Uuid::new_v4();
                        sqlx::query(
                            "INSERT INTO ent_exa_session (id, etablissement_id, annee_id, nature, gabarit_code, titre, du, au, regle_notes, cree_par)
                             VALUES ($1,$2,$3,'nationale_locale','bts',$4,$5,$6,'hors_carnet',$7)",
                        )
                        .bind(id)
                        .bind(etab)
                        .bind(annee_id)
                        .bind(&titre)
                        .bind(du)
                        .bind(au)
                        .bind(acteur)
                        .execute(&mut *tx)
                        .await
                        .map_err(erreur_bts)?;
                        id
                    }
                }
            }
        };
        let epreuves = sqlx::query("SELECT id, code, libelle, nature FROM ent_bts_epreuve WHERE etablissement_id = $1 AND referentiel_id = $2 AND forme_voies_ccf = 'ccf' ORDER BY ordre, code")
            .bind(etab)
            .bind(referentiel)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        for e in &epreuves {
            let bts_id: Uuid = e.get("id");
            let deja: Option<Uuid> = sqlx::query_scalar("SELECT exa_epreuve_id FROM ent_bts_exa_epreuve WHERE etablissement_id = $1 AND epreuve_id = $2 AND session = $3")
                .bind(etab)
                .bind(bts_id)
                .bind(session)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            if deja.is_some() {
                continue;
            }
            let exa = Uuid::new_v4();
            let libelle = format!(
                "{} — {}",
                e.get::<String, _>("code"),
                e.get::<String, _>("libelle")
            );
            sqlx::query(
                "INSERT INTO ent_exa_epreuve (id, etablissement_id, session_id, libelle, nature, debut, duree_minutes, cree_par)
                 VALUES ($1,$2,$3,$4,$5,($6::date + time '08:00') AT TIME ZONE 'Europe/Paris',60,$7)",
            )
            .bind(exa)
            .bind(etab)
            .bind(session_id)
            .bind(libelle.chars().take(200).collect::<String>())
            .bind(e.get::<String, _>("nature"))
            .bind(au)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
            sqlx::query("INSERT INTO ent_bts_exa_epreuve (etablissement_id, exa_epreuve_id, epreuve_id, session, cree_par) VALUES ($1,$2,$3,$4,$5)")
                .bind(etab)
                .bind(exa)
                .bind(bts_id)
                .bind(session)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(erreur_bts)?;
        }
        sqlx::query("UPDATE ent_bts_candidat SET exa_session_id = $4 WHERE etablissement_id = $1 AND referentiel_id = $2 AND session = $3 AND etat = 'actif' AND (exa_session_id IS NULL OR exa_session_id IN (SELECT id FROM ent_exa_session WHERE etablissement_id = $1 AND etat = 'annulee'))")
            .bind(etab)
            .bind(referentiel)
            .bind(session)
            .bind(session_id)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(SessionPrepareeVue {
            exa_session_id: session_id,
            epreuves_ccf: epreuves.len() as i64,
        })
    }

    /// Candidats EX2 : un par candidat dont le mode courant est `ccf` sur l'épreuve ; retire (avant toute évaluation) ceux passés en ponctuel.
    pub async fn bts_candidats_ccf_synchroniser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        referentiel: Uuid,
        session: i16,
    ) -> Result<SynchroCcfVue, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ajoutes = sqlx::query(
            "INSERT INTO ent_exa_candidat (id, etablissement_id, epreuve_id, eleve_id)
             SELECT gen_random_uuid(), c.etablissement_id, x.exa_epreuve_id, c.eleve_id
               FROM ent_bts_candidat c
               JOIN ent_bts_exa_epreuve x ON x.etablissement_id = c.etablissement_id AND x.session = c.session
               JOIN ent_bts_epreuve e ON e.etablissement_id = x.etablissement_id AND e.id = x.epreuve_id AND e.referentiel_id = c.referentiel_id
              WHERE c.etablissement_id = $1 AND c.referentiel_id = $2 AND c.session = $3 AND c.etat = 'actif'
                AND NOT EXISTS (SELECT 1 FROM ent_exa_epreuve ep JOIN ent_exa_session es ON es.etablissement_id = ep.etablissement_id AND es.id = ep.session_id
                      WHERE ep.etablissement_id = x.etablissement_id AND ep.id = x.exa_epreuve_id AND es.etat = 'annulee')
                AND (SELECT m.mode FROM ent_bts_mode m WHERE m.etablissement_id = c.etablissement_id AND m.candidat_id = c.id AND m.epreuve_id = e.id
                      ORDER BY m.version DESC LIMIT 1) = 'ccf'
             ON CONFLICT (etablissement_id, epreuve_id, eleve_id) WHERE retire_le IS NULL DO NOTHING",
        )
        .bind(etab)
        .bind(referentiel)
        .bind(session)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?
        .rows_affected() as i64;
        let retires = sqlx::query(
            "UPDATE ent_exa_candidat xc SET retire_le = now()
               FROM ent_bts_exa_epreuve x, ent_bts_candidat c
              WHERE xc.etablissement_id = $1 AND xc.retire_le IS NULL AND x.etablissement_id = xc.etablissement_id AND x.exa_epreuve_id = xc.epreuve_id
                AND x.session = $3 AND c.etablissement_id = xc.etablissement_id AND c.eleve_id = xc.eleve_id AND c.referentiel_id = $2
                AND c.session = x.session
                AND NOT EXISTS (SELECT 1 FROM ent_bts_candidat a WHERE a.etablissement_id = xc.etablissement_id AND a.eleve_id = xc.eleve_id
                       AND a.referentiel_id = $2 AND a.session = x.session AND a.etat = 'actif'
                       AND (SELECT m.mode FROM ent_bts_mode m WHERE m.etablissement_id = a.etablissement_id AND m.candidat_id = a.id AND m.epreuve_id = x.epreuve_id
                             ORDER BY m.version DESC LIMIT 1) = 'ccf')
                AND NOT EXISTS (SELECT 1 FROM ent_exa_ccf_evaluation ev WHERE ev.etablissement_id = xc.etablissement_id AND ev.candidat_id = xc.id)",
        )
        .bind(etab)
        .bind(referentiel)
        .bind(session)
        .execute(&mut *tx)
        .await
        .map_err(erreur_bts)?
        .rows_affected() as i64;
        tx.commit().await.map_err(db)?;
        Ok(SynchroCcfVue { ajoutes, retires })
    }

    /// Crée une situation de CCF par EX11 puis la relie à l'épreuve du BTS. Les droits d'EX11 s'appliquent à l'acteur.
    pub async fn bts_situation_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve_bts: Uuid,
        session: i16,
        n: crate::examens_ex11::NouvelleSituation,
    ) -> Result<Uuid, EntDbError> {
        self.bts_exiger(etab, acteur, role).await?;
        let exa: Uuid = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let v: Option<Uuid> = sqlx::query_scalar("SELECT exa_epreuve_id FROM ent_bts_exa_epreuve WHERE etablissement_id = $1 AND epreuve_id = $2 AND session = $3")
                .bind(etab)
                .bind(epreuve_bts)
                .bind(session)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
            v.ok_or_else(|| conflit("préparez d'abord la session d'examens de cette spécialité"))?
        };
        let situation = self
            .examens_ccf_situation_creer_for_actor(etab, acteur, role, exa, n)
            .await?;
        // Le lien est idempotent : si cette étape échouait après la création, la rejouer suffit (aucune note n'est encore saisie).
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_bts_ccf_lien (etablissement_id, situation_id, epreuve_id, lie_par) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
            .bind(etab)
            .bind(situation)
            .bind(epreuve_bts)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_bts)?;
        tx.commit().await.map_err(db)?;
        Ok(situation)
    }
}

fn candidat_depuis(r: &sqlx::postgres::PgRow) -> CandidatBtsVue {
    CandidatBtsVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
        referentiel_id: r.get("referentiel_id"),
        session: r.get("session"),
        voie: r.get("voie"),
        forme: r.get("forme"),
        etat: r.get("etat"),
        exa_session_id: r.get("exa_session_id"),
    }
}

pub(crate) async fn lire_modes(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    candidat: Uuid,
) -> Result<Vec<ModeVue>, EntDbError> {
    let rows = sqlx::query(
        "SELECT DISTINCT ON (m.epreuve_id) m.epreuve_id, e.code, m.version, m.mode, m.origine, m.motif, m.decide_le
           FROM ent_bts_mode m JOIN ent_bts_epreuve e ON e.etablissement_id = m.etablissement_id AND e.id = m.epreuve_id
          WHERE m.etablissement_id = $1 AND m.candidat_id = $2 ORDER BY m.epreuve_id, m.version DESC",
    )
    .bind(etab)
    .bind(candidat)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut v: Vec<ModeVue> = rows
        .iter()
        .map(|r| ModeVue {
            epreuve_id: r.get("epreuve_id"),
            epreuve_code: r.get("code"),
            version: r.get("version"),
            mode: r.get("mode"),
            origine: r.get("origine"),
            motif: r.get("motif"),
            decide_le: r.get("decide_le"),
        })
        .collect();
    v.sort_by(|a, b| a.epreuve_code.cmp(&b.epreuve_code));
    Ok(v)
}

/// Une version sert la session si elle est publiée, ou remplacée et encore en cours : session antérieure à la première session
/// de la version qui la suit, ou session déjà ouverte sur elle. Aucune version ne sert une session d'avant sa première.
async fn bts_referentiel_sert_session(
    tx: &mut sqlx::PgConnection,
    etab: Uuid,
    referentiel: Uuid,
    session: i16,
) -> Result<(), EntDbError> {
    let r: Option<(String, i16, Option<i16>, bool)> = sqlx::query_as(
        "SELECT r.etat, r.premiere_session,
                (SELECT s.premiere_session FROM ent_bts_referentiel s WHERE s.etablissement_id = r.etablissement_id AND s.unite_id = r.unite_id
                    AND s.specialite_code = r.specialite_code AND s.version > r.version AND s.etat <> 'brouillon' ORDER BY s.version LIMIT 1),
                EXISTS (SELECT 1 FROM ent_bts_candidat c WHERE c.etablissement_id = r.etablissement_id AND c.referentiel_id = r.id AND c.session = $3)
           FROM ent_bts_referentiel r WHERE r.etablissement_id = $1 AND r.id = $2",
    )
    .bind(etab)
    .bind(referentiel)
    .bind(session)
    .fetch_optional(&mut *tx)
    .await
    .map_err(db)?;
    let (etat, premiere, suivante, ouverte) = r.ok_or_else(introuvable)?;
    if session < premiere {
        return Err(conflit(
            "cette session précède la première session du référentiel",
        ));
    }
    match etat.as_str() {
        "publie" => Ok(()),
        "remplace" if ouverte || suivante.is_some_and(|p| session < p) => Ok(()),
        "remplace" => Err(conflit(
            "cette version est remplacée : utilisez la version publiée pour cette session",
        )),
        _ => Err(conflit("le référentiel doit être publié")),
    }
}

pub(crate) fn benefice_depuis(r: &sqlx::postgres::PgRow) -> BeneficeVue {
    BeneficeVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
        specialite_code: r.get("specialite_code"),
        epreuve_code: r.get("epreuve_code"),
        note_centiemes: r.get("note_c"),
        session_obtention: r.get("session_obtention"),
        valable_jusqu_session: r.get("valable_jusqu_session"),
        forme_origine: r.get("forme_origine"),
        renonce_le: r.get("renonce_le"),
    }
}

/// Événement et avis quand le mode d'au moins une épreuve d'un candidat est fixé.
async fn modes_annoncer(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    candidat: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let eleve: Uuid = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_bts_candidat WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(candidat)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let ev = bts_evt(
        conn,
        etab,
        "examens.mode_fixe",
        candidat,
        Some(eleve),
        acteur,
    )
    .await?;
    bts_notifier(
        conn,
        etab,
        eleve,
        ev,
        "Épreuves de BTS",
        "Le mode d'une de vos épreuves de BTS a été fixé. Ouvrez « Mon BTS » pour le voir.",
    )
    .await
}
