//! Socle 49 (paie), lot RH25 (`docs/socles/49_PAIE.md` §36.3 PU-3 à PU-7, §36.10 ; RHP-350 à 356) : suivi des contrats de
//! l'EPLE (AED, AESH, PEC, vacataires). Aucune rémunération (R-RH81) : dossier, autorisation du CA, installation, service annuel,
//! crédit de formation, cap légal de six ans, tuteur et bilan d'un PEC, suivi AESH par élève **sans donnée médicale**.
//!
//! * un AED ou un PEC ne se déclare qu'avec l'**autorisation du conseil d'administration** (référence et date de la délibération) ;
//! * **cap des six ans** (AED, AESH) : date à laquelle le cumul de services atteint six ans, calculée par le serveur
//!   (`debut_cumul_le` moins les services antérieurs, plus six ans) ; `rh_caps_proches_a` liste ceux qui approchent, pour
//!   proposer le CDI à temps (RHP-353) ;
//! * service annuel de référence **1 607 h** par défaut (RHP-352) ; le PEC porte un tuteur et un bilan de sortie ;
//! * AESH : élèves accompagnés par période, heures hebdomadaires, sans chevauchement pour un même élève.
//! * droits : `rh.public.gerer` (écriture), lecture par `rh.public.gerer` ou `rh.dossier.lire`.
//!
//! Hors de ce lot : lien vers la délibération du socle des instances (46, non codé : référence saisie), alertes poussées.

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub const CADRES: [&str; 4] = ["aed", "aesh", "pec", "vacation"];

/// Date à laquelle le cumul de services atteint six ans : six ans après le premier recrutement, avancés des services antérieurs.
pub fn cap_six_ans(debut_cumul: NaiveDate, anciennete_anterieure_jours: i32) -> NaiveDate {
    debut_cumul
        .checked_add_months(Months::new(72))
        .map(|d| d - Duration::days(i64::from(anciennete_anterieure_jours)))
        .unwrap_or(NaiveDate::MAX)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(sqlx::FromRow)]
struct LigneSuivi {
    id: Uuid,
    engagement_id: Uuid,
    cadre: String,
    debut_cumul_le: NaiveDate,
    anciennete_anterieure_jours: i32,
    heures_annuelles_ref: i32,
    credit_formation_heures: Option<i32>,
    autorisation_ca_ref: Option<String>,
    autorisation_ca_le: Option<NaiveDate>,
    pv_installation_le: Option<NaiveDate>,
    tuteur_agent_id: Option<Uuid>,
    bilan_sortie_le: Option<NaiveDate>,
    cap_legal_le: Option<NaiveDate>,
    cdi_propose_le: Option<NaiveDate>,
}

impl From<LigneSuivi> for SuiviPublicDto {
    fn from(l: LigneSuivi) -> Self {
        Self {
            id: l.id,
            engagement_id: l.engagement_id,
            cadre: l.cadre,
            debut_cumul_le: l.debut_cumul_le,
            anciennete_anterieure_jours: l.anciennete_anterieure_jours,
            heures_annuelles_ref: l.heures_annuelles_ref,
            credit_formation_heures: l.credit_formation_heures,
            autorisation_ca_ref: l.autorisation_ca_ref,
            autorisation_ca_le: l.autorisation_ca_le,
            pv_installation_le: l.pv_installation_le,
            tuteur_agent_id: l.tuteur_agent_id,
            bilan_sortie_le: l.bilan_sortie_le,
            cap_legal_le: l.cap_legal_le,
            cdi_propose_le: l.cdi_propose_le,
        }
    }
}

const SELECT_SUIVI: &str = "SELECT id, engagement_id, cadre, debut_cumul_le, anciennete_anterieure_jours, heures_annuelles_ref, \
    credit_formation_heures, autorisation_ca_ref, autorisation_ca_le, pv_installation_le, tuteur_agent_id, bilan_sortie_le, \
    cap_legal_le, cdi_propose_le FROM ent_rh_contrat_public_suivi";

