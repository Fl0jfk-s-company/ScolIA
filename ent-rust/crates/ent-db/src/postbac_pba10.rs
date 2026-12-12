//! Socle 51, lot PBA10 : **mineurs en travaux réglementés** : registre des déclarations de dérogation de l'établissement (3 ans),
//! alerte d'échéance, **avis d'aptitude** comme fait daté **sans contenu médical** (R-PBA26), formation à la sécurité, encadrant
//! désigné, blocage d'un mineur non conforme (R-PBA25), référents handicap et mobilité. Conception :
//! `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §14.3, §20.8.
//!
//! * L'avis d'aptitude n'a aucune colonne de contenu médical : « apte aux travaux réglementés du lieu X jusqu'au … » et rien d'autre.
//! * La date du jour vient de la base (jour de l'établissement), jamais de l'horloge de la machine ; les fonctions `_le` prennent
//!   la date en argument pour être testées.
//! * Une personne dont la date de naissance est inconnue est traitée comme **mineure** (prudence).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Duration, Months, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

/// Alerte d'échéance d'une dérogation : nombre de jours avant l'échéance (S-5110).
pub const DEROGATION_ALERTE_JOURS: i64 = 30;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Derogation {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub declaree_le: NaiveDate,
    pub echeance: NaiveDate,
    pub retiree_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DerogationEcheance {
    pub id: Uuid,
    pub lieu_libelle: String,
    pub echeance: NaiveDate,
    /// Négatif : déjà échue.
    pub jours_restants: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Aptitude {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub derogation_id: Uuid,
    pub avis_le: NaiveDate,
    pub valide_jusqu_au: NaiveDate,
    pub formation_securite_le: Option<NaiveDate>,
    pub encadrant_personne_id: Option<Uuid>,
}

const COLS_APT: &str = "id, eleve_id, derogation_id, avis_le, valide_jusqu_au, formation_securite_le, encadrant_personne_id";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Referent {
    pub id: Uuid,
    pub nature: String,
    pub personne_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Conformité d'un jeune pour une séance de travaux réglementés (R-PBA25).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conformite {
    pub mineur: bool,
    /// Ce qui manque, en clair, pour l'affichage au coordinateur ; vide = conforme.
    pub manques: Vec<&'static str>,
}

impl Conformite {
    pub fn conforme(&self) -> bool {
        self.manques.is_empty()
    }
}

fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

impl PgEnt {
    async fn derogations_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, acteur, role, Action::ApprentissageDerogations).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-227 : déclare une dérogation (lieu, travaux, preuve de date certaine). L'échéance par défaut est à 3 ans ; elle ne peut
    /// pas les dépasser.
    pub async fn derogation_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lieu: &str,
        travaux_codes: &[String],
        declaree_le: NaiveDate,
        preuve_objet: Uuid,
        echeance: Option<NaiveDate>,
    ) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let lieu = texte(lieu, 200, "lieu requis (200 caractères au plus)")?;
        if travaux_codes.is_empty() || travaux_codes.len() > 40 {
            return Err(refus("au moins un type de travaux réglementés (40 au plus)"));
        }
        let mut codes = Vec::new();
        for c in travaux_codes {
            let c = texte(c, 60, "code de travaux invalide (60 caractères au plus)")?;
            if !codes.contains(&c) {
                codes.push(c);
            }
        }
        let max = declaree_le.checked_add_months(Months::new(36)).ok_or_else(|| refus("date invalide"))?;
        let echeance = echeance.unwrap_or(max);
        if echeance <= declaree_le || echeance > max {
            return Err(refus("l'échéance d'une dérogation est à 3 ans au plus de sa déclaration"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_derogation_travaux (id, etablissement_id, lieu_libelle, declaree_le, preuve_objet_id, echeance, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(lieu)
        .bind(declaree_le)
        .bind(preuve_objet)
        .bind(echeance)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for c in &codes {
            sqlx::query("INSERT INTO ent_derogation_travaux_code (etablissement_id, derogation_id, code) VALUES ($1,$2,$3)")
                .bind(etab)
                .bind(id)
                .bind(c)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        crate::postbac_pba8::evenement_apprentissage(&mut tx, etab, "apprentissage.derogation_declaree", id, Some(acteur)).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire une dérogation (le registre la garde). Les avis qui s'y rattachent cessent d'ouvrir l'atelier.
    pub async fn derogation_retirer(&self, etab: Uuid, acteur: Uuid, role: &str, derogation: Uuid, le: NaiveDate) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_derogation_travaux SET retiree_le = $3 WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
            .bind(etab)
            .bind(derogation)
            .bind(le)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("date de retrait antérieure à la déclaration"),
                _ => db(e),
            })?;
        if r.rows_affected() == 0 {
            return Err(conflit("dérogation introuvable ou déjà retirée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn derogations(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Derogation>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, lieu_libelle, declaree_le, echeance, retiree_le FROM ent_derogation_travaux WHERE etablissement_id = $1 ORDER BY echeance, id")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// PBA-228 : dérogations en cours qui arrivent à échéance dans `horizon_jours` (ou déjà échues). Jour de l'établissement.
    pub async fn derogations_a_echeance(&self, etab: Uuid, acteur: Uuid, role: &str, horizon_jours: i64) -> Result<Vec<DerogationEcheance>, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        self.derogations_a_echeance_le(etab, acteur, role, jour, horizon_jours).await
    }

    pub async fn derogations_a_echeance_le(&self, etab: Uuid, acteur: Uuid, role: &str, jour: NaiveDate, horizon_jours: i64) -> Result<Vec<DerogationEcheance>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if !(0..=365).contains(&horizon_jours) {
            return Err(refus("horizon de 0 à 365 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT id, lieu_libelle, echeance FROM ent_derogation_travaux \
              WHERE etablissement_id = $1 AND retiree_le IS NULL AND echeance <= $2 ORDER BY echeance, id",
        )
        .bind(etab)
        .bind(jour + Duration::days(horizon_jours))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, lieu_libelle, echeance)| DerogationEcheance { id, lieu_libelle, echeance, jours_restants: (echeance - jour).num_days() })
            .collect())
    }

    /// PBA-229 : enregistre l'avis d'aptitude d'un jeune pour une dérogation (date et validité seulement, R-PBA26). Un nouvel avis
    /// s'ajoute à l'ancien ; il ne le réécrit pas.
    pub async fn aptitude_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        derogation: Uuid,
        avis_le: NaiveDate,
        valide_jusqu_au: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if valide_jusqu_au <= avis_le {
            return Err(refus("la validité de l'avis doit suivre sa date"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_jeune_aptitude (id, etablissement_id, eleve_id, derogation_id, avis_le, valide_jusqu_au, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(derogation)
        .bind(avis_le)
        .bind(valide_jusqu_au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-230 : consigne la formation à la sécurité (date, formateur) sur l'avis le plus récent du jeune pour cette dérogation.
    pub async fn formation_securite_enregistrer(&self, etab: Uuid, acteur: Uuid, role: &str, aptitude: Uuid, le: NaiveDate) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_jeune_aptitude SET formation_securite_le = $3, formation_formateur_user_id = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(aptitude)
        .bind(le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Désigne l'encadrant compétent (une personne connue de l'établissement).
    pub async fn encadrant_designer(&self, etab: Uuid, acteur: Uuid, role: &str, aptitude: Uuid, personne: Uuid) -> Result<(), EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("UPDATE ent_jeune_aptitude SET encadrant_personne_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(aptitude)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
                _ => db(e),
            })?;
        if r.rows_affected() == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn aptitudes_du_jeune(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<Vec<Aptitude>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(&format!("SELECT {COLS_APT} FROM ent_jeune_aptitude WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY avis_le, id"))
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// PBA-231 (R-PBA25) : un mineur n'est inscrit à une séance de travaux réglementés qu'avec une dérogation valide (déclarée, non
    /// retirée, non échue), un avis d'aptitude valide ce jour-là, la formation à la sécurité et un encadrant désigné. Un majeur n'est
    /// pas concerné. Appelée par l'inscription à la séance, qui a déjà contrôlé le droit de l'acteur : aucune autorisation ici.
    pub async fn atelier_conformite(&self, etab: Uuid, eleve: Uuid, derogation: Uuid, jour: NaiveDate) -> Result<Conformite, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let naissance: Option<(Option<NaiveDate>,)> = sqlx::query_as("SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (naissance,) = naissance.ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let mineur = match naissance.and_then(|n| n.checked_add_months(Months::new(18 * 12))) {
            Some(majorite) => jour < majorite,
            None => true,
        };
        if !mineur {
            return Ok(Conformite { mineur: false, manques: vec![] });
        }
        let mut manques = Vec::new();
        let d: Option<(NaiveDate, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT declaree_le, echeance, retiree_le FROM ent_derogation_travaux WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(derogation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match d {
            None => manques.push("dérogation inconnue"),
            Some((declaree, echeance, retiree)) => {
                if jour < declaree || jour > echeance || retiree.is_some_and(|r| r <= jour) {
                    manques.push("dérogation non valide à cette date");
                }
            }
        }
        let a: Option<(Option<NaiveDate>, Option<Uuid>)> = sqlx::query_as(
            "SELECT formation_securite_le, encadrant_personne_id FROM ent_jeune_aptitude \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND derogation_id = $3 AND avis_le <= $4 AND valide_jusqu_au >= $4 \
              ORDER BY avis_le DESC, id DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(derogation)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match a {
            None => manques.push("avis d'aptitude absent ou échu"),
            Some((formation, encadrant)) => {
                if !formation.is_some_and(|f| f <= jour) {
                    manques.push("formation à la sécurité non faite");
                }
                if encadrant.is_none() {
                    manques.push("encadrant non désigné");
                }
            }
        }
        Ok(Conformite { mineur: true, manques })
    }

    /// Garde d'inscription : refuse (conflit) un mineur non conforme en listant ce qui manque.
    pub async fn atelier_inscription_exiger(&self, etab: Uuid, eleve: Uuid, derogation: Uuid, jour: NaiveDate) -> Result<(), EntDbError> {
        let c = self.atelier_conformite(etab, eleve, derogation, jour).await?;
        if c.conforme() {
            Ok(())
        } else {
            Err(conflit("mineur non conforme pour des travaux réglementés (dérogation, avis d'aptitude, formation sécurité, encadrant)"))
        }
    }

    // ───────────────────────── Référents (PBA-232) ─────────────────────────

    /// Désigne le référent handicap ou mobilité à partir de `du` : le précédent est clos la veille.
    pub async fn referent_designer(&self, etab: Uuid, acteur: Uuid, role: &str, nature: &str, personne: Uuid, du: NaiveDate) -> Result<Uuid, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        if !["handicap", "mobilite"].contains(&nature) {
            return Err(refus("nature de référent inconnue (handicap ou mobilite)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a_clore = sqlx::query(
            "UPDATE ent_apprentissage_referent SET au = $3 - 1 WHERE etablissement_id = $1 AND nature = $2 AND au IS NULL AND du < $3",
        )
        .bind(etab)
        .bind(nature)
        .bind(du)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let _ = a_clore;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_referent (id, etablissement_id, nature, personne_id, du, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(etab)
            .bind(nature)
            .bind(personne)
            .bind(du)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01") => conflit("un référent de cette nature est déjà en fonction à cette date"),
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => EntDbError::Domain(DomainError::NotFound),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn referents(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<Referent>, EntDbError> {
        self.derogations_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as("SELECT id, nature, personne_id, du, au FROM ent_apprentissage_referent WHERE etablissement_id = $1 ORDER BY nature, du, id")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }
}