async fn charger(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LigneSuivi, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_SUIVI} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    async fn rh_public_lire(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhPublicGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        Ok(())
    }

    /// Déclare le suivi d'un engagement d'AED, d'AESH, de PEC ou de vacation (`rh.public.gerer`).
    pub async fn rh_declarer_suivi_public_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        engagement: Uuid,
        s: &DeclarerSuiviPublicBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SuiviPublicDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhPublicGerer)
            .await?;
        if !CADRES.contains(&s.cadre.as_str()) {
            return Err(refus("cadre inconnu (aed, aesh, pec ou vacation)"));
        }
        if !(0..=4000).contains(&s.anciennete_anterieure_jours) {
            return Err(refus("services antérieurs de 0 à 4 000 jours"));
        }
        let heures = s.heures_annuelles_ref.unwrap_or(1607);
        if !(1..=3000).contains(&heures)
            || s.credit_formation_heures
                .is_some_and(|c| !(0..=1607).contains(&c))
        {
            return Err(refus("heures hors limites"));
        }
        let ca = s
            .autorisation_ca_ref
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty());
        if ca.is_some() != s.autorisation_ca_le.is_some() {
            return Err(refus(
                "délibération du CA : référence et date vont ensemble",
            ));
        }
        if matches!(s.cadre.as_str(), "aed" | "pec") && ca.is_none() {
            return Err(refus("le recrutement d'un AED ou d'un PEC exige l'autorisation du conseil d'administration"));
        }
        if let Some(r) = ca {
            if r.len() > 60
                || !r
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || " ._/-".contains(c))
                || !r.chars().next().is_some_and(|c| c.is_ascii_alphanumeric())
                || r.len() < 2
            {
                return Err(refus("référence de délibération invalide"));
            }
        }
        if s.tuteur_agent_id.is_some() && s.cadre != "pec" {
            return Err(refus("seul un PEC a un tuteur"));
        }
        let cap = matches!(s.cadre.as_str(), "aed" | "aesh")
            .then(|| cap_six_ans(s.debut_cumul_le, s.anciennete_anterieure_jours));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nature: String = sqlx::query_scalar(
            "SELECT nature FROM ent_agent_engagement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(engagement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let coherent = match s.cadre.as_str() {
            "aed" => nature == "aed",
            "aesh" => nature == "aesh",
            "vacation" => matches!(nature.as_str(), "vacataire" | "intervenant"),
            _ => true,
        };
        if !coherent {
            return Err(refus(
                "le cadre ne correspond pas à la nature de l'engagement",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_contrat_public_suivi (id, etablissement_id, engagement_id, cadre, autorisation_ca_ref, autorisation_ca_le, \
                    heures_annuelles_ref, credit_formation_heures, debut_cumul_le, anciennete_anterieure_jours, cap_legal_le, \
                    tuteur_agent_id, cree_par_user_id, cree_le, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $14)",
        )
        .bind(id)
        .bind(etab)
        .bind(engagement)
        .bind(&s.cadre)
        .bind(ca)
        .bind(s.autorisation_ca_le)
        .bind(heures)
        .bind(s.credit_formation_heures)
        .bind(s.debut_cumul_le)
        .bind(s.anciennete_anterieure_jours)
        .bind(cap)
        .bind(s.tuteur_agent_id)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => conflit("cet engagement est déjà suivi"),
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => refus("tuteur inconnu dans cet établissement"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "suivi_public_declare",
            None,
            Some(id),
            Some(&s.cadre),
            maintenant,
        )
        .await?;
        let l = charger(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Complète le suivi : procès-verbal d'installation, bilan de sortie (PEC), CDI proposé (AED, AESH), crédit de formation.
    pub async fn rh_maj_suivi_public_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        suivi: Uuid,
        s: &MajSuiviPublicBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SuiviPublicDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhPublicGerer)
            .await?;
        if s.pv_installation_objet_id.is_some() != s.pv_installation_le.is_some() {
            return Err(refus(
                "procès-verbal d'installation : objet et date vont ensemble",
            ));
        }
        if s.credit_formation_heures
            .is_some_and(|c| !(0..=1607).contains(&c))
        {
            return Err(refus("crédit de formation hors limites"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger(&mut tx, etab, suivi).await?;
        if s.bilan_sortie_le.is_some() && cur.cadre != "pec" {
            return Err(refus("le bilan de sortie ne concerne qu'un PEC"));
        }
        if s.cdi_propose_le.is_some() && !matches!(cur.cadre.as_str(), "aed" | "aesh") {
            return Err(refus(
                "la proposition de CDI ne concerne qu'un AED ou un AESH",
            ));
        }
        sqlx::query(
            "UPDATE ent_rh_contrat_public_suivi SET \
                    pv_installation_objet_id = COALESCE($3, pv_installation_objet_id), pv_installation_le = COALESCE($4, pv_installation_le), \
                    bilan_sortie_le = COALESCE($5, bilan_sortie_le), cdi_propose_le = COALESCE($6, cdi_propose_le), \
                    credit_formation_heures = COALESCE($7, credit_formation_heures), modifie_le = $8 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(suivi)
        .bind(s.pv_installation_objet_id)
        .bind(s.pv_installation_le)
        .bind(s.bilan_sortie_le)
        .bind(s.cdi_propose_le)
        .bind(s.credit_formation_heures)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "suivi_public_maj",
            None,
            Some(suivi),
            Some(&cur.cadre),
            maintenant,
        )
        .await?;
        let l = charger(&mut tx, etab, suivi).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Suivis de l'établissement, éventuellement d'un seul cadre (`rh.public.gerer` ou `rh.dossier.lire`).
    pub async fn rh_suivis_publics_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cadre: Option<&str>,
    ) -> Result<Vec<SuiviPublicDto>, EntDbError> {
        self.rh_public_lire(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneSuivi> = sqlx::query_as(&format!(
            "{SELECT_SUIVI} WHERE etablissement_id = $1 AND ($2::text IS NULL OR cadre = $2) ORDER BY cadre, debut_cumul_le, id"
        ))
        .bind(etab)
        .bind(cadre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// AED et AESH dont le cap de six ans tombe d'ici `horizon_jours` et dont le CDI n'est pas encore proposé (RHP-353).
    pub async fn rh_caps_proches_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
        horizon_jours: i64,
    ) -> Result<Vec<SuiviPublicDto>, EntDbError> {
        self.rh_public_lire(etab, actor, role).await?;
        if !(0..=1100).contains(&horizon_jours) {
            return Err(refus("horizon de 0 à 1 100 jours"));
        }
        let limite = au + Duration::days(horizon_jours);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneSuivi> = sqlx::query_as(&format!(
            "{SELECT_SUIVI} s WHERE s.etablissement_id = $1 AND s.cap_legal_le IS NOT NULL AND s.cap_legal_le <= $2 \
               AND s.cdi_propose_le IS NULL \
               AND EXISTS (SELECT 1 FROM ent_agent_engagement e WHERE e.etablissement_id = s.etablissement_id AND e.id = s.engagement_id \
                    AND (e.au IS NULL OR e.au >= $3)) \
             ORDER BY s.cap_legal_le, s.id"
        ))
        .bind(etab)
        .bind(limite)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// Affecte un AESH à un élève sur une période (`rh.public.gerer`) : heures hebdomadaires, jamais de donnée médicale.
    pub async fn rh_affecter_aesh_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        suivi: Uuid,
        s: &AffecterAeshBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AeshEleveDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhPublicGerer)
            .await?;
        if !(1..=3000).contains(&s.heures_hebdo_minutes) || s.au.is_some_and(|a| a < s.du) {
            return Err(refus("heures ou période invalides"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger(&mut tx, etab, suivi).await?;
        if cur.cadre != "aesh" {
            return Err(refus("seul un AESH accompagne des élèves"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_aesh_eleve (id, etablissement_id, suivi_id, eleve_id, du, au, heures_hebdo_minutes, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id)
        .bind(etab)
        .bind(suivi)
        .bind(s.eleve_id)
        .bind(s.du)
        .bind(s.au)
        .bind(s.heures_hebdo_minutes)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23P01") => conflit("cet élève est déjà accompagné par cet AESH sur cette période"),
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => refus("élève inconnu dans cet établissement"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "aesh_eleve_suivi",
            None,
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AeshEleveDto {
            id,
            eleve_id: s.eleve_id,
            du: s.du,
            au: s.au,
            heures_hebdo_minutes: s.heures_hebdo_minutes,
        })
    }

    /// Élèves accompagnés par un AESH (`rh.public.gerer` ou `rh.dossier.lire`).
    pub async fn rh_aesh_eleves_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        suivi: Uuid,
    ) -> Result<Vec<AeshEleveDto>, EntDbError> {
        self.rh_public_lire(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        charger(&mut tx, etab, suivi).await?;
        let l: Vec<(Uuid, Uuid, NaiveDate, Option<NaiveDate>, i32)> = sqlx::query_as(
            "SELECT id, eleve_id, du, au, heures_hebdo_minutes FROM ent_rh_aesh_eleve WHERE etablissement_id = $1 AND suivi_id = $2 ORDER BY du, id",
        )
        .bind(etab)
        .bind(suivi)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, eleve_id, du, au, heures_hebdo_minutes)| AeshEleveDto {
                    id,
                    eleve_id,
                    du,
                    au,
                    heures_hebdo_minutes,
                },
            )
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn cap_de_six_ans() {
        assert_eq!(cap_six_ans(d(2021, 9, 1), 0), d(2027, 9, 1));
        // Les services antérieurs avancent la date.
        assert_eq!(cap_six_ans(d(2021, 9, 1), 365), d(2026, 9, 1));
        // 29 février : six ans plus tard retombe sur le 28 février (chrono) ; jamais de panique.
        assert_eq!(cap_six_ans(d(2020, 2, 29), 0), d(2026, 2, 28));
    }
}
